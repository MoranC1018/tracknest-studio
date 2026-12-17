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
}
fn windows() -> (Rig, Rc<RefCell<Window>>) {
    let input = Rc::new(RefCell::new(Window::default()));
    let staged = input.clone();
    Context::set_immediate_viewport_renderer(move |ctx, mut child| {
        let mut viewports = ctx.input(|i| i.raw.viewports.clone());
        let id = child.ids.this;
        let mut q = staged.borrow_mut();
        let target = child
            .builder
            .title
            .as_deref()
            .is_some_and(|s| s.starts_with(&q.name))
            && !q.name.is_empty();
        let position = pos2(400., 200.);
        let size = vec2(1080., 720.);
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
        let _output = ctx.run(data, |cx| (child.viewport_ui_cb)(cx));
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
