use super::*;
use crate::check::{key, type_in, Rig};
use eframe::egui::{Key, Modifiers};

fn setup(width: f32, height: f32) -> (Rig, Id, Vec<[f32; 2]>) {
    setup_pair(width, height, false)
}
fn setup_pair(width: f32, height: f32, overlap: bool) -> (Rig, Id, Vec<[f32; 2]>) {
    let data: Vec<_> = (0..48000)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 48000.;
            [(t * 190.).sin() * 0.24, (t * 250.).cos() * 0.18]
        })
        .collect();
    let mut dirty = data.clone();
    dirty[16000][1] = 0.9;
    if overlap {
        dirty[16000][0] = -0.91;
        dirty[16001][0] = 0.95;
    }
    dirty[32000][0] = -0.95;
    let mut r = Rig::new(width, height);
    let mut p = Project::new();
    let id = p
        .add_audio("Double vocal", Asset::pcm(dirty, RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Refrain").unwrap();
    p.place(t, id, PPQ).unwrap();
    p.place(t, id, 3 * PPQ).unwrap();
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    r.app.edit(id);
    settle(&mut r);
    r.press("channel-repair").unwrap();
    (r, id, data)
}
fn settle(r: &mut Rig) {
    for _ in 0..2 {
        r.frame(vec![]);
        r.await_job().unwrap();
    }
    r.frame(vec![]);
}
fn image(r: &mut Rig, label: &str) {
    if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(path).join(format!("{label}.png")))
            .unwrap();
    }
}
fn check(r: &Rig, id: Id, i: u64) -> [f32; 2] {
    let p = &r.app.session.p;
    let b = &p.blocks[&id];
    let a = &p.media[b.source().unwrap()];
    b.route()
        .unwrap()
        .repaired_sample(&mut a.reader().unwrap(), i)
        .unwrap()
}
#[test]
fn highlighting_is_separate_from_preview_and_repair_at_compact_width() {
    let (mut r, id, dry) = setup(980., 640.);
    let rev = r.app.session.rev;
    image(&mut r, "Repair panel");
    r.press("click-find").unwrap();
    settle(&mut r);
    assert!(r.app.notice().contains("right"), "{}", r.app.notice());
    image(&mut r, "Possible click");
    for name in [
        "click-next",
        "click-back",
        "range-in",
        "range-out",
        "repair-before",
        "repair-after",
        "click-preview",
        "click-heal",
    ] {
        let b = r.hit(name).unwrap();
        assert!(
            b.left() > 0. && b.right() < 980. && b.bottom() < 610.,
            "{name} {b:?}"
        );
    }
    for name in ["repair-before", "repair-after", "click-preview"] {
        r.press(name).unwrap();
        settle(&mut r);
        assert_eq!(r.app.session.rev, rev);
        assert_eq!(check(&r, id, 16000)[1], 0.9);
        assert!(!r.app.active() && !r.app.warning, "{}", r.app.notice());
    }
    for _ in 0..72 {
        if r.hit("click-heal-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("click-heal-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    settle(&mut r);
    let fixed = check(&r, id, 16000);
    assert!((fixed[1] - dry[16000][1]).abs() < 0.0001);
    assert_eq!(fixed[0], dry[16000][0]);
    assert_eq!(r.app.session.rev, rev + 1);
    image(&mut r, "Healed click");
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r);
    assert_eq!(check(&r, id, 16000)[1], 0.9);
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r);
    assert_eq!(check(&r, id, 16000), fixed);
    r.press("click-next").unwrap();
    settle(&mut r);
    assert!(r.app.notice().contains("left"), "{}", r.app.notice());
    r.press("click-back").unwrap();
    settle(&mut r);
    assert!(r.hit("click-back").is_err());
    r.hit("click-find").unwrap();
    assert_eq!(check(&r, id, 32000)[0], -0.95);
    assert_eq!(r.app.session.rev, rev + 3);
}
#[test]
fn type_a_range_on_the_left_and_reject_early_or_overlong_requests() {
    let (mut r, id, dry) = setup(1340., 800.);
    let rev = r.app.session.rev;
    r.press("range-L").unwrap();
    r.press("range-units").unwrap();
    type_in(&mut r, "range-out", "480").unwrap();
    r.press("click-find").unwrap();
    settle(&mut r);
    assert!(r.app.notice().contains("No isolated"), "{}", r.app.notice());
    assert!(r.hit("click-back").is_err());
    type_in(&mut r, "range-out", "1").unwrap();
    assert!(r.hit("click-heal").is_err());
    type_in(&mut r, "range-out", "32001").unwrap();
    type_in(&mut r, "range-in", "31700").unwrap();
    assert!(r.hit("click-heal").is_err());
    type_in(&mut r, "range-in", "32000").unwrap();
    r.hit("click-heal").unwrap();
    r.press("click-preview").unwrap();
    settle(&mut r);
    assert_eq!(r.app.session.rev, rev);
    r.press("click-heal").unwrap();
    settle(&mut r);
    assert_eq!(r.app.session.rev, rev + 1);
    assert_eq!(check(&r, id, 16000)[1], 0.9);
    assert!((check(&r, id, 32000)[0] - dry[32000][0]).abs() < 0.0001);
}

