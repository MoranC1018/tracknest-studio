//! Pointer and keyboard walkthroughs from an empty session without opening devices.
use super::*;
use crate::check::{key, Rig};
use egui::{Key, Modifiers};

fn press(r: &mut Rig, id: &str) {
    let b = r.hit(id).unwrap();
    assert!(
        r.ctx.screen_rect().contains_rect(b),
        "{id} is outside the viewport: {b:?}"
    );
    r.press(id).unwrap();
    r.frame(vec![]);
}
fn select(r: &mut Rig, group: &str, command: &str) {
    press(r, &format!("menu-{group}"));
    press(r, &format!("menu-item-{command}"));
}
fn capture(r: &mut Rig, title: &str) {
    if let Some(dir) = std::env::var_os("TRACKNEST_MENU_VIEWS") {
        r.screenshot(&PathBuf::from(dir).join(format!("{title}.png")))
            .unwrap();
    }
}

#[test]
fn opening_bars_are_an_explicit_one_step_edit_in_arrange() {
    for width in [980., 1370.] {
        let mut r = Rig::new(width, 640.);
        r.frame(vec![]);
        r.frame(vec![]);
        press(&mut r, "menu-Arrange");
        r.hit("unavailable-opening-bars").unwrap();
        key(&mut r, Key::Escape, Modifiers::NONE);
        r.frame(vec![]);
        select(&mut r, "Create", "pattern");
        select(&mut r, "Arrange", "place");
        let clip = r.app.selected()[0];
        let rev = r.app.session.rev;
        select(&mut r, "Arrange", "opening-bars");
        for _ in 0..3 {
            r.frame(vec![]);
        }
        let panel = r.hit("opening-confirm").unwrap();
        assert!(r.ctx.screen_rect().contains_rect(panel));
        key(&mut r, Key::Delete, Modifiers::NONE);
        assert!(r.app.session.p.clip(clip).is_some());
        key(&mut r, Key::Escape, Modifiers::NONE);
        r.frame(vec![]);
        assert!(r.hit("opening-confirm").is_err());
        assert_eq!(r.app.session.rev, rev);
        select(&mut r, "Arrange", "opening-bars");
        for _ in 0..3 {
            r.frame(vec![]);
        }
        crate::check::type_in(&mut r, "opening-count", "3").unwrap();
        for _ in 0..3 {
            r.frame(vec![]);
        }
        assert_eq!(r.app.session.rev, rev);
        if width < 1000. {
            capture(&mut r, "Opening bars");
        }
        press(&mut r, "opening-confirm");
        assert_eq!(r.app.session.p.clip(clip).unwrap().at, 3 * BAR);
        assert_eq!(r.app.session.rev, rev + 1);
        assert_eq!(r.app.cursor(), 0);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        r.frame(vec![]);
        assert_eq!(r.app.session.p.clip(clip).unwrap().at, 0);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        r.frame(vec![]);
        assert_eq!(r.app.session.p.clip(clip).unwrap().at, 3 * BAR);
        if width > 1000. {
            capture(&mut r, "Room for the intro");
        }
    }
}

#[test]
fn keyboard_menu_bar_is_one_tab_stop_and_can_open_the_editor() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    for (k, group) in [
        (Key::F10, "File"),
        (Key::ArrowRight, "Edit"),
        (Key::ArrowRight, "Create"),
    ] {
        key(&mut r, k, Modifiers::NONE);
        r.frame(vec![]);
        r.hit(&format!("menu-focus-{group}")).unwrap();
    }
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
    r.hit("menu-item-panel-create").unwrap();
    key(&mut r, Key::Tab, Modifiers::NONE);
    r.frame(vec![]);
    r.hit("item-focus-panel-create").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
    assert_eq!(r.app.page, Page::Create);
    assert!(!r.app.session.dirty() && !r.app.active());
}

