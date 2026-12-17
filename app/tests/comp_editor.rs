use eframe::egui::{vec2, Event, Key, Modifiers, PointerButton};
use tracknest::{check::Rig, commands::Command, project::*};

fn two(w: f32, h: f32) -> (Rig, Id, Id) {
    let mut r = Rig::new(w, h);
    let mut ids = vec![];
    for (name, hz) in [("Morning", 244.), ("Evening", 360.)] {
        let data = (0..RATE * 4)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                0.65 * (std::f32::consts::TAU * hz * t).sin() * ((t * 5.).sin().abs() * 0.9 + 0.1)
            })
            .collect();
        let b = r
            .app
            .session
            .p
            .add_audio(name, Asset::mono(data, RATE).unwrap())
            .unwrap();
        ids.push(
            r.app
                .session
                .apply(Command::PlaceAudio {
                    block: b,
                    frame: 501,
                    trim: 0,
                })
                .unwrap(),
        );
    }
    r.frame(vec![]);
    r.frame(vec![]);
    r.await_job().unwrap();
    r.press(&format!("clip-{}", ids[0])).unwrap();
    (r, ids[0], ids[1])
}
fn select_more(r: &mut Rig, id: Id) {
    let pos = r.hit(&format!("clip-{id}")).unwrap().center();
    for pressed in [true, false] {
        r.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::SHIFT,
            },
        ]);
    }
    r.frame(vec![]);
}
fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
}
fn range(r: &mut Rig, id: Id, a: f32, b: f32) {
    let row = r.hit(&format!("take-lane-{id}")).unwrap();
    let at = |t: f32| row.left_center() + vec2(row.width() * t, 0.);
    r.drag(at(a), at(b));
}
#[test]
fn drag_two_phrases_compare_then_create_one_undoable_track() {
    for (w, h) in [(980., 640.), (1320., 800.)] {
        let (mut r, a, b) = two(w, h);
        select_more(&mut r, b);
        let start = r.app.session.rev;
        assert_eq!(r.app.selected(), [a, b]);
        r.press("comp-open").unwrap();
        r.frame(vec![]);
        assert!(!r.app.active());
        for id in [
            "comp-add",
            "comp-frames",
            "comp-undo",
            "comp-redo",
            "comp-commit",
            "comp-fade",
            "comp-linked",
            "comp-deep",
            "comp-mute",
        ] {
            let rect = r.hit(id).unwrap();
            assert!(
                rect.right() <= w && rect.top() >= 0. && rect.bottom() < h,
                "offscreen {id} {rect:?}"
            );
        }
        r.press("comp-commit").unwrap();
        assert_eq!(r.app.session.rev, start);
        range(&mut r, b, 0.25, 0.5);
        range(&mut r, b, 0.875, 0.75);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert!(r.hit("comp-choice-1").is_err());
        key(&mut r, Key::Y, Modifiers::COMMAND);
        r.hit("comp-choice-1").unwrap();
        r.press("comp-hear-main").unwrap();
        r.press("comp-hear-result").unwrap();
        r.press("comp-backing").unwrap();
        assert!(!r.app.active());
        assert_eq!(r.app.session.rev, start);
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let name = if w < 1000. {
                "Comp compact.png"
            } else {
                "Comp wide.png"
            };
            r.screenshot(&std::path::PathBuf::from(folder).join(name))
                .unwrap();
        }
        r.press("comp-commit").unwrap();
        r.frame(vec![]);
        assert_eq!(r.app.session.rev, start + 1, "{}", r.app.notice());
        assert_eq!(r.app.session.p.tracks.len(), 3);
        let t = &r.app.session.p.tracks[2];
        assert_eq!(t.clips.len(), 5);
        assert_eq!(r.app.session.p.start(&t.clips[1]), 501 + 48000 - 120);
        assert_eq!(r.app.session.p.start(&t.clips[3]), 501 + 144000 - 120);
        assert!(r.app.session.p.clip(a).unwrap().mute && r.app.session.p.clip(b).unwrap().mute);
        assert_eq!(r.app.session.p.blocks.len(), 4);
        assert_eq!(r.app.session.p.media.len(), 2);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.tracks.len(), 2);
        assert!(!r.app.session.p.clip(a).unwrap().mute);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.tracks.len(), 3);
    }
}

#[test]
fn a_single_selection_can_add_an_alternate_and_discard_without_mutating_sources() {
    let (mut r, _, b) = two(980., 640.);
    let before = r.app.session.p.tracks.clone();
    let rev = r.app.session.rev;
    r.press("comp-open").unwrap();
    r.press("comp-add").unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
    r.press(&format!("comp-add-{b}")).unwrap();
    r.frame(vec![]);
    range(&mut r, b, 0.1, 0.9);
    r.press("comp-hard").unwrap();
    r.press("comp-linked").unwrap();
    r.press("comp-mute").unwrap();
    key(&mut r, Key::Escape, Modifiers::NONE);
    r.press("comp-stay").unwrap();
    r.hit("comp-choice-0").unwrap();
    r.press("comp-cancel").unwrap();
    r.press("comp-discard").unwrap();
    r.frame(vec![]);
    assert!(r.hit("comp-commit").is_err());
    assert_eq!(r.app.session.rev, rev);
    assert_eq!(r.app.session.p.tracks, before);
    assert!(!r.app.active());
}

