//! The real egui controls without a device, window or native chooser.
use super::*;
use crate::{
    beats::{Grid as Kit, SOUNDS},
    check::Rig,
};
use egui::{Event, Key, Modifiers};

fn key(r: &mut Rig, k: Key, m: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key: k,
            physical_key: Some(k),
            pressed,
            repeat: false,
            modifiers: m,
        }]);
    }
}
fn press(r: &mut Rig, name: &str) {
    r.press(name).unwrap();
    r.frame(vec![]);
}
fn spot(r: &Rig, row: usize, step: u16) -> Pos2 {
    r.hit(&format!("step-{row}-{step}")).unwrap().center()
}
fn hit(r: &mut Rig, row: usize, step: u16) {
    let p = spot(r, row, step);
    r.click(p);
    r.frame(vec![]);
}
fn kit(r: &Rig) -> Kit {
    Kit::read(&r.app.session.p, r.app.focus).unwrap()
}
fn begin(w: f32, h: f32) -> Rig {
    let mut r = Rig::new(w, h);
    r.frame(vec![]);
    let mut prev = 0.;
    for k in [
        "blank-record",
        "blank-pattern",
        "blank-beat",
        "blank-import",
    ] {
        let a = r.hit(k).unwrap();
        assert!(a.left() > prev && a.right() < w);
        prev = a.right();
    }
    press(&mut r, "blank-beat");
    assert_eq!(r.app.page, Page::Create);
    assert!(r.app.session.p.tracks.is_empty() && !r.app.active());
    assert_eq!(kit(&r).hits(), 0);
    r
}
fn shot(r: &mut Rig, name: &str) {
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.frame(vec![Event::PointerGone]);
        for _ in 0..10 {
            r.frame(vec![]);
        }
        r.screenshot(&std::path::PathBuf::from(dir).join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn drum_sounds_menu_changes_the_selected_row_and_keeps_grid_edits_live() {
    for (w, h) in [(980., 640.), (1420., 866.)] {
        let mut r = begin(w, h);
        for (i, step) in [(1, 0), (1, 8), (2, 4), (2, 12)] {
            hit(&mut r, i, step);
        }
        for (row, name, step) in [
            (1, "punch-kick", 6),
            (2, "wire-snare", 14),
            (3, "air-clap", 4),
            (4, "pedal-hat", 2),
            (4, "loose-hat", 1),
            (2, "live-snare", 9),
            (1, "stage-kick", 11),
            (7, "rim-click", 0),
        ] {
            let old = kit(&r).sound(row);
            let rev = r.app.session.rev;
            let count = kit(&r).hits();
            let top = r.hit("beat-sounds").unwrap();
            assert!(top.right() < w && top.bottom() < spot(&r, 0, 0).y);
            press(&mut r, "beat-sounds");
            if name == "punch-kick" && w > 1200. {
                shot(&mut r, "Drum sounds");
            }
            let target = format!("beat-swap-{row}-{name}");
            let option = r.hit(&target).unwrap();
            assert!(option.right() < w && option.bottom() < h - 30.);
            press(&mut r, &target);
            assert_eq!(kit(&r).sound(row).0, name);
            assert_eq!(r.app.session.rev, rev + 1);
            assert_eq!(kit(&r).hits(), count);
            let replaced = kit(&r).sound(row);
            key(&mut r, Key::Z, Modifiers::COMMAND);
            r.frame(vec![]);
            assert_eq!(kit(&r).sound(row).0, old.0);
            assert!(
                !r.app.alert.contains(replaced.name()),
                "Undo left the wrong drum in the status bar: {}",
                r.app.alert
            );
            key(&mut r, Key::Y, Modifiers::COMMAND);
            r.frame(vec![]);
            hit(&mut r, row, step);
            let grid = kit(&r);
            assert_eq!(grid.note(row, step).unwrap().key, old.1);
            assert_eq!(grid.sound(row).0, name);
            assert_eq!(grid.hits(), count + 1);
            assert!(r.hit("beat-swing-apply").unwrap().bottom() < h - 30.);
        }
        for step in [0, 4, 6, 8, 10, 12, 14] {
            hit(&mut r, 4, step);
        }
        if w < 1200. {
            shot(&mut r, "Alternate kit");
        }
    }
}

#[test]
fn compact_and_wide_gesture_fill_every_skipped_step_in_both_directions() {
    for (w, h) in [(980., 640.), (1420., 866.)] {
        let mut r = begin(w, h);
        let last = r.hit("step-6-15").unwrap();
        assert!(last.right() < w && last.bottom() < h - 30. && last.width() >= 18.);
        assert!(r.hit("beat-swing-apply").unwrap().bottom() < h - 30.);
        let first = spot(&r, 4, 0);
        let end = spot(&r, 4, 15);
        let initial = r.app.session.rev;
        r.drag(first, end);
        assert_eq!(r.app.session.rev, initial + 1);
        assert_eq!(kit(&r).hits(), 16);
        assert_eq!(spot(&r, 4, 15), end);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(kit(&r).hits(), 0);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        r.drag(end, first);
        assert_eq!(kit(&r).hits(), 0);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        let point = spot(&r, 4, 3);
        let n = kit(&r).note(4, 3).unwrap().clone();
        r.wheel(point, 1.);
        let after = kit(&r);
        let m = after.note(4, 3).unwrap();
        assert!(m.velocity > n.velocity);
        assert_eq!((m.id, m.at), (n.id, n.at));
        for (i, steps) in [
            (0, &[0, 6, 8, 10, 15][..]),
            (2, &[4, 12]),
            (3, &[12]),
            (5, &[3, 5, 11, 13]),
            (6, &[7, 14]),
        ] {
            for k in steps {
                hit(&mut r, i, *k)
            }
        }
        let old = r.app.session.rev;
        press(&mut r, "beat-swing-60");
        assert_eq!(
            r.app.session.rev, old,
            "choosing the strength must not change timing"
        );
        press(&mut r, "beat-swing-apply");
        assert_eq!(kit(&r).swing(), Some(60));
        hit(&mut r, 0, 11);
        assert_eq!(kit(&r).note(0, 11).unwrap().at, 11 * 240 + 48);
        let mute = kit(&r).rows[0].as_ref().unwrap().track;
        press(&mut r, "beat-mute-0");
        assert!(r.app.session.p.track(mute).unwrap().mix.mute);
        press(&mut r, "beat-mute-0");
        if w == 980. {
            shot(&mut r, "Compact beat");
        } else {
            shot(&mut r, "Beat pattern");
        }
        let old = r.app.session.rev;
        press(&mut r, "beat-hear");
        assert_eq!(r.app.session.rev, old);
        let p = r.app.silent_preview.take().unwrap();
        assert_eq!(Kit::read(&p, r.app.focus).unwrap().hits(), kit(&r).hits());
        press(&mut r, "beat-sound-1");
        let one = r.app.silent_preview.take().unwrap();
        let block = &one.blocks[&one.tracks[0].clips[0].block];
        assert_eq!(block.notes_ref().len(), 1);
        assert_eq!(block.notes_ref()[0].key, SOUNDS[1].1);
        assert_eq!(r.app.session.rev, old);
        assert!(!r.app.active());
    }
}
#[test]
fn create_and_find_open_the_same_grid_and_arrows_enter_delete_tab_have_local_scope() {
    for by_find in [true, false] {
        let mut r = Rig::new(980., 640.);
        r.frame(vec![]);
        if by_find {
            key(&mut r, Key::K, Modifiers::COMMAND);
            r.frame(vec![Event::Text("drum grid".into())]);
            key(&mut r, Key::Enter, Modifiers::NONE);
            r.frame(vec![]);
        } else {
            press(&mut r, "page-Create");
            press(&mut r, "create-beat");
        }
        assert_eq!(kit(&r).hits(), 0);
        hit(&mut r, 0, 0);
        r.hit("beat-focused").unwrap();
        key(&mut r, Key::ArrowRight, Modifiers::NONE);
        key(&mut r, Key::ArrowDown, Modifiers::NONE);
        key(&mut r, Key::Enter, Modifiers::SHIFT);
        assert_eq!(kit(&r).note(1, 1).unwrap().velocity, 1.);
        key(&mut r, Key::Delete, Modifiers::NONE);
        assert_eq!(kit(&r).hits(), 1);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(kit(&r).hits(), 2);
        key(&mut r, Key::Tab, Modifiers::NONE);
        assert!(r.hit("beat-focused").is_err());
        assert!(!r.app.active());
    }
}
#[test]
fn brush_and_frame_are_reachable_on_the_last_two_rows() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let mut r = begin(w, h);
        for (i, name) in ["brush-snare", "frame-drum"].iter().enumerate() {
            let row = crate::beats::Sound::index(name).unwrap();
            let step = i as u16 + 5;
            hit(&mut r, row, step);
            let grid = kit(&r);
            assert_eq!(grid.note(row, step).unwrap().key, SOUNDS[row].1);
        }
        assert_eq!(kit(&r).hits(), 2);
        r.app.history(false);
        assert_eq!(kit(&r).hits(), 1);
    }
}
#[test]
fn bars_stay_editable_when_returning_through_tracks_nested_grid_and_breadcrumb() {
    let mut r = begin(980., 640.);
    for row in 0..7 {
        hit(&mut r, row, row as u16);
    }
    press(&mut r, "beat-repeat");
    let g = r.app.focus;
    assert_eq!(kit(&r).bars, 2);
    assert_eq!(kit(&r).hits(), 14);
    hit(&mut r, 6, 31);
    press(&mut r, "beat-empty");
    assert_eq!(kit(&r).bars, 3);
    press(&mut r, "beat-trim");
    assert_eq!(kit(&r).bars, 2);
    press(&mut r, "beat-prev");
    r.hit("step-0-0").unwrap();
    press(&mut r, "beat-next");
    r.hit("step-0-16").unwrap();
    press(&mut r, "beat-arrange");
    assert_eq!(r.app.scope(), 0);
    let pos = r.hit(&format!("bin-{g}")).unwrap();
    assert!(pos.bottom() < 610.);
    let target = r.hit("drop-0").unwrap().left_center() + egui::vec2(2., 0.);
    r.drag(pos.center(), target);
    let c = r.app.selected()[0];
    r.double(&format!("clip-{c}")).unwrap();
    r.frame(vec![]);
    assert_eq!(r.app.scope(), g);
    press(&mut r, "beat-grid");
    assert_eq!(r.app.focus, g);
    assert!(r.hit("put").is_err());
    press(&mut r, "beat-arrange");
    assert_eq!(r.app.scope(), g);
    press(&mut r, "back");
    assert_eq!(r.app.scope(), 0);
    assert_eq!(r.app.selected(), &[c]);
    r.app.session.p.validate().unwrap();
}
#[test]
fn choosing_original_or_kit_midi_leaves_the_song_unchanged() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    press(&mut r, "page-Export");
    press(&mut r, "export-midi");
    assert!(!r.app.delivery.literal_keys);
    press(&mut r, "midi-percussion");
    assert!(r.app.delivery.literal_keys);
    press(&mut r, "midi-percussion");
    assert!(!r.app.delivery.literal_keys && !r.app.session.dirty());
}
#[test]
fn keyboard_and_mute_targets_are_clear_of_the_last_row_and_neighbors() {
    for (w, h) in [(980., 640.), (1420., 866.)] {
        let mut r = begin(w, h);
        hit(&mut r, 6, 0);
        let velocity = r.hit("beat-velocity").unwrap();
        let pad = r.hit("step-6-1").unwrap();
        assert!(
            velocity.top() > pad.bottom() + 3.,
            "The hit fields cover the last row {velocity:?} {pad:?}"
        );
        let m = r.hit("beat-mute-6").unwrap();
        let s = r.hit("beat-solo-6").unwrap();
        assert!(
            m.right() + 1. <= s.left(),
            "Two channel buttons overlap {m:?} {s:?}"
        );
        // egui computes repeats from the set of keys held on the prior frame.
        key(&mut r, Key::ArrowRight, Modifiers::NONE);
        let space = |pressed| Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let initial = r.app.session.rev;
        r.frame(vec![space(true)]);
        assert_eq!(r.app.session.rev, initial + 1);
        let before = r.app.session.rev;
        r.frame(vec![space(true)]);
        r.frame(vec![space(false)]);
        assert_eq!(
            r.app.session.rev, before,
            "Holding a key must not erase the selected hit"
        );
    }
}
#[test]
fn changing_the_offset_keeps_a_hand_played_velocity_exact() {
    let mut r = begin(980., 640.);
    hit(&mut r, 4, 1);
    let t = kit(&r).rows[4].as_ref().unwrap().block;
    let mut b = r.app.session.p.blocks[&t].clone();
    b.notes_mut().unwrap()[0].velocity = 0.81257;
    r.app.session.apply(Command::Edit(b)).unwrap();
    press(&mut r, "beat-late");
    key(&mut r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("52".into())]);
    key(&mut r, Key::Enter, Modifiers::NONE);
    let q = kit(&r);
    let n = q.note(4, 1).unwrap();
    assert_eq!(n.at, 292);
    assert_eq!(n.velocity, 0.81257);
}
