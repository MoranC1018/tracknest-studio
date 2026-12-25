//! Performance editing via visible controls, without an audio endpoint.
use super::*;
use crate::check::{key, type_in, Rig};
use egui::{Event, Key, Modifiers, PointerButton};

fn wait_for_ui(r: &mut Rig) {
    for _ in 0..4 {
        r.frame(vec![]);
    }
}
fn press(r: &mut Rig, name: &str) {
    r.press(name).unwrap();
    wait_for_ui(r);
}
fn right(r: &mut Rig, name: &str, end: Option<&str>) {
    let p = r.hit(name).unwrap().center();
    let q = end.map(|s| r.hit(s).unwrap().center()).unwrap_or(p);
    for (pos, pressed) in [(p, true), (q, false)] {
        r.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
        if pressed && end.is_some() {
            for i in 1..=8 {
                r.frame(vec![Event::PointerMoved(p + (q - p) * (i as f32 / 8.))]);
            }
        }
    }
    wait_for_ui(r);
}
fn shot(r: &mut Rig, title: &str) {
    if let Some(root) = std::env::var_os("TRACKNEST_PLAYING_VIEWS") {
        r.screenshot(&PathBuf::from(root).join(format!("{title}.png")))
            .unwrap();
    }
}
fn setup(w: f32, h: f32) -> (Rig, Id, Id, Id) {
    let mut r = Rig::new(w, h);
    let mut p = Project::new();
    let b = p.add(Block::notes(
        "Back porch",
        "steel-strings",
        BAR,
        vec![
            Note::new(57, 0, PPQ),
            Note::new(57, PPQ, PPQ),
            Note::new(64, 0, PPQ),
            Note::new(61, 0, PPQ),
            Note::new(66, PPQ * 2, PPQ),
            Note::new(64, PPQ * 3, PPQ),
        ],
    ));
    let t = p.add_track(0, "Acoustic").unwrap();
    let a = p.place(t, b, 0).unwrap();
    let c = p.place(t, b, BAR).unwrap();
    r.app.session = Session::from_project(p);
    wait_for_ui(&mut r);
    press(&mut r, "fit");
    (r, b, a, c)
}
fn audition(r: &mut Rig, what: &str) -> Vec<[f32; 2]> {
    let rev = r.app.session.rev;
    r.app.silent_preview = None;
    press(r, what);
    let p = r.app.silent_preview.take().expect("preview");
    assert_eq!(rev, r.app.session.rev);
    crate::device::rehearse(&p, RATE, 384).unwrap()
}
#[test]
fn try_paired_strings_on_a_linked_pattern_before_applying_or_undoing() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let (mut r, block, a, b) = setup(w, h);
        r.double(&format!("clip-{a}")).unwrap();
        wait_for_ui(&mut r);
        let before = r.app.session.p.blocks[&block].clone();
        let preview = audition(&mut r, "try-melody");
        let rev = r.app.session.rev;
        crate::check::pick_sound(&mut r, "paired-strings").unwrap();
        assert_eq!(r.app.sound, "paired-strings");
        assert_eq!(r.app.session.rev, rev);
        let after = audition(&mut r, "try-melody");
        assert!(preview != after);
        assert_eq!(r.app.session.p.blocks[&block], before);
        press(&mut r, "apply-sound");
        assert_eq!(r.app.session.p.uses(block), 2);
        assert_eq!(r.app.session.p.clip(b).unwrap().block, block);
        let now = &r.app.session.p.blocks[&block];
        assert_eq!(now.notes_ref(), before.notes_ref());
        assert!(matches!(&now.kind, Kind::Notes { preset, .. } if preset == "paired-strings"));
        assert!(audition(&mut r, "try-melody") == after);
        if w > 1000. {
            shot(&mut r, "Paired Strings");
        }
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        assert_eq!(r.app.session.p.blocks[&block], before);
    }
}

