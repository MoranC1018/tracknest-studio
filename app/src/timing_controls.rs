use super::*;
use crate::capture::InputRoute;
use crate::check::Rig;
use egui::{Event, Key, Modifiers};

fn snapshot(r: &mut Rig, name: &str) {
    if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        let path = PathBuf::from(folder).join(format!("Cable {name}.png"));
        assert!(!path.exists());
        r.screenshot(&path).unwrap();
    }
}
fn setup() -> Rig {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("blank-record").unwrap();
    r.app.checked_ports(Endpoints {
        input: "Synthetic return".into(),
        output: "Silent output".into(),
        input_channels: 2,
        output_channels: 2,
        binding: None,
        input_rate: 44100,
        output_rate: 48000,
    });
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("input-one").unwrap();
    r.press("timing-setup").unwrap();
    r
}
fn feed(r: &mut Rig, n: i64, end: Option<usize>) {
    r.app.prepare_test_return(n, end).unwrap();
    r.press("timing-agree").unwrap();
    r.press("timing-start").unwrap();
    r.frame(vec![]);
}
fn run(r: &mut Rig, n: i64) {
    feed(r, n, None);
    r.await_job().unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(!r.app.active());
}
fn key(r: &mut Rig, key: Key) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
}

#[test]
fn setup_and_checkbox_cannot_start_a_stream_and_mute_keeps_it_locked() {
    let mut r = setup();
    snapshot(&mut r, "ready");
    assert!(r.hit("timing-start").unwrap().bottom() < 606.);
    assert!(r.hit("record-confirm").is_err());
    assert!(!r.app.recording());
    r.app.prepare_test_return(960, Some(13500)).unwrap();
    r.press("timing-start").unwrap();
    assert!(!r.app.active());
    r.press("timing-agree").unwrap();
    assert!(!r.app.active());
    r.app.listen.settings.muted = true;
    r.frame(vec![]);
    r.press("timing-start").unwrap();
    assert!(!r.app.active() && !r.app.session.dirty());
    r.app.listen.settings.muted = false;
    r.frame(vec![]);
    r.press("timing-start").unwrap();
    assert!(!r.app.active());
    r.press("timing-back").unwrap();
    assert!(!r.app.active() && r.hit("record-confirm").is_ok());
}

#[test]
fn escape_space_close_timeout_and_stop_discard_a_temporary_return_entirely() {
    for stop in 0..5 {
        let mut r = setup();
        r.app.view.cursor = BAR;
        let id = r.app.session.p.id;
        feed(&mut r, 1200, Some(90000));
        assert!(r.app.recording() && r.app.transport == Transport::Timing);
        assert!(r.hit("simulated-input").is_ok() && r.hit("timing-live").is_ok());
        assert!(r.hit("discard-take").is_err());
        assert!(!r.app.device.as_ref().unwrap().microphone_open());
        if stop == 0 {
            snapshot(&mut r, "live");
        }
        match stop {
            0 => key(&mut r, Key::Escape),
            1 => key(&mut r, Key::Space),
            2 => r.app.request(Intent::Close),
            3 => {
                r.app.started -= Duration::from_secs(20);
                r.frame(vec![]);
            }
            _ => {
                r.press("transport-play").unwrap();
            }
        }
        assert!(!r.app.active() && !r.app.working() && !r.app.session.can_undo());
        assert!(
            r.app.session.p.blocks.is_empty()
                && r.app.session.p.media.is_empty()
                && r.app.session.p.tracks.is_empty()
        );
        assert_eq!(r.app.session.p.id, id);
        assert_eq!(r.app.view.cursor, BAR);
        assert!(r.app.timing.series.summary().is_none() && r.app.held_take.is_none());
    }
}

