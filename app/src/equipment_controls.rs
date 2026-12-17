//! Exercise the actual chooser without querying an endpoint or opening a stream.
use super::*;
use crate::{
    capture::InputRoute,
    check::{key, Rig},
};
use egui::{Event, Key, Modifiers};

fn settle(r: &mut Rig) {
    for _ in 0..4 {
        r.frame(vec![]);
    }
}
fn tap(r: &mut Rig, name: &str) {
    r.press(name)
        .unwrap_or_else(|e| panic!("{name} | {e} | {}", r.app.notice()));
    settle(r);
}
fn quiet(r: &mut Rig, code: Key) {
    key(r, code, Modifiers::NONE);
    settle(r);
}
fn shot(r: &mut Rig, name: &str) {
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        let path = PathBuf::from(dir).join(format!("Chooser {name}.png"));
        assert!(!path.exists());
        r.screenshot(&path).unwrap();
    }
}
fn ready(w: f32, h: f32) -> Rig {
    let mut r = Rig::new(w, h);
    r.app.simulate_equipment().unwrap();
    settle(&mut r);
    r
}
fn chosen(r: &mut Rig) {
    tap(r, "blank-record");
    tap(r, "choose-devices");
    tap(r, "port-input-2");
    tap(r, "port-output-2");
    tap(r, "ports-confirm");
    assert_eq!(r.app.endpoint.as_ref().unwrap().input_channels, 4);
    assert!(!r.app.active());
}

#[test]
fn equipment_set_a_pair_keep_input_off_and_cancel_without_changing_anything() {
    for (w, h) in [(980., 640.), (1360., 820.)] {
        let mut r = ready(w, h);
        let before = serde_json::to_vec(&r.app.session.p).unwrap();
        let rev = r.app.session.rev;
        tap(&mut r, "blank-record");
        tap(&mut r, "choose-devices");
        let card = r.hit("ports-panel").unwrap();
        assert!(card.min.x >= 0. && card.max.x <= w && card.min.y >= 0. && card.max.y <= h);
        for id in [
            "port-input-0",
            "port-input-2",
            "port-output-0",
            "port-output-2",
            "ports-close",
            "ports-confirm",
            "ports-refresh",
        ] {
            assert!(card.contains_rect(r.hit(id).unwrap()), "{id} is offscreen");
        }
        tap(&mut r, "port-input-2");
        tap(&mut r, "port-output-2");
        assert!(r.app.endpoint.is_none() && !r.app.active());
        if w < 1000. {
            shot(&mut r, "pair")
        }
        quiet(&mut r, Key::Escape);
        assert!(r.app.endpoint.is_none() && r.hit("ports-panel").is_err());
        tap(&mut r, "check-devices");
        assert_eq!(r.app.endpoint.as_ref().unwrap().input_channels, 1);
        tap(&mut r, "choose-devices");
        tap(&mut r, "port-input-2");
        tap(&mut r, "port-output-2");
        tap(&mut r, "ports-confirm");
        let p = r.app.endpoint.clone().unwrap();
        assert_eq!(
            (
                p.input_channels,
                p.output_channels,
                p.input_rate,
                p.output_rate
            ),
            (4, 2, 44100, 48000)
        );
        assert_eq!(r.app.input_route, InputRoute::Mix);
        tap(&mut r, "input-stereo");
        tap(&mut r, "input-swap");
        assert_eq!(r.app.input_route, InputRoute::Stereo(1, 0));
        tap(&mut r, "check-devices");
        assert_eq!(r.app.endpoint.as_ref(), Some(&p));
        assert_eq!(r.app.input_route, InputRoute::Stereo(1, 0));
        tap(&mut r, "choose-devices");
        tap(&mut r, "port-input-0");
        tap(&mut r, "ports-close");
        assert_eq!(r.app.endpoint.as_ref(), Some(&p));
        assert_eq!(r.app.input_route, InputRoute::Stereo(1, 0));
        assert_eq!(before, serde_json::to_vec(&r.app.session.p).unwrap());
        assert!(r.app.session.rev == rev && !r.app.active() && !r.app.session.dirty());
    }
}