#[test]
fn stereo_picker_previews_each_voice_without_modifying_the_linked_phrase() {
    for (sound, title) in [
        ("bright-upright", "Bright Upright"),
        ("air-lead", "Air Lead"),
        ("unison-saw", "Unison Saw"),
        ("brass-saw", "Brass Saw"),
        ("drift-lead", "Drift Lead"),
        ("air-clap", "Air Clap"),
        ("live-snare", "Live Snare"),
        ("loose-hat", "Loose Hat"),
        ("picked-bass", "Picked Bass"),
        ("stage-kick", "Stage Kick"),
        ("rim-click", "Rim Click"),
    ] {
        let (mut r, id, a, _) = if matches!(sound, "air-clap" | "brass-saw") {
            setup(980., 640.)
        } else {
            setup(1370., 835.)
        };
        r.double(&format!("clip-{a}")).unwrap();
        wait_for_ui(&mut r);
        let old = r.app.session.p.blocks[&id].clone();
        crate::check::pick_sound(&mut r, sound).unwrap();
        let preview = audition(&mut r, "try-melody");
        assert!(preview.iter().any(|z| z[0].abs() > 0.001));
        assert_eq!(
            preview.iter().any(|z| (z[0] - z[1]).abs() > 0.001),
            !matches!(
                sound,
                "picked-bass" | "stage-kick" | "rim-click" | "brass-saw" | "drift-lead"
            ),
            "{sound}"
        );
        assert_eq!(r.app.session.p.blocks[&id], old);
        press(&mut r, "apply-sound");
        assert_eq!(r.app.session.p.uses(id), 2);
        assert!(
            matches!(&r.app.session.p.blocks[&id].kind,Kind::Notes{preset,..} if preset==sound)
        );
        assert!(audition(&mut r, "try-melody") == preview);
        if matches!(
            sound,
            "air-lead" | "picked-bass" | "brass-saw" | "drift-lead"
        ) {
            shot(&mut r, title);
        }
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        assert_eq!(r.app.session.p.blocks[&id], old);
    }
}

#[test]
fn collapsed_hints_name_only_pinned_fields_and_distinguish_explicit_zero() {
    let (r, id, placement, _) = setup(980., 640.);
    let mut b = r.app.session.p.blocks[&id].clone();
    let mut c = r.app.session.p.clip(placement).unwrap().clone();
    let hint = playing_ui::clip_description(&b, &c);
    assert_eq!(hint.trim(), "Right-click for Performance.");
    let Kind::Notes { notes, playing, .. } = &mut b.kind else {
        unreachable!()
    };
    assert_eq!(
        playing_ui::note_description(&notes[0], *playing),
        "Right-click for Performance."
    );
    playing.tone_db = Some(-6);
    notes[1].playing.tone_db = Some(0);
    let hint = playing_ui::note_description(&notes[1], *playing);
    assert!(
        hint.contains("Note")
            && hint.contains("Tone +0 dB")
            && hint.contains("Pattern")
            && hint.contains("Tone -6 dB"),
        "{hint}"
    );
    assert!(!hint.contains("Tuning") && !hint.contains("Attack"));
    c.playing.cents = Some(-3);
    c.span = Some(PPQ);
    let hint = playing_ui::clip_description(&b, &c);
    assert!(hint.contains("Tuning -3 cents") && hint.contains("Tone -6 dB"));
    assert_eq!(hint.matches("Tone").count(), 1);
    assert!(!hint.contains("Individual"));
    c.span = None;
    assert!(playing_ui::clip_description(&b, &c).contains("Individual"));
}