#[test]
fn the_selected_value_needs_two_explicit_clicks_and_leaves_the_dry_take_whole() {
    let mut r = setup();
    r.app.view.cursor = BAR;
    for n in [1450, 1440, 1438] {
        run(&mut r, n);
    }
    snapshot(&mut r, "result");
    let value = r.app.timing.series.summary().unwrap();
    assert_eq!((value.count, value.median), (3, 1440));
    assert!(!r.app.session.dirty() && r.app.session.p.media.is_empty());
    assert_eq!(r.app.view.cursor, BAR);
    r.press("timing-back").unwrap();
    r.app.simulate_checked_take(&[0.12; 88200]).unwrap();
    r.frame(vec![]);
    r.press("transport-play").unwrap();
    let id = r.app.focus();
    let source = r.app.session.p.blocks[&id].source().unwrap().to_owned();
    assert_eq!(r.app.take_cues[&id].delay, 0);
    assert_eq!(r.app.session.p.media[&source].frames, 44100);
    r.press("timing-use").unwrap();
    assert!(r.app.session.p.tracks.is_empty());
    assert_eq!(r.app.take_cues[&id].delay, 1440);
    snapshot(&mut r, "apply");
    r.press("place-recorded").unwrap();
    let clip = r.app.selected()[0];
    assert_eq!(
        r.app.session.p.start(r.app.session.p.clip(clip).unwrap()),
        118560
    );
    assert!(r.app.session.undo() && r.app.session.p.tracks.is_empty());
    assert!(r.app.session.redo());
    let folder = crate::scratch::dir("measured-placement");
    let path = folder.join("New vocal.nest");
    storage::save(&r.app.session.p, &path).unwrap();
    let q = storage::open(&path).unwrap();
    assert_eq!(q.start(q.clip(clip).unwrap()), 118560);
    assert_eq!(q.media[&source].hash().unwrap(), source);
    assert_eq!(q.media.len(), 1);
}

#[test]
fn an_early_shift_never_implicitly_trims_the_start_or_transfers_across_routes() {
    let mut r = setup();
    run(&mut r, 1200);
    r.press("timing-back").unwrap();
    r.app.simulate_checked_take(&[0.12; 88200]).unwrap();
    r.frame(vec![]);
    r.press("transport-play").unwrap();
    r.press("timing-use").unwrap();
    r.press("place-recorded").unwrap();
    assert!(r.app.session.p.tracks.is_empty());
    r.press("accept-trim").unwrap();
    r.press("place-recorded").unwrap();
    let c = r.app.session.p.clip(r.app.selected()[0]).unwrap();
    assert_eq!(c.offset, 1200);
    assert_eq!(r.app.session.p.media.values().next().unwrap().frames, 44100);
    let mut r = setup();
    run(&mut r, 1200);
    r.press("timing-back").unwrap();
    r.press("input-stereo").unwrap();
    assert_eq!(r.app.input_route, InputRoute::Stereo(0, 1));
    assert!(r.app.timing.series.summary().is_none());
    r.app.simulate_checked_take(&[0.12; 88200]).unwrap();
    r.frame(vec![]);
    r.press("transport-play").unwrap();
    assert!(r.hit("timing-use").is_err());
}

#[test]
fn timing_instructions_and_progress_dont_conflict_with_takes_or_the_output_queue() {
    let mut r = setup();
    assert!(
        !r.app.notice().contains("until Start recording"),
        "{}",
        r.app.notice()
    );
    feed(&mut r, 960, Some(88_200));
    let frame = r.frame(vec![]);
    let tags: Vec<_> = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        !tags.iter().any(|s| s.contains("TEST   00:06.000")),
        "{tags:?}"
    );
    assert!(tags.iter().any(|s| s.contains("00:02.000")), "{tags:?}");
    r.press("monitor").unwrap();
    for _ in 0..6 {
        r.frame(vec![]);
    }
    r.press("monitor-mute").unwrap();
    assert!(r.app.listen.settings.muted && !r.app.active());
    assert!(r.app.timing.series.summary().is_none() && !r.app.session.dirty());
}
#[test]
fn route_disagreement_clears_the_offer_and_a_failed_retest_never_falls_back_silently() {
    let mut r = setup();
    run(&mut r, 1200);
    run(&mut r, 1560);
    assert!(r.app.measured_delay().is_none());
    assert!(!r.app.timing.series.summary().unwrap().stable);
    r.press("timing-clear").unwrap();
    assert!(r.app.timing.series.summary().is_none());
    run(&mut r, 960);
    assert_eq!(r.app.measured_delay(), Some(960));
    run(&mut r, 25000);
    assert!(r.app.measured_delay().is_none());
    assert!(!r.app.session.dirty());
}
#[test]
fn preview_can_be_removed_without_overwriting_the_original_cue_or_placing_any_audio() {
    let mut r = setup();
    run(&mut r, 960);
    r.press("timing-back").unwrap();
    r.app.simulate_checked_take(&[0.12; 88200]).unwrap();
    r.press("transport-play").unwrap();
    let id = r.app.focus();
    let before = serde_json::to_vec(&r.app.session.p).unwrap();
    r.press("timing-use").unwrap();
    r.press("accept-trim").unwrap();
    r.press("timing-reset").unwrap();
    let cue = &r.app.take_cues[&id];
    assert_eq!((cue.delay, cue.accepted), (0, None));
    assert!(r.hit("accept-trim").is_err() && r.hit("timing-use").is_ok());
    assert_eq!(before, serde_json::to_vec(&r.app.session.p).unwrap());
}
