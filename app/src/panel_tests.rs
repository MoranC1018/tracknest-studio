//! Drive the actual egui tree in multiple immediate viewports. The test
//! renderer supplies window geometry and never opens an input or output.
use super::*;
use crate::check::Rig;
use egui::{pos2, vec2, Context, Event, Modifiers, RawInput, ViewportId, ViewportInfo};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Window {
    name: String,
    events: Vec<Event>,
    close: bool,
    proof: Option<egui::FullOutput>,
}

const PANEL_SIZE: egui::Vec2 = vec2(1080., 720.);
fn windows() -> (Rig, Rc<RefCell<Window>>) {
    let input = Rc::new(RefCell::new(Window::default()));
    let staged = input.clone();
    Context::set_immediate_viewport_renderer(move |ctx, mut child| {
        let mut viewports = ctx.input(|i| i.raw.viewports.clone());
        assert_eq!(child.ids.parent, ViewportId::ROOT);
        assert_eq!(
            child.builder.taskbar,
            Some(false),
            "panel has a project button"
        );
        let id = child.ids.this;
        let mut q = staged.borrow_mut();
        let target = child
            .builder
            .title
            .as_deref()
            .is_some_and(|s| s.starts_with(&q.name))
            && !q.name.is_empty();
        let position = pos2(400., 200.);
        let size = PANEL_SIZE;
        let rect = Rect::from_min_size(position, size);
        let mut info = ViewportInfo {
            parent: Some(ViewportId::ROOT),
            inner_rect: Some(rect),
            outer_rect: Some(rect),
            focused: Some(target),
            ..Default::default()
        };
        if target && std::mem::take(&mut q.close) {
            info.events.push(egui::ViewportEvent::Close);
        }
        viewports.insert(id, info);
        let data = RawInput {
            viewport_id: id,
            viewports,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: if target {
                std::mem::take(&mut q.events)
            } else {
                vec![]
            },
            focused: target,
            ..Default::default()
        };
        drop(q);
        let out = ctx.run(data, |cx| (child.viewport_ui_cb)(cx));
        if let Some(proof) = &mut staged.borrow_mut().proof {
            proof.append(out);
        }
    });
    let mut rig = Rig::new(1280., 800.);
    rig.ctx.set_embed_viewports(false);
    rig.frame(vec![]);
    rig.frame(vec![]);
    (rig, input)
}
fn push(r: &mut Rig, k: &str) {
    r.press(k).unwrap();
    r.frame(vec![]);
}
fn menu(r: &mut Rig, which: &str, task: &str) {
    push(r, &format!("menu-{which}"));
    push(r, &format!("menu-item-{task}"));
}
fn click_in(r: &mut Rig, q: &RefCell<Window>, id: &str) {
    let pos = r.hit(id).unwrap().center();
    for pressed in [true, false] {
        q.borrow_mut().events = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        r.frame(vec![]);
    }
    r.frame(vec![]);
}

fn close_commands(r: &mut Rig, requested: bool) -> Vec<egui::ViewportCommand> {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
        ..Default::default()
    };
    if requested {
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
    }
    r.app.silent = false;
    let output = r.ctx.run(input, |ctx| r.app.show(ctx));
    r.app.silent = true;
    output.viewport_output[&ViewportId::ROOT].commands.clone()
}

#[test]
fn accept_a_clean_windows_close_once_even_when_a_mixer_is_floating() {
    let (mut r, _) = windows();
    let start = r.hit("page-Mixer").unwrap().center();
    r.drag(start, start + vec2(100., 135.));
    r.hit("window-Mixer").unwrap();
    let commands = close_commands(&mut r, true);
    assert!(r.app.closing);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!commands.contains(&egui::ViewportCommand::Close));
}