#[test]
fn grid_audition_respects_overrides_on_the_nested_drum_clip() {
    let mut r = Rig::new(1280., 810.);
    wait_for_ui(&mut r);
    press(&mut r, "blank-beat");
    press(&mut r, "step-0-0");
    let g = crate::beats::Grid::read(&r.app.session.p, r.app.focus).unwrap();
    let row = g.rows[0].as_ref().unwrap();
    let mut placement = r.app.session.p.track(row.track).unwrap().clips[0].clone();
    placement.playing.cents = Some(100);
    r.app.apply(Command::Adjust(placement));
    wait_for_ui(&mut r);
    for key in ["step-0-0", "beat-sound-0"] {
        right(&mut r, key, None);
        let original = audition(&mut r, "touch-original");
        type_in(&mut r, "touch-cents", "-140").unwrap();
        assert!(
            original == audition(&mut r, "touch-hear"),
            "clip wins for {key}"
        );
        type_in(&mut r, "touch-attack", "6").unwrap();
        assert!(original != audition(&mut r, "touch-hear"));
        if key == "step-0-0" {
            shot(&mut r, "Nested kick");
        }
        press(&mut r, "touch-cancel");
    }
}

#[test]
fn one_placement_carries_a_different_touch_without_changing_its_sibling() {
    let (mut r, b, a, c) = setup(980., 640.);
    let original = r.app.session.p.blocks[&b].clone();
    right(&mut r, &format!("clip-{c}"), None);
    for name in [
        "touch-cents",
        "touch-tone",
        "touch-attack",
        "touch-damp",
        "touch-reset",
        "touch-apply",
        "touch-cancel",
        "touch-hear",
        "touch-original",
    ] {
        let area = r.hit(name).unwrap();
        assert!(
            area.left() > 0. && area.right() < 980. && area.bottom() < 610.,
            "{name}: {area:?}"
        );
    }
    type_in(&mut r, "touch-tone", "6").unwrap();
    type_in(&mut r, "touch-attack", "-3").unwrap();
    type_in(&mut r, "touch-damp", "14").unwrap();
    assert!(r.app.session.p.clip(c).unwrap().playing.empty());
    shot(&mut r, "One repeat");
    let before = audition(&mut r, "touch-original");
    let after = audition(&mut r, "touch-hear");
    assert!(before != after);
    press(&mut r, "touch-apply");
    let settings = r.app.session.p.clip(c).unwrap().playing;
    assert_eq!(settings.attack_db, Some(-3));
    assert_eq!(settings.damp_db_s, Some(14));
    assert_eq!(settings.tone_db, Some(6));
    assert_eq!(r.app.session.rev, 1);
    assert!(r.app.session.p.clip(a).unwrap().playing.empty());
    assert_eq!(r.app.session.p.blocks[&b], original);
    r.hit(&format!("clip-touch-{c}")).unwrap();
    assert!(r.hit(&format!("clip-touch-{a}")).is_err());
    press(&mut r, "clip-touch");
    type_in(&mut r, "touch-cents", "24").unwrap();
    key(&mut r, Key::Escape, Modifiers::NONE);
    wait_for_ui(&mut r);
    assert!(r.hit("touch-apply").is_err());
    assert_eq!(r.app.session.p.clip(c).unwrap().playing, settings);
    press(&mut r, "clip-touch");
    press(&mut r, "touch-reset");
    assert!(audition(&mut r, "touch-hear") == before);
    press(&mut r, "touch-apply");
    assert!(r.app.session.p.clip(c).unwrap().playing.empty());
    key(&mut r, Key::Z, Modifiers::COMMAND);
    assert_eq!(r.app.session.p.clip(c).unwrap().playing, settings);
}
#[test]
fn right_click_edits_a_shared_note_and_right_drag_keeps_erasing() {
    let (mut r, b, a, _) = setup(1320., 810.);
    r.double(&format!("clip-{a}")).unwrap();
    wait_for_ui(&mut r);
    press(&mut r, "pattern-touch");
    type_in(&mut r, "touch-cents", "-7").unwrap();
    press(&mut r, "touch-apply");
    let count = r.app.session.p.blocks[&b].notes_ref().len();
    right(&mut r, "note-1", None);
    assert_eq!(r.app.session.p.blocks[&b].notes_ref().len(), count);
    type_in(&mut r, "touch-attack", "5").unwrap();
    type_in(&mut r, "touch-damp", "18").unwrap();
    shot(&mut r, "One string");
    let before = audition(&mut r, "touch-original");
    let after = audition(&mut r, "touch-hear");
    assert!(before != after);
    press(&mut r, "touch-apply");
    let saved = r.app.session.p.blocks[&b].clone();
    assert_eq!(r.app.session.p.uses(b), 2);
    let Kind::Notes { playing, notes, .. } = &saved.kind else {
        unreachable!()
    };
    assert_eq!(playing.cents, Some(-7));
    assert_eq!(notes[1].playing.attack_db, Some(5));
    assert_eq!(notes[1].playing.cents, None);
    assert_eq!(notes[1].playing.damp_db_s, Some(18));
    assert!(notes[0].playing.empty());
    r.hit("note-touch-1").unwrap();
    press(&mut r, "note-touch");
    press(&mut r, "touch-inherit-attack");
    press(&mut r, "touch-apply");
    let changed = &r.app.session.p.blocks[&b].notes_ref()[1].playing;
    assert_eq!((changed.attack_db, changed.damp_db_s), (None, Some(18)));
    key(&mut r, Key::Z, Modifiers::COMMAND);
    wait_for_ui(&mut r);
    right(&mut r, "note-0", Some("note-1"));
    assert!(r.hit("touch-apply").is_err());
    assert_eq!(r.app.session.p.blocks[&b].notes_ref().len(), count - 2);
    key(&mut r, Key::Z, Modifiers::COMMAND);
    assert_eq!(r.app.session.p.blocks[&b], saved);
}
#[test]
fn drum_tuning_and_one_hit_are_edited_separately_and_audition_uses_the_kit() {
    let mut r = Rig::new(1280., 810.);
    wait_for_ui(&mut r);
    press(&mut r, "blank-beat");
    for pad in [
        "step-0-0",
        "step-0-8",
        "step-2-4",
        "step-2-12",
        "step-4-0",
        "step-4-2",
        "step-4-4",
        "step-4-6",
    ] {
        press(&mut r, pad);
    }
    let group = r.app.focus;
    let kit = |r: &Rig| crate::beats::Grid::read(&r.app.session.p, group).unwrap();
    let b = kit(&r).rows[0].as_ref().unwrap().block;
    let a = audition(&mut r, "beat-sound-0");
    right(&mut r, "beat-sound-0", None);
    type_in(&mut r, "touch-cents", "-120").unwrap();
    type_in(&mut r, "touch-damp", "30").unwrap();
    press(&mut r, "touch-apply");
    assert!(a != audition(&mut r, "beat-sound-0"));
    right(&mut r, "step-0-8", None);
    type_in(&mut r, "touch-attack", "4").unwrap();
    shot(&mut r, "Individual drum hit");
    press(&mut r, "touch-apply");
    assert_eq!(kit(&r).hits(), 8);
    let Kind::Notes { playing, .. } = &r.app.session.p.blocks[&b].kind else {
        unreachable!()
    };
    assert_eq!(playing.cents, Some(-120));
    assert_eq!(playing.damp_db_s, Some(30));
    assert!(kit(&r).note(0, 0).unwrap().playing.empty());
    assert_eq!(kit(&r).note(0, 8).unwrap().playing.attack_db, Some(4));
    type_in(&mut r, "beat-velocity", "60").unwrap();
    assert_eq!(kit(&r).note(0, 8).unwrap().playing.attack_db, Some(4));
    right(&mut r, "step-4-0", Some("step-4-6"));
    assert_eq!(kit(&r).hits(), 4);
}

