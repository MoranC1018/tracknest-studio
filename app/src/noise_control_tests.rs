use super::*;
use crate::check::{key, type_in, Rig};
use eframe::egui::{vec2, Key, Modifiers};
use std::f64::consts::TAU;

fn settle(r: &mut Rig) {
    for _ in 0..2 {
        r.frame(vec![]);
        r.await_job().unwrap();
    }
    r.frame(vec![]);
    assert!(!r.app.active());
}
fn press(r: &mut Rig, control: &str) {
    r.press(control).unwrap();
    settle(r);
}
fn setup(wide: bool) -> (Rig, Id) {
    let (x, y) = if wide { (1260., 790.) } else { (980., 640.) };
    let mut r = Rig::new(x, y);
    let mut p = Project::new();
    let data = (0..48000)
        .map(|i| {
            let t = i as f64 / 48000.;
            let voice = if i > 12500 {
                (TAU * 220. * t).sin() * 0.22
            } else {
                0.
            };
            [
                (voice + 0.024 * (TAU * 125. * t).sin()) as f32,
                (voice * 0.92 + 0.022 * (TAU * 60. * t).sin()) as f32,
            ]
        })
        .collect();
    let id = p
        .add_audio("Duet", Asset::pcm(data, RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Lead").unwrap();
    p.place(t, id, 0).unwrap();
    p.place(t, id, 2 * PPQ).unwrap();
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    r.app.edit(id);
    settle(&mut r);
    press(&mut r, "channel-noise");
    (r, id)
}
fn image(r: &mut Rig, name: &str) {
    if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(path).join(format!("{name}.png")))
            .unwrap();
    }
}
#[test]
fn audition_three_signals_before_keyboard_apply_and_reset_at_compact_width() {
    let (mut r, id) = setup(false);
    let rev = r.app.session.rev;
    let dry = r.app.session.p.blocks[&id].clone();
    press(&mut r, "range-R");
    press(&mut r, "range-units");
    type_in(&mut r, "range-out", "10000").unwrap();
    image(&mut r, "Noise sample");
    press(&mut r, "noise-sample");
    type_in(&mut r, "noise-level", "15").unwrap();
    settle(&mut r);
    image(&mut r, "Compare noise");
    for name in [
        "noise-sample",
        "noise-level",
        "noise-apply",
        "noise-dry",
        "noise-reduced",
        "noise-removed",
        "noise-range",
    ] {
        let hit = r.hit(name).unwrap();
        assert!(
            hit.bottom() < 610. && hit.left() > 0. && hit.right() < 980.,
            "{name} {hit:?}"
        );
    }
    let mut signals = Vec::new();
    for name in ["noise-dry", "noise-reduced", "noise-removed"] {
        r.app.silent_preview = None;
        press(&mut r, name);
        assert_eq!(r.app.session.rev, rev);
        assert_eq!(r.app.session.p.media.len(), 1);
        let q = r
            .app
            .silent_preview
            .take()
            .expect("Preview never reached the monitor");
        let audio = crate::device::rehearse(&q, RATE, 225).unwrap();
        assert_eq!(audio.len(), 48000);
        assert!(audio.iter().all(|p| p[0] == 0.));
        signals.push(audio);
    }
    let n = |k: usize| signals[k][0..9000].iter().map(|p| p[1] * p[1]).sum::<f32>();
    assert!(n(1) < n(0) * 0.2);
    for i in 0..48000 {
        assert!((signals[0][i][1] - signals[1][i][1] - signals[2][i][1]).abs() < 1e-6);
    }
    for _ in 0..90 {
        if r.hit("noise-apply-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("noise-apply-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    settle(&mut r);
    let layer = r.app.session.p.blocks[&id].noise().unwrap();
    assert_eq!(layer.profiles[0], None);
    let stored = layer.profiles[1].unwrap();
    assert_eq!((stored.from, stored.to, stored.db), (0, 10000, 15));
    assert_eq!(r.app.session.rev, rev + 1);
    image(&mut r, "Noise applied");
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id], dry);
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r);
    press(&mut r, "noise-reset");
    assert_eq!(r.app.session.p.blocks[&id], dry);
    assert_eq!(r.app.session.p.media.len(), 1);
}
#[test]
fn drag_to_sample_and_keep_processing_on_the_selected_side() {
    let (mut r, id) = setup(true);
    press(&mut r, "range-L");
    let lane = r.hit("channel-wave-0").unwrap();
    r.drag(
        lane.left_center() + vec2(3., 0.),
        lane.left_center() + vec2(0.20 * lane.width(), 0.),
    );
    settle(&mut r);
    press(&mut r, "noise-sample");
    press(&mut r, "noise-apply");
    let left = r.app.session.p.blocks[&id].noise().unwrap().profiles[0].unwrap();
    assert!(left.to < 11000 && left.to - left.from > 8000);
    press(&mut r, "range-R");
    assert!(r.hit("noise-apply").is_err());
    let rev = r.app.session.rev;
    press(&mut r, "range-units");
    type_in(&mut r, "range-out", "2000").unwrap();
    press(&mut r, "noise-sample");
    assert!(r.hit("noise-apply").is_err());
    assert_eq!(r.app.session.rev, rev);
    type_in(&mut r, "range-out", "12000").unwrap();
    press(&mut r, "noise-sample");
    type_in(&mut r, "noise-level", "9").unwrap();
    press(&mut r, "noise-apply");
    let saved = r.app.session.p.blocks[&id].noise().unwrap().profiles;
    assert_eq!(saved[0], Some(left));
    assert_eq!(saved[1].unwrap().db, 9);
    image(&mut r, "Inputs restored");
    press(&mut r, "range-L");
    press(&mut r, "noise-range");
    press(&mut r, "noise-reset");
    let after = r.app.session.p.blocks[&id].noise().unwrap().profiles;
    assert_eq!(after, [None, saved[1]]);
    press(&mut r, "range-Both");
    press(&mut r, "noise-reset");
    assert!(r.app.session.p.blocks[&id].noise().is_none());
}

