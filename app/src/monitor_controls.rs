use super::*;
use crate::check::Rig;
use device::Monitor;

fn quiet() -> Monitor {
    Monitor {
        level_db: -18,
        mono: true,
        muted: true,
    }
}

#[test]
fn opening_a_song_and_creating_another_never_unmutes_the_window() {
    let tmp = crate::scratch::dir("quiet-window");
    let path = tmp.join("Quiet window.nest");
    let p = Project::new();
    storage::save(&p, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut r = Rig::new(980., 640.);
    r.app.listen.settings = quiet();
    r.app.listen.last = Some(device::PlaybackReport {
        sample_rate: RATE,
        delivered_frames: 555,
        ..Default::default()
    });
    r.app.load_path(path.clone(), false);
    r.await_job().unwrap();
    assert_eq!(r.app.session.p.id, p.id);
    assert!(r.app.silent);
    assert_eq!(r.app.listen.settings, quiet());
    assert_eq!(r.app.listen.last.unwrap().delivered_frames, 555);
    assert!(!r.app.session.dirty());
    // New has no picker and no stream.
    r.app.silent = false;
    r.app.perform(Intent::New);
    r.app.silent = true;
    assert_ne!(r.app.session.p.id, p.id);
    assert_eq!(r.app.listen.settings, quiet());
    assert_eq!(r.app.listen.last.unwrap().delivered_frames, 555);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(Studio::new().listen.settings, Monitor::default());
}

#[test]
fn stop_keeps_the_last_transfer_without_touching_song_history() {
    let mut a = Studio::silent();
    let d = Device::synthetic_playing();
    d.set_monitor(quiet());
    let mut out = [0.5_f32; 10];
    d.transfer_fixture(&[[0.1, -0.2], [1.1, 0.3]], &mut out);
    assert_eq!(out, [0.; 10]);
    a.start_audio(Ok(d), Transport::Song);
    a.stop(false);
    let r = a.listen.last.expect("lost callback counters");
    assert_eq!(
        (
            r.delivered_frames,
            r.missing_frames,
            r.starved_buffers,
            r.hot_frames
        ),
        (2, 3, 1, 1)
    );
    assert!(a.notice().contains("3 frames"));
    assert!(!a.session.dirty() && !a.session.can_undo());
}

use egui::{Event, Key, Modifiers};
fn key(r: &mut Rig, code: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key: code,
            physical_key: Some(code),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
}
fn settle(r: &mut Rig) {
    for _ in 0..4 {
        r.frame(vec![]);
    }
}
fn shot(r: &mut Rig, name: &str) {
    if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(path).join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn level_mono_and_mute_are_visible_in_the_footer_without_changing_the_mix() {
    for (w, h) in [(980., 640.), (1360., 820.)] {
        let mut r = Rig::new(w, h);
        settle(&mut r);
        let snapshot = serde_json::to_vec(&r.app.session.p).unwrap();
        r.press("monitor").unwrap();
        settle(&mut r);
        let slider = r.hit("monitor-level").unwrap();
        assert!(slider.width() > 140.);
        r.click(slider.center());
        assert_eq!(slider, r.hit("monitor-level").unwrap(), "jump on level");
        assert!((-32..=-28).contains(&r.app.listen.settings.level_db));
        r.press("monitor-mono").unwrap();
        assert_eq!(slider, r.hit("monitor-level").unwrap(), "jump on mono");
        r.press("monitor-mute").unwrap();
        assert_eq!(slider, r.hit("monitor-level").unwrap(), "jump on mute");
        assert!(r.app.listen.settings.mono && r.app.listen.settings.muted);
        let inspect = r.hit("monitor-output").unwrap();
        assert!(inspect.bottom() < r.hit("monitor").unwrap().top());
        r.press("monitor-output").unwrap();
        assert!(r.hit("monitor-no-device").is_ok());
        assert!(!r.app.active() && r.app.endpoint.is_none());
        assert!(r.hit("monitor-muted").is_ok());
        settle(&mut r);
        assert_eq!(
            slider,
            r.hit("monitor-level").unwrap(),
            "the level control jumped after mute or inspect"
        );
        let bounds = r.hit("monitor-window").unwrap();
        for action in [
            "blank-record",
            "blank-pattern",
            "blank-beat",
            "blank-import",
        ] {
            assert!(
                !bounds.intersects(r.hit(action).unwrap()),
                "covered {action} at {w}"
            );
        }
        shot(&mut r, &format!("Monitor at {w}"));
        r.press("monitor").unwrap();
        settle(&mut r);
        assert!(r.hit("monitor-level").is_err());
        assert!(r.hit("monitor-muted").is_ok());
        r.press("monitor").unwrap();
        settle(&mut r);
        r.press("monitor-unity").unwrap();
        assert_eq!(
            r.app.listen.settings,
            Monitor {
                level_db: 0,
                mono: true,
                muted: true
            }
        );
        r.press("monitor-mute").unwrap();
        r.press("monitor-mono").unwrap();
        assert_eq!(r.app.listen.settings, Monitor::default());
        assert_eq!(serde_json::to_vec(&r.app.session.p).unwrap(), snapshot);
        assert!(!r.app.session.can_undo() && !r.app.session.dirty());
        r.press("blank-beat").unwrap();
        settle(&mut r);
        assert_eq!(r.app.page, Page::Create);
        assert!(r.hit("monitor-window").is_err());
    }
}
#[test]
fn search_opens_monitor_with_keyboard_level_control_and_escape_returns_to_the_song() {
    let mut r = Rig::new(980., 640.);
    settle(&mut r);
    key(
        &mut r,
        Key::K,
        Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        },
    );
    r.frame(vec![Event::Text("headphones".into())]);
    key(&mut r, Key::Enter, Modifiers::NONE);
    settle(&mut r);
    assert!(r.hit("monitor-focused").is_ok());
    key(&mut r, Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(r.app.listen.settings.level_db, -1);
    key(&mut r, Key::Escape, Modifiers::NONE);
    settle(&mut r);
    assert!(r.hit("monitor-level").is_err());
    assert!(!r.app.active() && r.app.silent_preview.is_none() && r.app.endpoint.is_none());
    assert_eq!(r.app.page, Page::Arrange);
}

#[test]
fn playback_gaps_stay_visible_and_a_new_result_replaces_the_previous_one() {
    let mut r = Rig::new(980., 640.);
    let d = Device::synthetic_playing();
    d.transfer_fixture(&[[0.4, 0.4]], &mut [1.; 960]);
    r.app.start_audio(Ok(d), Transport::Song);
    r.app.stop(false);
    settle(&mut r);
    assert!(r.hit("monitor-gap").is_ok());
    r.press("monitor").unwrap();
    settle(&mut r);
    assert!(r.hit("monitor-last").is_ok());
    assert!(r.hit("monitor-missing").is_ok());
    shot(&mut r, "Monitor gap");
    let next = Device::synthetic_playing();
    next.transfer_fixture(&[[0.4, 0.4]; 256], &mut [1.; 512]);
    r.app.start_audio(Ok(next), Transport::Song);
    settle(&mut r);
    assert!(r.hit("monitor-live").is_ok());
    assert!(r.hit("monitor-gap").is_err() && r.hit("monitor-missing").is_err());
    r.app.stop(false);
    settle(&mut r);
    assert!(r.hit("monitor-last").is_ok() && r.hit("monitor-live").is_err());
}
#[test]
fn keyboard_stop_keeps_the_take_even_with_a_monitor_control_focused() {
    for k in [Key::Escape, Key::Space] {
        let mut r = Rig::new(980., 640.);
        r.app.page = Page::Create;
        r.app
            .start_audio(Ok(Device::synthetic_recording()), Transport::Recording);
        settle(&mut r);
        r.press("monitor").unwrap();
        settle(&mut r);
        let tag = r.hit("simulated-input").unwrap();
        let monitor = r.hit("monitor").unwrap();
        assert!(!tag.intersects(monitor));
        assert!(
            r.hit("monitor-output").is_err(),
            "no probing during recording"
        );
        assert!(r.hit("monitor-focused").is_ok());
        key(&mut r, k, Modifiers::NONE);
        settle(&mut r);
        assert!(!r.app.active());
        assert_eq!(r.app.session.p.media.len(), 1);
        assert_eq!(r.app.session.p.blocks.len(), 1);
    }
}