fn type_frame(r: &mut Rig, field: &str, value: &str) {
    r.press(field).unwrap();
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(value.into())]);
    key(r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
}
#[test]
fn precise_range_cannot_be_silently_lost_when_committing_the_comp() {
    let (mut r, a, b) = two(980., 640.);
    select_more(&mut r, b);
    let rev = r.app.session.rev;
    r.press("comp-open").unwrap();
    r.frame(vec![]);
    range(&mut r, b, 0.25, 0.5);
    r.press("comp-frames").unwrap();
    type_frame(&mut r, "comp-from", "48699");
    type_frame(&mut r, "comp-to", "96503");
    r.press("comp-commit").unwrap();
    assert_eq!(r.app.session.rev, rev, "A draft range was ignored");
    r.press("comp-apply").unwrap();
    r.press("comp-hard").unwrap();
    r.press("comp-linked").unwrap();
    r.press("comp-mute").unwrap();
    r.press("comp-commit").unwrap();
    let p = &r.app.session.p;
    assert_eq!(p.tracks.len(), 3);
    let middle = &p.tracks[2].clips[1];
    assert_eq!(p.start(middle), 48699);
    assert_eq!(middle.span, Some(96503 - 48699));
    assert_eq!(middle.block, p.clip(b).unwrap().block);
    assert!(!p.clip(a).unwrap().mute && !p.clip(b).unwrap().mute);
}

#[test]
fn tab_and_enter_create_a_phrase_without_a_drag_and_zoom_does_not_change_the_take() {
    let (mut r, _, b) = two(980., 640.);
    select_more(&mut r, b);
    r.press("comp-open").unwrap();
    r.frame(vec![]);
    let focus = format!("comp-focus-{b}");
    for _ in 0..40 {
        if r.hit(&focus).is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
    }
    r.hit(&focus).unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.press("comp-frames").unwrap();
    type_frame(&mut r, "comp-to", "86375");
    type_frame(&mut r, "comp-from", "61462");
    r.press("comp-apply").unwrap();
    let before = r.hit("comp-choice-0").unwrap();
    r.press("comp-zoom").unwrap();
    assert!(r.hit("comp-choice-0").unwrap().width() > before.width());
    r.press("comp-fit").unwrap();
    assert_eq!(r.hit("comp-choice-0").unwrap(), before);
    r.press("comp-hard").unwrap();
    r.press("comp-commit").unwrap();
    let clip = &r.app.session.p.tracks[2].clips[1];
    assert_eq!(r.app.session.p.start(clip), 61462);
    assert_eq!(clip.span, Some(86375 - 61462));
}

#[test]
fn song_audio_actions_fit_one_row_at_the_minimum_width_and_mutes_read_as_text() {
    let (mut r, a, _) = two(980., 640.);
    let row = r.hit("comp-open").unwrap();
    let remove = r.hit("clip-remove").unwrap();
    assert!(
        (row.center().y - remove.center().y).abs() < 2.,
        "Remove should stay with the rest of the clip actions."
    );
    let mut c = r.app.session.p.clip(a).unwrap().clone();
    c.mute = true;
    r.app.session.apply(Command::Adjust(c)).unwrap();
    r.frame(vec![]);
    r.hit(&format!("clip-muted-{a}")).unwrap();
}

#[test]
fn unused_lane_controls_never_move_the_next_take_over_the_previous_waveform() {
    let (mut r, main, _) = two(1210., 810.);
    let mark = r.app.session.p.clip(main).unwrap().clone();
    let mut ids = vec![main];
    for _ in 0..3 {
        let id = r
            .app
            .session
            .apply(Command::PlaceAudio {
                block: mark.block,
                frame: 4800,
                trim: 0,
            })
            .unwrap();
        ids.push(id);
    }
    // Open the editor from the original, adding three alternate lanes.
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("comp-open").unwrap();
    r.frame(vec![]);
    for id in &ids[1..] {
        r.press("comp-add").unwrap();
        r.press(&format!("comp-add-{id}")).unwrap();
        r.frame(vec![]);
    }
    let mut previous = None;
    for id in &ids {
        let rect = r.hit(&format!("take-lane-{id}")).unwrap();
        if let Some(y) = previous {
            assert!(
                rect.top() > y,
                "Overlapping take lanes. Top {} after {y}",
                rect.top()
            );
        }
        previous = Some(rect.bottom());
    }
    let initial = r.hit(&format!("take-lane-{}", ids[3])).unwrap();
    let middle = r.hit(&format!("take-lane-{}", ids[1])).unwrap();
    r.drag(
        middle.left_center() + vec2(15., 0.),
        middle.right_center() - vec2(15., 0.),
    );
    r.frame(vec![]);
    assert_eq!(r.hit(&format!("take-lane-{}", ids[3])).unwrap(), initial);
    r.press(&format!("comp-remove-{}", ids[2])).unwrap();
    r.frame(vec![]);
    assert!(r.hit(&format!("take-lane-{}", ids[2])).is_err());
    assert!(r.hit(&format!("take-lane-{}", ids[1])).is_ok());
}