#[test]
fn typed_zero_masks_one_inherited_field_and_apply_is_keyboard_accessible() {
    let (mut r, b, a, _) = setup(980., 640.);
    r.double(&format!("clip-{a}")).unwrap();
    wait_for_ui(&mut r);
    press(&mut r, "pattern-touch");
    type_in(&mut r, "touch-tone", "8").unwrap();
    type_in(&mut r, "touch-damp", "5").unwrap();
    press(&mut r, "touch-apply");
    right(&mut r, "note-0", None);
    type_in(&mut r, "touch-tone", "0").unwrap();
    for _ in 0..35 {
        if r.hit("touch-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("touch-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    wait_for_ui(&mut r);
    assert!(r.hit("touch-apply").is_err());
    let Kind::Notes { playing, notes, .. } = &r.app.session.p.blocks[&b].kind else {
        unreachable!()
    };
    assert_eq!(notes[0].playing.tone_db, Some(0));
    assert_eq!(notes[0].playing.over(*playing).damp_db_s, Some(5));
    assert_eq!(notes[1].playing.over(*playing).tone_db, Some(8));
    shot(&mut r, "Inherited tone");
    for k in ["pattern-touch", "note-touch"] {
        let b = r.hit(k).unwrap();
        assert!(b.right() <= 980. && b.bottom() < 610., "{k} {b:?}");
    }
}

#[test]
fn octave_ring_follows_the_upright_with_listen_apply_and_reset() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let (mut r, b, a, c) = setup(w, h);
        r.double(&format!("clip-{a}")).unwrap();
        wait_for_ui(&mut r);
        press(&mut r, "pattern-touch");
        assert!(r.hit("touch-ring").is_err());
        press(&mut r, "touch-cancel");
        crate::check::pick_sound(&mut r, "bright-upright").unwrap();
        press(&mut r, "apply-sound");
        press(&mut r, "pattern-touch");
        let before = audition(&mut r, "touch-original");
        type_in(&mut r, "touch-ring", "85").unwrap();
        let after = audition(&mut r, "touch-hear");
        assert!(before != after);
        assert!(r.hit("touch-apply").unwrap().bottom() < h - 5.);
        assert!(r.hit("touch-inherit-ring").unwrap().right() < w - 5.);
        shot(
            &mut r,
            if w < 1000. {
                "Upright compact"
            } else {
                "Octave ring"
            },
        );
        press(&mut r, "touch-apply");
        assert_eq!(r.app.session.p.clip(c).unwrap().block, b);
        let Kind::Notes { playing, .. } = &r.app.session.p.blocks[&b].kind else {
            unreachable!()
        };
        assert_eq!(playing.octave_ring, Some(85));
        assert!(playing_ui::settings_line("Shared", *playing).contains("Octave ring 85%"));
        press(&mut r, "pattern-touch");
        press(&mut r, "touch-inherit-ring");
        assert!(audition(&mut r, "touch-hear") == before);
        press(&mut r, "touch-apply");
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        press(&mut r, "pattern-touch");
        assert!(audition(&mut r, "touch-original") == after);
        press(&mut r, "touch-cancel");

        // Switching sounds must neither apply the ring to a second voice
        // nor strand a dormant value with no way to clear it.
        crate::check::pick_sound(&mut r, "hammer-piano").unwrap();
        press(&mut r, "apply-sound");
        press(&mut r, "pattern-touch");
        assert!(r.hit("touch-ring").is_err());
        let inactive = audition(&mut r, "touch-original");
        press(&mut r, "touch-inherit-ring");
        assert!(audition(&mut r, "touch-hear") == inactive);
        press(&mut r, "touch-apply");
        assert!(crate::storage::required_version(&r.app.session.p) < 23);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        assert_eq!(crate::storage::required_version(&r.app.session.p), 23);
        crate::check::pick_sound(&mut r, "bright-upright").unwrap();
        press(&mut r, "apply-sound");
        press(&mut r, "pattern-touch");
        assert!(audition(&mut r, "touch-original") == after);
    }
}