#[test]
fn equipment_monitor_switch_revokes_recording_and_cable_permission_but_retains_the_chosen_input() {
    let mut r = ready(980., 640.);
    chosen(&mut r);
    tap(&mut r, "input-one");
    tap(&mut r, "timing-setup");
    r.app.prepare_test_return(960, None).unwrap();
    tap(&mut r, "timing-agree");
    tap(&mut r, "timing-start");
    r.await_job().unwrap();
    settle(&mut r);
    assert_eq!(r.app.timing_readback(), Some((1, 960, 960)));
    tap(&mut r, "timing-agree");
    tap(&mut r, "monitor");
    tap(&mut r, "choose-output");
    assert!(r.hit("port-input-0").is_err());
    tap(&mut r, "port-output-0");
    shot(&mut r, "output");
    tap(&mut r, "ports-confirm");
    assert!(r.app.endpoint.is_none() && r.app.timing_readback().is_none());
    assert!(!r.app.active() && !r.app.listen.settings.muted);
    quiet(&mut r, Key::Escape);
    tap(&mut r, "check-devices");
    let p = r.app.endpoint.as_ref().unwrap();
    assert_eq!(p.input_channels, 4);
    assert_eq!(p.output, "Built-in speakers");
    assert_eq!(r.app.input_route, InputRoute::Mix);
    tap(&mut r, "input-one");
    assert_eq!(r.app.input_route, InputRoute::Mono(0));
    shot(&mut r, "timing");
    r.app.prepare_test_return(1440, None).unwrap();
    tap(&mut r, "timing-start");
    assert!(r.app.timing_readback().is_none());
    assert!(!r.app.active() && !r.app.session.dirty());
}

