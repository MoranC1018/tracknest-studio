//! Piano input with the events a busy Windows frame can deliver together.
use super::*;
use crate::check::Rig;
use egui::{vec2, Event, Modifiers, PointerButton};

fn pattern() -> (Rig, Id) {
    let mut r = Rig::new(1372., 866.);
    let mut note = Note::new(57, 488, 240);
    note.performance = Some([0.301, 0.449, 0.97]);
    let id = r
        .app
        .session
        .apply(Command::Create(Block::notes(
            "Sketch",
            "soft-keys",
            BAR * 4,
            vec![note],
        )))
        .unwrap();
    r.app.edit(id);
    r.app.grid.zoom = 0.21;
    r.frame(vec![]);
    r.frame(vec![]);
    (r, id)
}

fn button(pos: Pos2, pressed: bool, button: PointerButton) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn fast(r: &mut Rig, from: Pos2, to: Pos2, button_kind: PointerButton, release_now: bool) {
    let mut events = vec![
        Event::PointerMoved(from),
        button(from, true, button_kind),
        Event::PointerMoved(to),
    ];
    let end = button(to, false, button_kind);
    if release_now {
        events.push(end.clone());
    }
    r.frame(events);
    if !release_now {
        r.frame(vec![end]);
    }
    r.frame(vec![]);
}

#[test]
fn fast_pitch_move_keeps_the_note_instead_of_painting_an_extra_one() {
    for release_now in [false, true] {
        let (mut r, id) = pattern();
        let orig = r.app.session.p.blocks[&id].notes_ref()[0].clone();
        let from = r.hit("note-0").unwrap().center();
        let to = from + vec2(0., r.hit("piano").unwrap().height() / 17.);
        fast(&mut r, from, to, PointerButton::Primary, release_now);
        let mut target = orig.clone();
        target.key -= 1;
        assert_eq!(
            r.app.session.p.blocks[&id].notes_ref(),
            [target.clone()],
            "release in press frame: {release_now}"
        );
        r.app.history(false);
        assert_eq!(r.app.session.p.blocks[&id].notes_ref(), [orig]);
        r.app.history(true);
        assert_eq!(r.app.session.p.blocks[&id].notes_ref(), [target]);
    }
}

#[test]
fn fast_stroke_includes_the_pressed_cell_and_erases_as_one_action() {
    let (mut r, id) = pattern();
    let piano = r.hit("piano").unwrap();
    let step = piano.width() * r.app.grid.zoom / 16.;
    let a = piano.left_center() + vec2(5.5 * step, piano.height() / 17.);
    let b = a + vec2(3. * step, 0.);
    fast(&mut r, a, b, PointerButton::Primary, true);
    let after = r.app.session.p.blocks[&id].notes_ref().to_vec();
    let hits: Vec<_> = after[1..].iter().map(|n| n.at).collect();
    assert_eq!(hits, [1200, 1440, 1680, 1920]);
    fast(&mut r, b, a, PointerButton::Secondary, true);
    assert_eq!(r.app.session.p.blocks[&id].notes_ref(), &after[..1]);
    r.app.history(false);
    assert_eq!(r.app.session.p.blocks[&id].notes_ref(), after);
}

#[test]
fn fast_edge_resize_uses_the_edge_that_was_pressed() {
    let (mut r, id) = pattern();
    let from = r.hit("note-0").unwrap().right_center() - vec2(1., 0.);
    let to = from + vec2(r.hit("piano").unwrap().width() * r.app.grid.zoom / 16., 0.);
    fast(&mut r, from, to, PointerButton::Primary, true);
    let notes = r.app.session.p.blocks[&id].notes_ref();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].at, 488);
    assert_eq!(notes[0].at + notes[0].len, 960);
}

#[test]
fn release_not_subsequent_hover_decides_the_pitch_and_right_click() {
    let (mut r, id) = pattern();
    let from = r.hit("note-0").unwrap().center();
    let dy = vec2(0., r.hit("piano").unwrap().height() / 17.);
    let to = from + dy;
    r.frame(vec![
        Event::PointerMoved(from),
        button(from, true, PointerButton::Primary),
        Event::PointerMoved(to),
        button(to, false, PointerButton::Primary),
        Event::PointerMoved(to + dy),
    ]);
    r.frame(vec![]);
    assert_eq!(r.app.session.p.blocks[&id].notes_ref()[0].key, 56);
    r.frame(vec![
        Event::PointerMoved(to),
        button(to, true, PointerButton::Secondary),
        button(to, false, PointerButton::Secondary),
        Event::PointerMoved(from),
    ]);
    r.frame(vec![]);
    assert!(r.app.performance.is_some());
}