#[test]
fn drum_body_can_be_auditioned_per_piece_and_pinned_for_one_hit() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let mut r = Rig::new(w, h);
        wait_for_ui(&mut r);
        for name in [
            "blank-beat",
            "step-1-0",
            "step-1-8",
            "beat-sounds",
            "beat-swap-1-stage-kick",
        ] {
            press(&mut r, name);
        }
        right(&mut r, "beat-sound-1", None);
        let dry = audition(&mut r, "touch-original");
        type_in(&mut r, "touch-body", "85").unwrap();
        let weighted = audition(&mut r, "touch-hear");
        assert!(dry != weighted);
        assert!(r.hit("touch-apply").unwrap().bottom() < h - 5.);
        assert!(r.hit("touch-inherit-body").unwrap().right() < w - 5.);
        shot(
            &mut r,
            if w > 1000. {
                "Drum body"
            } else {
                "Drum body compact"
            },
        );
        press(&mut r, "touch-apply");
        assert_eq!(crate::storage::required_version(&r.app.session.p), 24);
        right(&mut r, "step-1-0", None);
        type_in(&mut r, "touch-body", "0").unwrap();
        press(&mut r, "touch-apply");
        let kit = crate::beats::Grid::read(&r.app.session.p, r.app.focus).unwrap();
        assert_eq!(kit.note(1, 0).unwrap().playing.drum_body, Some(0));
        assert_eq!(kit.note(1, 8).unwrap().playing.drum_body, None);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        right(&mut r, "beat-sound-1", None);
        assert!(audition(&mut r, "touch-original") == weighted);
        press(&mut r, "touch-inherit-body");
        assert!(audition(&mut r, "touch-hear") == dry);
        press(&mut r, "touch-cancel");
        for name in ["beat-sounds", "beat-swap-1-punch-kick"] {
            press(&mut r, name);
        }
        right(&mut r, "beat-sound-1", None);
        assert!(r.hit("touch-body").is_err());
        let untouched = audition(&mut r, "touch-original");
        press(&mut r, "touch-inherit-body");
        assert!(audition(&mut r, "touch-hear") == untouched);
        press(&mut r, "touch-apply");
        assert!(crate::storage::required_version(&r.app.session.p) < 24);
    }
}

