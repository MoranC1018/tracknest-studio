//! Exercise the same controls as an artist. The session uses no input or output device.
use super::*;
use crate::check::{key, type_in, Rig};
use eframe::egui::{vec2, Key, Modifiers};
use std::f64::consts::TAU;

fn settle(r: &mut Rig) {
    for _ in 0..3 {
        r.frame(vec![]);
        r.await_job().unwrap();
    }
    assert!(!r.app.active());
}
fn press(r: &mut Rig, key: &str) {
    r.press(key).unwrap();
    settle(r);
}
fn setup(w: f32, h: f32) -> (Rig, Id) {
    let mut r = Rig::new(w, h);
    let mut p = Project::new();
    let mut phase = 0.;
    let data = (0..96000)
        .map(|i| {
            let (hz, u) = match i {
                2300..15800 => (196., i - 2300),
                18800..43800 => (233.08, i - 18800),
                48700..62200 => (293.66, i - 48700),
                70300..86300 => (261.63, i - 70300),
                _ => (0., 0),
            };
            let t = u as f64 / 48000.;
            let f = hz * (1. + 0.012 * (t * TAU * 5.2).sin() - 0.035 * (-22. * t).exp());
            phase += TAU * f / 48000.;
            let x = (0.16 * phase.sin() + 0.06 * (phase * 2.).sin() + 0.025 * (phase * 3.).cos())
                * (t * 90.).min(1.)
                * (-t * 1.1).exp();
            [x as f32, (0.75 * x) as f32]
        })
        .collect();
    let id = p
        .add_audio("Lead take", Asset::pcm(data, RATE, 2).unwrap())
        .unwrap();
    let track = p.add_track(0, "Voice").unwrap();
    let clip = p.place(track, id, 0).unwrap();
    p.place(track, id, 2 * BAR).unwrap();
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    settle(&mut r);
    press(&mut r, "fit");
    r.double(&format!("clip-{clip}")).unwrap();
    settle(&mut r);
    (r, id)
}
fn image(r: &mut Rig, title: &str) {
    if let Some(root) = std::env::var_os("TRACKNEST_CORRECTION_VIEWS") {
        r.screenshot(&PathBuf::from(root).join(format!("{title}.png")))
            .unwrap();
    }
}
fn preview(r: &mut Rig, tag: &str) -> Vec<[f32; 2]> {
    let rev = r.app.session.rev;
    r.app.silent_preview = None;
    press(r, tag);
    assert_eq!(rev, r.app.session.rev);
    let p = r
        .app
        .silent_preview
        .take()
        .unwrap_or_else(|| panic!("{}", r.app.notice()));
    crate::device::rehearse(&p, RATE, 192).unwrap()
}
#[test]
fn artist_compares_a_note_on_just_one_side_then_resets_on_a_compact_screen() {
    let (mut r, id) = setup(980., 640.);
    let original = r.app.session.p.blocks[&id].clone();
    press(&mut r, "channel-correct");
    press(&mut r, "range-L");
    let lane = r.hit("channel-wave-0").unwrap();
    r.drag(
        lane.left_center() + vec2(0.18 * lane.width(), 0.),
        lane.left_center() + vec2(0.47 * lane.width(), 0.),
    );
    settle(&mut r);
    type_in(&mut r, "correct-pitch", "35").unwrap();
    settle(&mut r);
    for name in [
        "correct-pitch",
        "correct-move",
        "correct-dry",
        "correct-hear",
        "correct-apply",
        "correct-reset",
    ] {
        let rect = r.hit(name).unwrap();
        assert!(
            rect.bottom() < 610. && rect.right() < 980. && rect.left() > 0.,
            "{name} {rect:?}"
        );
    }
    image(&mut r, "Choose a note");
    let dry = preview(&mut r, "correct-dry");
    let after = preview(&mut r, "correct-hear");
    assert_eq!(dry.len(), after.len());
    assert!(dry != after && dry.iter().chain(&after).all(|v| v[1] == 0.));
    assert_eq!(original, r.app.session.p.blocks[&id]);
    for _ in 0..110 {
        if r.hit("correct-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("correct-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    settle(&mut r);
    let saved = r.app.session.p.blocks[&id].clone();
    let inputs = &saved.route().unwrap().inputs;
    assert_eq!(inputs[0].corrections.changes()[0].settings().cents, 35);
    assert!(inputs[1].corrections.empty());
    assert_eq!(r.app.session.p.uses(id), 2);
    assert!(preview(&mut r, "correct-dry") == dry);
    assert!(preview(&mut r, "correct-hear") == after);
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id], original);
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id], saved);
    press(&mut r, "correct-reset");
    assert_eq!(r.app.session.p.blocks[&id], original);
}
#[test]
fn audio_menu_reaches_phrase_timing_and_a_saved_range_can_be_found_again() {
    let (mut r, id) = setup(1280., 810.);
    press(&mut r, "menu-Audio");
    press(&mut r, "menu-item-correct");
    press(&mut r, "range-units");
    type_in(&mut r, "range-in", "66000").unwrap();
    type_in(&mut r, "range-out", "94000").unwrap();
    type_in(&mut r, "correct-move", "-960").unwrap();
    settle(&mut r);
    let before = preview(&mut r, "correct-dry");
    let after = preview(&mut r, "correct-hear");
    let ending = |v: &[[f32; 2]]| v.iter().rposition(|x| x[0].abs() > 0.001).unwrap();
    // The context includes some of the preceding note. Check the phrase ending.
    assert_eq!(
        ending(&before[before.len() / 2..]),
        ending(&after[after.len() / 2..]) + 960
    );
    press(&mut r, "correct-apply");
    let saved = r.app.session.p.blocks[&id].clone();
    for lane in &saved.route().unwrap().inputs {
        let c = &lane.corrections.changes()[0];
        assert_eq!(c.range(), 66000..94000);
        assert_eq!(c.settings().frames, -960);
    }
    type_in(&mut r, "range-in", "62000").unwrap();
    press(&mut r, "correct-next");
    assert!(preview(&mut r, "correct-hear") == after);
    // Reopening a take starts with the whole trim. Show a usable saved
    // selection immediately instead of an overlap error on a valid document.
    r.app.wave = Default::default();
    settle(&mut r);
    let revision = r.app.session.rev;
    press(&mut r, "channel-correct");
    assert_eq!(r.app.session.rev, revision);
    assert!(preview(&mut r, "correct-hear") == after);
    // A deliberate range remains available when switching between tools.
    type_in(&mut r, "range-out", "95400").unwrap();
    press(&mut r, "channel-range");
    press(&mut r, "channel-correct");
    r.app.silent_preview = None;
    press(&mut r, "correct-hear");
    assert!(r.app.silent_preview.is_none());
    press(&mut r, "correct-next");
    assert!(preview(&mut r, "correct-hear") == after);
    image(&mut r, "Phrase timing");
    press(&mut r, "correct-reset");
    assert!(!r.app.session.p.blocks[&id].route().unwrap().corrected());
}