#[test]
fn press_outside_the_roll_cannot_leave_a_note_on_release() {
    let (mut r, id) = pattern();
    let before = r.app.session.p.blocks[&id].notes_ref().to_vec();
    let from = r.hit("piano").unwrap().left_center() - vec2(11., 0.);
    fast(
        &mut r,
        from,
        from + vec2(91., 0.),
        PointerButton::Primary,
        true,
    );
    assert_eq!(r.app.session.p.blocks[&id].notes_ref(), before);
}

#[test]
fn holding_still_never_erases_or_snaps_recorded_timing() {
    for button_kind in [PointerButton::Secondary, PointerButton::Primary] {
        for edge in [true, false] {
            let (mut r, id) = pattern();
            let before = r.app.session.p.blocks[&id].notes_ref().to_vec();
            let rect = r.hit("note-0").unwrap();
            let pos = if edge {
                rect.right_center() - vec2(1., 0.)
            } else {
                rect.center()
            };
            r.frame(vec![
                Event::PointerMoved(pos),
                button(pos, true, button_kind),
            ]);
            for _ in 0..65 {
                r.frame(vec![]);
            }
            r.frame(vec![button(pos, false, button_kind)]);
            r.frame(vec![]);
            assert_eq!(r.app.session.p.blocks[&id].notes_ref(), before);
            assert_eq!(r.app.grid.selected, Some(0));
            assert_eq!(
                r.app.performance.is_some(),
                button_kind == PointerButton::Secondary
            );
        }
    }
}

#[test]
fn edit_a_new_note_immediately_and_keep_one_selection_after_a_stroke() {
    let (mut r, id) = pattern();
    let piano = r.hit("piano").unwrap();
    let step = piano.width() * r.app.grid.zoom / 16.;
    let a = piano.left_center() + vec2(6.5 * step, piano.height() / 17.);
    r.click(a);
    assert_eq!(r.app.grid.selected, Some(1));
    assert!(r.hit("note-1").is_ok());
    let orig = r.app.session.p.blocks[&id].notes_ref()[0].clone();
    for (field, value) in [
        ("note-key", "55"),
        ("note-at", "1457"),
        ("note-length", "317"),
        ("note-velocity", "0.67"),
    ] {
        crate::check::type_in(&mut r, field, value).unwrap();
    }
    let notes = r.app.session.p.blocks[&id].notes_ref();
    assert_eq!(notes[0], orig);
    assert_eq!(
        (notes[1].key, notes[1].at, notes[1].len, notes[1].velocity),
        (55, 1457, 317, 0.67)
    );
    if let Some(out) = std::env::var_os("TRACKNEST_PIANO_VIEWS") {
        r.screenshot(&std::path::PathBuf::from(out).join("Adjust a note.png"))
            .unwrap();
    }
    let b = a + vec2(7. * step, -piano.height() / 17.);
    fast(
        &mut r,
        b,
        b + vec2(-3. * step, 0.),
        PointerButton::Primary,
        true,
    );
    assert_eq!(r.app.grid.selected, Some(5));
    assert_eq!(r.app.session.p.blocks[&id].notes_ref()[5].at, 2400);
    r.app.history(false);
    assert_eq!(r.app.session.p.blocks[&id].notes_ref().len(), 2);
    assert_eq!(r.app.grid.selected, None);
}

#[test]
fn paint_and_accent_an_answer_at_compact_width() {
    let mut r = Rig::new(1000., 700.);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("blank-pattern").unwrap();
    let block = r.app.focus();
    let piano = r.hit("piano").unwrap();
    let cell = piano.width() / 16.;
    let row = piano.height() / 17.;
    for (step, pitch) in [
        (0, 0),
        (2, 3),
        (4, 5),
        (5, 3),
        (6, 5),
        (8, 7),
        (10, 5),
        (12, 3),
        (13, 2),
        (14, 0),
    ] {
        r.click(piano.left_center() + vec2((step as f32 + 0.5) * cell, -(pitch as f32) * row));
    }
    let notes = r.app.session.p.blocks[&block].notes_ref();
    assert_eq!(notes.len(), 10);
    assert_eq!(r.app.grid.selected, Some(9));
    crate::check::type_in(&mut r, "note-velocity", "0.93").unwrap();
    let end = r.hit("note-9").unwrap().center();
    r.wheel(end, 1.);
    let n = &r.app.session.p.blocks[&block].notes_ref()[9];
    assert_eq!((n.at, n.len, n.velocity), (3360, 480, 0.93));
    if let Some(out) = std::env::var_os("TRACKNEST_PIANO_VIEWS") {
        r.screenshot(&std::path::PathBuf::from(out).join("Paint an answer.png"))
            .unwrap();
    }
}