#[test]
fn bass_contact_interaction_only_changes_the_selected_playing_layer() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let (mut r, b, a, c) = setup(w, h);
        r.app.session.p.tracks[0].name = "Picked Bass".into();
        let mut part = r.app.session.p.blocks[&b].clone();
        let Kind::Notes { notes, preset, .. } = &mut part.kind else {
            unreachable!()
        };
        *preset = "picked-bass".into();
        *notes = vec![
            Note::new(33, 0, PPQ),
            Note::new(36, PPQ, PPQ),
            Note::new(40, PPQ * 3, PPQ),
        ];
        r.app.session.apply(Command::Edit(part)).unwrap();
        wait_for_ui(&mut r);
        right(&mut r, &format!("clip-{a}"), None);
        let dry = audition(&mut r, "touch-original");
        type_in(&mut r, "touch-contact", "90").unwrap();
        let wet = audition(&mut r, "touch-hear");
        assert!(dry != wet);
        assert!(r.hit("touch-apply").unwrap().bottom() < h - 5.);
        assert!(r.hit("touch-inherit-contact").unwrap().right() < w - 5.);
        shot(
            &mut r,
            if w > 1000. {
                "String contact"
            } else {
                "String contact compact"
            },
        );
        press(&mut r, "touch-apply");
        let local = r.app.session.p.clip(a).unwrap().playing;
        assert_eq!(local.string_contact, Some(90));
        assert!(playing_ui::settings_line("Clip", local).contains("String contact 90%"));
        assert!(r.app.session.p.clip(c).unwrap().playing.empty());
        right(&mut r, &format!("clip-{a}"), None);
        press(&mut r, "touch-inherit-contact");
        assert!(audition(&mut r, "touch-hear") == dry);
        press(&mut r, "touch-apply");
        key(&mut r, Key::Z, Modifiers::COMMAND);
        wait_for_ui(&mut r);
        right(&mut r, &format!("clip-{a}"), None);
        assert!(audition(&mut r, "touch-original") == wet);
        press(&mut r, "touch-cancel");
    }
}