#[test]
fn equipment_find_and_keyboard_cannot_trigger_playback_and_choices_stay_out_of_projects() {
    let mut r = ready(980., 640.);
    let dir = crate::scratch::dir("equipment");
    let path = dir.join("Quiet.nest");
    storage::save(&r.app.session.p, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    key(&mut r, Key::K, Modifiers::COMMAND);
    r.frame(vec![Event::Text("audio devices".into())]);
    quiet(&mut r, Key::Enter);
    r.hit("ports-panel").unwrap();
    key(&mut r, Key::S, Modifiers::COMMAND);
    key(&mut r, Key::K, Modifiers::COMMAND);
    settle(&mut r);
    assert!(r.app.finder.is_none() && !r.file_job_pending());
    quiet(&mut r, Key::ArrowDown);
    quiet(&mut r, Key::ArrowDown);
    quiet(&mut r, Key::ArrowRight);
    quiet(&mut r, Key::ArrowDown);
    quiet(&mut r, Key::ArrowDown);
    r.hit("port-input-picked-2").unwrap();
    r.hit("port-output-picked-2").unwrap();
    tap(&mut r, "ports-confirm");
    let checked = r.app.endpoint.clone().unwrap();
    assert_eq!(checked.input_channels, 4);
    assert!(!r.app.active());
    r.app.launch_file(path.clone());
    r.await_job().unwrap();
    settle(&mut r);
    assert!(r.app.endpoint.is_none());
    tap(&mut r, "blank-record");
    tap(&mut r, "check-devices");
    assert_eq!(r.app.endpoint.as_ref(), Some(&checked));
    let mut separate = ready(980., 640.);
    tap(&mut separate, "blank-record");
    tap(&mut separate, "check-devices");
    assert_ne!(separate.app.endpoint.as_ref(), Some(&checked));
    assert_eq!(bytes, std::fs::read(&path).unwrap());
    assert!(!r.app.active() && !r.app.session.dirty());
}

#[test]
fn equipment_after_unplugging_never_switches_the_bus_or_starts_the_default_mic() {
    let mut r = ready(980., 640.);
    chosen(&mut r);
    tap(&mut r, "choose-devices");
    r.app.unplug_example_input();
    tap(&mut r, "ports-confirm");
    r.hit("ports-problem").unwrap();
    assert!(r.hit("ports-panel").is_ok() && !r.app.active());
    tap(&mut r, "ports-refresh");
    assert!(r.hit("port-input-picked-0").is_err());
    shot(&mut r, "removed");
    tap(&mut r, "ports-close");
    tap(&mut r, "check-devices");
    assert!(r.app.endpoint.is_none());
    tap(&mut r, "record-confirm");
    assert!(!r.app.active());
    tap(&mut r, "choose-devices");
    tap(&mut r, "port-input-0");
    tap(&mut r, "ports-confirm");
    assert_eq!(r.app.endpoint.as_ref().unwrap().input_channels, 1);
    assert!(!r.app.session.dirty());
}

#[test]
fn equipment_starts_silent_and_the_chooser_is_an_explicit_step() {
    let mut r = Rig::new(980., 640.);
    for _ in 0..4 {
        r.frame(vec![]);
    }
    r.press("blank-record").unwrap();
    r.frame(vec![]);
    r.hit("check-devices").unwrap();
    assert!(r.app.endpoint.is_none() && !r.app.active());
    r.press("choose-devices").unwrap();
    for _ in 0..4 {
        r.frame(vec![]);
    }
    r.hit("ports-panel").unwrap();
    assert!(r.app.endpoint.is_none() && !r.app.active());
}

#[test]
fn equipment_refusal_clears_record_readiness_without_forgetting_the_chosen_devices() {
    let mut r = ready(980., 640.);
    chosen(&mut r);
    tap(&mut r, "input-stereo");
    let original = r.app.listen.selected.clone();
    r.app
        .start_audio(Err("Input permission denied".into()), Transport::Recording);
    assert_eq!(r.app.listen.selected, original);
    assert!(
        !r.app.active() && r.app.endpoint.is_none(),
        "Recheck the pair after a failed start"
    );
    assert!(r.app.notice().contains("permission denied"));
    assert!(!r.app.session.dirty() && r.app.session.p.media.is_empty());
    tap(&mut r, "check-devices");
    assert_eq!(r.app.input_route, InputRoute::Mix);
    assert_eq!(r.app.endpoint.as_ref().unwrap().input_channels, 4);
}

#[test]
fn equipment_unplugging_a_recording_keeps_the_captured_pair_once_but_revokes_the_next_start() {
    let mut r = ready(980., 640.);
    chosen(&mut r);
    tap(&mut r, "input-stereo");
    let selected = r.app.listen.selected.clone();
    let input = [0.2, -0.3, 0.8, 0.9].repeat(44100);
    let expected = Asset::pcm(vec![[0.2, -0.3]; 44100], 44100, 2)
        .unwrap()
        .hash()
        .unwrap();
    r.app.simulate_checked_take(&input).unwrap();
    settle(&mut r);
    assert!(r.app.active() && r.hit("choose-devices").is_err());
    r.app.choose_equipment(true);
    assert!(r.app.equipment.is_none());
    tap(&mut r, "monitor");
    assert!(r.hit("choose-output").is_err());
    r.app.unplug_example_input();
    r.app.device.as_ref().unwrap().disconnect_fixture();
    settle(&mut r);
    assert!(!r.app.active() && r.app.held_take.is_none());
    assert_eq!(r.app.session.p.media.len(), 1);
    assert_eq!(r.app.session.p.media[&expected].frames, 44100);
    assert_eq!(r.app.session.p.pending_takes.len(), 1);
    assert_eq!(r.app.listen.selected, selected);
    assert!(r.app.endpoint.is_none(), "Stale recording route");
    assert!(r.app.notice().contains("interrupted"));
    assert!(r.app.session.undo());
    assert!(r.app.session.p.media.is_empty());
    assert!(r.app.session.redo());
    assert_eq!(r.app.session.p.media[&expected].hash().unwrap(), expected);
}

#[test]
fn equipment_keyboard_applies_an_output_without_arming_or_auditioning_anything() {
    for w in [980., 1400.] {
        let mut r = ready(w, 640.);
        tap(&mut r, "monitor");
        tap(&mut r, "choose-output");
        quiet(&mut r, Key::ArrowDown);
        quiet(&mut r, Key::ArrowDown);
        r.hit("port-output-picked-2").unwrap();
        for _ in 0..10 {
            if r.hit("ports-confirm-focused").is_ok() {
                break;
            }
            quiet(&mut r, Key::Tab);
        }
        r.hit("ports-confirm-focused").unwrap();
        quiet(&mut r, Key::Enter);
        assert!(r.app.equipment.is_none());
        assert_eq!(r.app.rehearsal_devices().unwrap(), (None, true));
        assert!(r
            .app
            .listen
            .output
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .contains("Headphones"));
        assert!(!r.app.active() && r.app.silent_preview.is_none() && !r.app.session.dirty());
    }
}