#[test]
fn veto_the_windows_close_until_the_dirty_session_is_resolved() {
    let (mut r, _) = windows();
    menu(&mut r, "Create", "pattern");
    assert!(r.app.session.dirty());
    let commands = close_commands(&mut r, true);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!commands.contains(&egui::ViewportCommand::Close));
    assert!(matches!(r.app.intent, Some(Intent::Close)) && !r.app.closing);
    // Simulate the already-confirmed decision to discard.
    r.app.silent = false;
    r.app.perform(Intent::Close);
    let commands = close_commands(&mut r, false);
    assert!(commands.contains(&egui::ViewportCommand::Close));
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!close_commands(&mut r, true).contains(&egui::ViewportCommand::CancelClose));
}

#[test]
fn drag_a_tab_share_edits_with_a_floating_mixer_and_reopen_after_close() {
    let (mut r, q) = windows();
    let id = r.app.session.p.id;
    let start = r.hit("page-Mixer").unwrap().center();
    r.drag(start, start + vec2(100., 135.));
    r.hit("window-Mixer").unwrap();
    assert_eq!(r.app.page, Page::Arrange);
    assert!(!r.app.session.dirty());
    menu(&mut r, "Create", "pattern");
    assert!(!r.app.session.p.blocks.is_empty());
    q.borrow_mut().name = "Mixer".into();
    click_in(&mut r, &q, "undo-Mixer");
    assert!(r.app.session.p.blocks.is_empty());
    click_in(&mut r, &q, "redo-Mixer");
    assert!(!r.app.session.p.blocks.is_empty());
    menu(&mut r, "Window", "panel-mixer");
    assert_eq!(r.app.page, Page::Create);
    q.borrow_mut().close = true;
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(r.hit("window-Mixer").is_err());
    menu(&mut r, "Window", "panel-mixer");
    assert_eq!(r.app.page, Page::Mixer);
    assert_eq!(id, r.app.session.p.id);
}

/// Reopen a song made in the actual controls, then edit an existing automation
/// lane from an independent Mixer viewport. No physical devices are opened.
pub(crate) fn reopened_song(path: &std::path::Path) {
    let (mut r, q) = windows();
    r.app.launch_file(path.to_path_buf());
    r.await_job().unwrap();
    r.frame(Vec::new());
    r.frame(Vec::new());
    push(&mut r, "fit");
    let captures = std::env::var_os("TRACKNEST_PANEL_VIEWS").map(std::path::PathBuf::from);
    if let Some(folder) = &captures {
        assert!(!r.app.notice().contains(['\\', '/']));
        r.screenshot(&folder.join("Side Street.png")).unwrap();
        q.borrow_mut().proof = Some(egui::FullOutput::default());
    }
    let id = r.app.session.p.id;
    let guide = r
        .app
        .session
        .p
        .tracks
        .iter()
        .find(|t| t.motion.pan.points.len() == 8)
        .unwrap()
        .id;
    let start = r.hit("page-Mixer").unwrap().center();
    r.drag(start, start + vec2(100., 135.));
    r.hit("window-Mixer").unwrap();
    q.borrow_mut().name = "Mixer".into();
    click_in(&mut r, &q, "mix-effects");
    for name in ["room-decay", "dock-Mixer", "undo-Mixer", "mix-effects"] {
        let bounds = r.hit(name).unwrap();
        assert!(
            Rect::from_min_size(Pos2::ZERO, PANEL_SIZE).contains_rect(bounds),
            "{name} {bounds:?}"
        );
    }
    assert!(!r.app.session.dirty());
    if let Some(folder) = &captures {
        assert!(!r.app.notice().contains(['\\', '/']));
        q.borrow_mut().events.push(Event::PointerGone);
        r.frame(Vec::new());
        let out = q.borrow_mut().proof.take().unwrap();
        r.capture_viewport(PANEL_SIZE, out, &folder.join("Floating Mixer.png"))
            .unwrap();
    }
    let lane = format!("mix-lane-pan-{guide}");
    click_in(&mut r, &q, &lane);
    r.hit("volume-plot").unwrap();
    assert_eq!(r.app.page, Page::Arrange);
    if let Some(folder) = &captures {
        assert!(!r.app.notice().contains(['\\', '/']));
        r.screenshot(&folder.join("Guide pan.png")).unwrap();
    }
    push(&mut r, "menu-Window");
    if let Some(folder) = &captures {
        r.screenshot(&folder.join("Window menu.png")).unwrap();
    }
    crate::check::key(&mut r, egui::Key::Escape, Modifiers::NONE);
    r.frame(Vec::new());
    push(&mut r, "volume-bypass");
    assert!(r.app.session.p.track(guide).unwrap().motion.pan.bypass);
    click_in(&mut r, &q, "undo-Mixer");
    assert!(!r.app.session.p.track(guide).unwrap().motion.pan.bypass);
    assert_eq!(r.app.session.p.id, id);
    assert!(!r.app.session.dirty() && !r.app.active());
}