#[test]
fn escaping_a_menu_keeps_the_timeline_selection_and_delete_belongs_to_the_menu() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    select(&mut r, "Create", "pattern");
    select(&mut r, "Arrange", "place");
    let selected = r.app.selected()[0];
    press(&mut r, "menu-Window");
    key(&mut r, Key::Escape, Modifiers::NONE);
    r.frame(vec![]);
    assert!(r.hit("menu-item-panel-create").is_err());
    assert_eq!(r.app.selected(), vec![selected]);
    press(&mut r, "menu-Edit");
    key(&mut r, Key::Delete, Modifiers::NONE);
    assert!(r.app.session.p.clip(selected).is_some());
    key(&mut r, Key::Escape, Modifiers::NONE);
    r.frame(vec![]);
    key(&mut r, Key::Delete, Modifiers::NONE);
    assert!(r.app.session.p.clip(selected).is_none());
}

#[test]
fn visible_menus_walk_from_blank_to_master_without_search_or_devices() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let mut r = Rig::new(w, h);
        r.frame(vec![]);
        r.frame(vec![]);
        for group in [
            "File", "Edit", "Create", "Arrange", "Audio", "Mixer", "Export", "Window", "Help",
        ] {
            assert!(r.hit(&format!("menu-{group}")).unwrap().right() < w);
        }
        press(&mut r, "menu-Audio");
        r.hit("unavailable-repair").unwrap();
        let id = r.app.session.p.id;
        key(&mut r, Key::Escape, Modifiers::NONE);
        r.frame(vec![]);
        assert_eq!(r.app.session.p.id, id);
        select(&mut r, "Create", "pattern");
        assert_eq!(r.app.page, Page::Create);
        let b = r.app.focus;
        select(&mut r, "Arrange", "place");
        assert_eq!(r.app.session.p.uses(b), 1);
        select(&mut r, "Edit", "undo");
        assert_eq!(r.app.session.p.uses(b), 0);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.uses(b), 1);
        select(&mut r, "Mixer", "effects");
        r.hit("room-decay").unwrap();
        select(&mut r, "Export", "stems");
        assert_eq!(r.app.render_mode, ExportKind::Audio(Output::Stems));
        assert_eq!(r.app.page, Page::Export);
        select(&mut r, "Window", "panel-arrange");
        assert_eq!(r.app.page, Page::Arrange);
        press(&mut r, "menu-Create");
        r.hit("menu-item-panel-create").unwrap();
        capture(
            &mut r,
            if w < 1000. {
                "Compact menus"
            } else {
                "Create menu"
            },
        );
        press(&mut r, "menu-item-panel-create");
        assert_eq!(r.app.page, Page::Create);
        assert!(!r.app.active() && r.app.finder.is_none());
    }
}

#[test]
fn wiki_label_takes_the_reader_to_a_task_without_executing_it() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    select(&mut r, "Help", "guide");
    press(&mut r, "guide-search");
    r.frame(vec![egui::Event::Text("Strum".into())]);
    r.frame(vec![]);
    capture(&mut r, "Feature index");
    press(&mut r, "feature-Strum");
    r.hit("topic-selected-play-single-note-recordings-as-an-instrument")
        .unwrap();
    assert!(r.app.session.p.blocks.is_empty() && !r.app.session.dirty() && !r.app.active());
}
#[test]
fn feature_guide_handles_keyboard_focus_and_returns_to_the_original_song() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    let id = r.app.session.p.id;
    select(&mut r, "Help", "guide");
    press(&mut r, "guide-search");
    r.frame(vec![egui::Event::Text("newer".into())]);
    r.frame(vec![]);
    press(&mut r, "topic-opening-earlier-and-newer-projects");
    capture(&mut r, "File compatibility");
    key(&mut r, Key::N, Modifiers::COMMAND);
    assert_eq!(r.app.session.p.id, id);
    key(&mut r, Key::Escape, Modifiers::NONE);
    r.frame(vec![]);
    assert!(r.hit("guide-close").is_err());
    key(&mut r, Key::F1, Modifiers::NONE);
    r.frame(vec![]);
    press(&mut r, "guide-close");
    select(&mut r, "Help", "keys");
    r.hit("topic-selected-shortcuts").unwrap();
    press(&mut r, "guide-close");
    assert_eq!(r.app.session.p.id, id);
    assert!(!r.app.session.dirty() && !r.app.active());
}