#[test]
fn next_visits_both_inputs_at_the_same_frame_even_if_the_first_is_skipped() {
    for heal in [false, true] {
        let (mut r, id, dry) = setup_pair(980., 640., true);
        let rev = r.app.session.rev;
        r.press("click-find").unwrap();
        settle(&mut r);
        assert!(
            r.app.notice().contains("left at frame 16000"),
            "{}",
            r.app.notice()
        );
        if heal {
            r.press("click-heal").unwrap();
            settle(&mut r);
            assert!(
                r.app.notice().contains("2 frames on left"),
                "{}",
                r.app.notice()
            );
            assert!((check(&r, id, 16000)[0] - dry[16000][0]).abs() < 0.0001);
        }
        r.press("click-next").unwrap();
        settle(&mut r);
        assert!(
            r.app.notice().contains("right at frame 16000"),
            "{}",
            r.app.notice()
        );
        assert_eq!(check(&r, id, 16000)[1], 0.9);
        r.press("click-heal").unwrap();
        settle(&mut r);
        assert!(
            r.app.notice().contains("1 frame on right"),
            "{}",
            r.app.notice()
        );
        r.press("click-next").unwrap();
        settle(&mut r);
        assert!(
            r.app.notice().contains("left at frame 32000"),
            "{}",
            r.app.notice()
        );
        assert_eq!(r.app.session.rev, rev + 1 + u64::from(heal));
    }
}

#[test]
fn play_the_proposed_frame_with_context_through_the_detached_monitor() {
    let (mut r, id, dry) = setup(980., 640.);
    let rev = r.app.session.rev;
    r.press("click-find").unwrap();
    settle(&mut r);
    let mut compare = |name: &str| {
        r.press(name).unwrap();
        settle(&mut r);
        assert!(!r.app.active());
        let score = r
            .app
            .silent_preview
            .take()
            .expect("A preview should be prepared before opening any hardware");
        assert_eq!(score.blocks[&id], r.app.session.p.blocks[&id]);
        assert_eq!(score.tracks.len(), 1);
        let heard = crate::device::rehearse(&score, RATE, 213).unwrap();
        assert_eq!(heard.len(), 24001);
        assert!(heard.iter().all(|f| f[0] == 0.));
        heard
    };
    let original = compare("repair-before");
    assert_eq!(compare("repair-after"), original);
    let candidate = compare("click-preview");
    assert_eq!(&candidate[..12000], &original[..12000]);
    assert_eq!(&candidate[12001..], &original[12001..]);
    let gain = 10_f32.powf(-6. / 20.);
    assert!((original[12000][1] - 0.9 * gain).abs() < 0.00001);
    assert!((candidate[12000][1] - dry[16000][1] * gain).abs() < 0.00001);
    assert_eq!(r.app.session.rev, rev);
    assert_eq!(check(&r, id, 16000)[1], 0.9);
}