#[test]
fn opening_performance_in_create_keeps_the_draft_in_that_window() {
    let (mut r, q) = windows();
    menu(&mut r, "Create", "pattern");
    let block = r.app.focus;
    let previous = r.app.session.rev;
    menu(&mut r, "Window", "panel-float");
    q.borrow_mut().name = "Create".into();
    click_in(&mut r, &q, "pattern-touch");
    r.frame(vec![]);
    assert!(r.app.performance.is_some());
    click_in(&mut r, &q, "touch-set-tone");
    click_in(&mut r, &q, "touch-apply");
    assert!(r.app.performance.is_none());
    assert_eq!(r.app.session.rev, previous + 1);
    let Kind::Notes { playing, .. } = &r.app.session.p.blocks[&block].kind else {
        unreachable!()
    };
    assert_eq!(playing.tone_db, Some(0));
    click_in(&mut r, &q, "undo-Create");
    let Kind::Notes { playing, .. } = &r.app.session.p.blocks[&block].kind else {
        unreachable!()
    };
    assert!(playing.empty());
    click_in(&mut r, &q, "pattern-touch");
    click_in(&mut r, &q, "touch-set-cents");
    let rev = r.app.session.rev;
    q.borrow_mut().close = true;
    r.frame(vec![]);
    r.frame(vec![]);
    assert_eq!(rev, r.app.session.rev);
    assert!(r.app.performance.is_none());
    assert!(r.hit("window-Create").is_err());
    menu(&mut r, "Window", "panel-create");
    assert_eq!(r.app.page, Page::Create);
    r.hit("pattern-touch").unwrap();
}

#[test]
fn float_from_window_menu_drag_header_home_and_reset_the_workspace() {
    let (mut r, q) = windows();
    menu(&mut r, "Create", "panel-create");
    menu(&mut r, "Window", "panel-float");
    r.hit("window-Create").unwrap();
    q.borrow_mut().name = "Create".into();
    // The simulated child origin is (400,200). Drop on the root tab strip.
    let from = r.hit("window-Create").unwrap().center();
    let to = r.hit("page-Arrange").unwrap().center() - vec2(400., 200.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for events in [
        vec![Event::PointerMoved(from), button(from, true)],
        vec![Event::PointerMoved(to)],
        vec![button(to, false)],
    ] {
        q.borrow_mut().events = events;
        r.frame(vec![]);
    }
    r.frame(vec![]);
    assert_eq!(r.app.page, Page::Create);
    assert!(r.hit("window-Create").is_err());
    assert!(!r.app.notice().contains("in its own window"));
    for p in ["Mixer", "Create"] {
        let x = r.hit(&format!("page-{p}")).unwrap().center();
        r.drag(x, x + vec2(30., 160.));
    }
    r.hit("window-Mixer").unwrap();
    r.hit("window-Create").unwrap();
    menu(&mut r, "Window", "layout-reset");
    assert!(r.hit("window-Mixer").is_err() && r.hit("window-Create").is_err());
    assert_eq!(r.app.page, Page::Arrange);
    assert!(!r.app.session.dirty() && !r.app.active());
}