#[test]
fn launch_a_damaged_copy_rebuild_in_create_then_undo_and_save_as() {
    let (mut r, id) = setup(false);
    press(&mut r, "range-units");
    type_in(&mut r, "range-out", "11000").unwrap();
    press(&mut r, "noise-sample");
    press(&mut r, "noise-apply");
    let p = &r.app.session.p;
    let hash = p.blocks[&id].input_source().unwrap().to_owned();
    let dir = std::env::temp_dir().join(format!("Tracknest-cleanup-ui-{}", p.id));
    std::fs::create_dir(&dir).unwrap();
    let intact = dir.join("Original.nest");
    crate::storage::save(p, &intact).unwrap();
    let mut bytes = std::fs::read(&intact).unwrap();
    let offset = 48 + u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
    let index = p.media.keys().position(|k| k == &hash).unwrap();
    bytes[offset + index * 48000 * 8 + 372] ^= 1;
    let broken = dir.join("Test copy.nest");
    std::fs::write(&broken, &bytes).unwrap();
    let mut s = Rig::new(980., 640.);
    s.frame(vec![]);
    s.app.launch_file(broken.clone());
    settle(&mut s);
    assert_eq!(s.app.session.p.offline_count(), 1);
    assert!(
        s.app.notice().contains("Rebuild from original"),
        "{}",
        s.app.notice()
    );
    press(&mut s, "fit");
    let clip = s.app.session.p.tracks[0].clips[0].id;
    s.double(&format!("clip-{clip}")).unwrap();
    settle(&mut s);
    press(&mut s, "channel-noise");
    image(&mut s, "Rebuild from original");
    press(&mut s, "noise-rebuild");
    assert_eq!(s.app.session.p.offline_count(), 0);
    assert_eq!(s.app.session.p.media[&hash].hash().unwrap(), hash);
    key(&mut s, Key::Z, Modifiers::COMMAND);
    settle(&mut s);
    assert_eq!(s.app.session.p.offline_count(), 1);
    key(&mut s, Key::Y, Modifiers::COMMAND);
    settle(&mut s);
    assert_eq!(s.app.session.p.offline_count(), 0);
    let restored = dir.join("Recovered.nest");
    crate::storage::save(&s.app.session.p, &restored).unwrap();
    assert_eq!(crate::storage::open(&restored).unwrap().offline_count(), 0);
    assert!(std::fs::read(&broken).unwrap() == bytes);
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}
