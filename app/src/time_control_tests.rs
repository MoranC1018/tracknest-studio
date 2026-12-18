use super::*;
use crate::{
    check::{key, type_in, Rig},
    elastic::Settings,
};
use egui::{Key, Modifiers};

fn setup(w: f32, h: f32) -> (Rig, Id) {
    let mut r = Rig::new(w, h);
    let mut p = Project::new();
    let pcm = (0..88200)
        .map(|i| {
            let x = (std::f64::consts::TAU * 220. * i as f64 / 44100.).sin() as f32;
            let a = (0.55 + 0.35 * (i as f32 * 0.00022).sin()) * x;
            [a, a * 0.6]
        })
        .collect();
    let id = p
        .add_audio("Lower harmony", Asset::pcm(pcm, 44100, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Harmony").unwrap();
    let c = p.place(t, id, 3 * PPQ).unwrap();
    p.place(t, id, 8 * PPQ).unwrap();
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    r.app
        .session
        .apply(Command::Tempo {
            at: BAR,
            bpm: 120000,
        })
        .unwrap();
    r.app.select_clip(c, false);
    r.app.edit(id);
    r.frame(vec![]);
    r.await_job().unwrap();
    r.frame(vec![]);
    r.press("channel-time").unwrap();
    (r, id)
}

fn idle(r: &mut Rig) {
    r.await_job().unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
}
fn image(r: &mut Rig, name: &str) {
    if let Some(p) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(p).join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn compact_edit_hear_fit_type_and_apply_are_separate() {
    let (mut r, id) = setup(980., 640.);
    let rev = r.app.session.rev;
    assert_eq!(r.app.session.p.uses(id), 2);
    image(&mut r, "Before");
    for k in [
        "timing-length",
        "timing-target",
        "timing-units",
        "timing-pitch",
        "timing-beats",
        "timing-fit",
        "timing-original",
        "timing-hear",
        "timing-apply",
        "timing-reset",
    ] {
        let b = r.hit(k).unwrap();
        assert!(
            b.right() < 980. && b.left() > 0. && b.bottom() < 610. && b.top() > 0.,
            "{k} {b:?}"
        );
    }
    let wave = r.hit("channel-wave-1").unwrap();
    r.drag(wave.center(), wave.left_center());
    type_in(&mut r, "timing-pitch", "3.27").unwrap();
    type_in(&mut r, "timing-beats", "4").unwrap();
    r.press("timing-fit").unwrap();
    image(&mut r, "Compact fit");
    for k in ["timing-original", "timing-hear"] {
        r.press(k).unwrap();
        idle(&mut r);
        assert!(!r.app.active());
        assert_eq!(r.app.session.rev, rev);
        assert_eq!(
            r.app.session.p.blocks[&id].time_pitch(),
            Settings::default()
        );
    }
    for _ in 0..64 {
        if r.hit("timing-apply-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("timing-apply-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    idle(&mut r);
    let fx = Settings {
        length: 1.0625,
        cents: 327,
    };
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        fx,
        "{}",
        r.app.notice()
    );
    assert_eq!(
        r.app.session.p.blocks[&id].audio_frames(&r.app.session.p),
        Some(102000)
    );
    assert_eq!(r.app.session.rev, rev + 1);
    r.app.history(false);
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        Settings::default()
    );
    r.app.history(true);
    idle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id].time_pitch(), fx);
    r.press("timing-reset").unwrap();
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        Settings::default()
    );
    r.app.history(false);
    idle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id].time_pitch(), fx);
}
#[test]
fn precise_time_entry_cancel_and_reject_an_impossible_fit() {
    let (mut r, id) = setup(1350., 825.);
    let rev = r.app.session.rev;
    type_in(&mut r, "timing-beats", "28").unwrap();
    r.press("timing-fit").unwrap();
    assert!(r.app.notice().contains("200%"), "{}", r.app.notice());
    type_in(&mut r, "timing-pitch", "-2.05").unwrap();
    type_in(&mut r, "timing-target", "0:01.875").unwrap();
    assert!(!r.app.warning, "{}", r.app.notice());
    image(&mut r, "Timing");
    r.press("timing-apply").unwrap();
    idle(&mut r);
    let fx = Settings {
        length: 0.9375,
        cents: -205,
    };
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        fx,
        "{}",
        r.app.notice()
    );
    r.press("timing-units").unwrap();
    type_in(&mut r, "timing-target", "97713").unwrap();
    image(&mut r, "Target frames");
    r.press("timing-apply").unwrap();
    r.app
        .job
        .as_ref()
        .unwrap()
        .abort
        .store(true, Ordering::Release);
    idle(&mut r);
    assert_eq!(r.app.session.p.blocks[&id].time_pitch(), fx);
    assert_eq!(r.app.session.rev, rev + 1);
    r.press("timing-apply").unwrap();
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].audio_frames(&r.app.session.p),
        Some(97713)
    );
    type_in(&mut r, "timing-length", "115").unwrap();
    r.press("timing-apply").unwrap();
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        Settings {
            length: 1.15,
            cents: -205
        }
    );
}

#[test]
fn preview_can_audition_a_shorter_draft_even_when_an_existing_slice_would_be_cut() {
    let (mut r, id) = setup(980., 640.);
    let mut clip = r.app.session.p.clip(r.app.selected()[0]).unwrap().clone();
    clip.offset = 50000;
    clip.span = Some(34000);
    r.app.session.apply(Command::Adjust(clip)).unwrap();
    idle(&mut r);
    let rev = r.app.session.rev;
    type_in(&mut r, "timing-length", "50").unwrap();
    r.press("timing-hear").unwrap();
    idle(&mut r);
    assert!(!r.app.warning, "{}", r.app.notice());
    assert_eq!(r.app.session.rev, rev);
    r.press("timing-apply").unwrap();
    idle(&mut r);
    assert!(
        r.app.notice().contains("trimmed placement"),
        "{}",
        r.app.notice()
    );
    assert_eq!(r.app.session.rev, rev);
    assert_eq!(
        r.app.session.p.blocks[&id].time_pitch(),
        Settings::default()
    );
}

#[test]
fn cursor_and_selected_occurrence_have_distinct_musical_references() {
    let (mut r, id) = setup(980., 640.);
    r.press("timing-origin").unwrap();
    r.press("timing-fit").unwrap();
    r.press("timing-apply").unwrap();
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].audio_frames(&r.app.session.p),
        Some(120000)
    );
    r.press("timing-origin").unwrap();
    r.press("timing-fit").unwrap();
    r.press("timing-apply").unwrap();
    idle(&mut r);
    assert_eq!(
        r.app.session.p.blocks[&id].audio_frames(&r.app.session.p),
        Some(102000)
    );
}
