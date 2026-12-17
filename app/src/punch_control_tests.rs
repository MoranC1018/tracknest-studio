use super::*;
use crate::{check::Rig, punch::Lead};
use egui::{Event, Key, Modifiers};

fn rig(n: u64) -> Rig {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("blank-record").unwrap();
    r.app.checked_ports(Endpoints {
        input: "Two channel interface".into(),
        output: "Headphones".into(),
        input_rate: 44100,
        output_rate: 48000,
        input_channels: 2,
        output_channels: 2,
        binding: None,
    });
    r.app.bars = n;
    r.frame(vec![]);
    r.frame(vec![]);
    r
}
fn key(r: &mut Rig, key: Key) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
    }
    r.frame(vec![]);
}
fn image(r: &mut Rig, title: &str) {
    if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(path).join(format!("{title}.png")))
            .unwrap();
    }
}
fn stacked() -> Rig {
    let mut r = rig(1);
    r.press("punch-mode").unwrap();
    r.press("punch-more").unwrap();
    r.press("input-stereo").unwrap();
    r
}

#[test]
fn recording_preparation_and_rehearsal_never_start_input_in_the_silent_runner() {
    let mut r = rig(1);
    assert!(r.app.punch.is_none());
    r.press("punch-mode").unwrap();
    let draft = r.app.punch.unwrap();
    assert_eq!(
        (draft.range.from, draft.range.to, draft.range.passes),
        (0, 120000, 2)
    );
    assert!(!r.app.active());
    assert!(r.hit("punch-ruler").unwrap().right() < 979.);
    assert!(r.hit("input-stereo").unwrap().bottom() < 610.);
    r.press("punch-preview").unwrap();
    assert!(!r.app.active());
    r.press("record-confirm").unwrap();
    assert!(!r.app.active());
    r.press("punch-close").unwrap();
    assert!(r.app.punch.is_none());
    r.app.simulate_checked_take(&[0.25; 12000]).unwrap();
    r.frame(vec![]);
    r.press("transport-play").unwrap();
    assert_eq!(
        (r.app.session.p.blocks.len(), r.app.session.p.tracks.len()),
        (1, 0)
    );
}

#[test]
fn full_auto_stop_switches_to_selected_passes_and_one_undo_keeps_the_project_empty() {
    let mut r = stacked();
    assert_eq!(r.app.punch.unwrap().range.passes, 3);
    let samples = [0.125, -0.25].repeat(3 * 110250);
    r.app.simulate_checked_take(&samples).unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(!r.app.active());
    assert!(r.app.punch.is_none());
    let ids = r.app.selected().to_vec();
    assert_eq!(ids.len(), 3);
    assert_eq!(r.app.page, Page::Arrange);
    assert!(r.hit("comp-open").is_ok());
    r.press("comp-open").unwrap();
    assert!(r.app.comp.is_some());
    key(&mut r, Key::Escape);
    assert!(r.app.comp.is_none());
    r.app.history(false);
    assert!(r.app.session.p.blocks.is_empty() && r.app.session.p.tracks.is_empty());
    r.app.history(true);
    assert!(ids.iter().all(|id| r.app.session.p.clip(*id).is_some()));
}

#[test]
fn stop_on_the_third_pass_keeps_audio_so_far_and_timeout_covers_the_full_run() {
    let mut r = stacked();
    image(&mut r, "Loop setup");
    r.app
        .simulate_checked_take(&[0.24, -0.54].repeat(2 * 110250 + 16713))
        .unwrap();
    r.app.started = Instant::now() - Duration::from_secs(12);
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(r.app.recording());
    assert!(r.hit("simulated-input").is_ok());
    assert!(r.hit("punch-progress-3").is_ok());
    image(&mut r, "Loop input");
    key(&mut r, Key::Space);
    assert_eq!(r.app.selected().len(), 3);
    let last = r.app.session.p.tracks.last().unwrap();
    let c = &last.clips[0];
    let b = &r.app.session.p.blocks[&c.block];
    assert_eq!(r.app.session.p.media[b.source().unwrap()].frames, 16713);
    assert!(c.mute);
    assert!(r.app.notice().contains("partial"));
    image(&mut r, "Loop result");
}

#[test]
fn discard_requires_confirmation_and_insertion_failure_keeps_the_whole_stereo_recording() {
    let mut r = stacked();
    let samples = [0.24, -0.54].repeat(110250 + 700);
    r.app.simulate_checked_take(&samples).unwrap();
    r.frame(vec![]);
    r.press("discard-take").unwrap();
    assert!(r.app.recording());
    r.press("confirm-discard").unwrap();
    assert!(!r.app.active() && !r.app.session.dirty());
    r.app.simulate_checked_take(&samples).unwrap();
    r.app.session.rev += 1;
    r.app.stop(true);
    let held = r.app.held_take.as_ref().unwrap();
    assert_eq!((held.audio.channels, held.audio.frames), (2, 110950));
    assert_eq!(
        held.audio.reader().unwrap().get(110949).unwrap(),
        [0.24, -0.54]
    );
    assert!(r.app.session.p.media.is_empty());
}

#[test]
fn punch_from_inspector_uses_audio_locks_and_a_reverse_drag_then_rejects_a_stale_song() {
    let mut r = rig(1);
    let block = r
        .app
        .session
        .transaction(|p| p.add_audio("Lead", Asset::mono(vec![0.25; 96000], RATE)?))
        .unwrap();
    let clip = r
        .app
        .session
        .apply(Command::PlaceAudio {
            block,
            frame: 96137,
            trim: 0,
        })
        .unwrap();
    r.app.page = Page::Arrange;
    r.app.select_clip(clip, false);
    for _ in 0..5 {
        r.frame(vec![]);
    }
    image(&mut r, "Punch inspector");
    assert!(r.hit("punch-open").unwrap().bottom() < 610.);
    r.press("punch-open").unwrap();
    assert_eq!(r.app.punch.unwrap().range.main, Some(clip));
    let field = r.hit("punch-ruler").unwrap();
    let pt = |f: f32| egui::pos2(field.left() + field.width() * f, field.center().y);
    r.drag(pt(0.75), pt(0.25));
    let span = r.app.punch.unwrap().range;
    assert!(
        span.from.abs_diff(120137) <= 2 && span.to.abs_diff(168137) <= 2,
        "{span:?}"
    );
    r.press("punch-backing").unwrap();
    assert_eq!(r.app.punch.unwrap().range.lead, Lead::Backing);
    r.press("punch-more").unwrap();
    image(&mut r, "Punch compact");
    r.app
        .session
        .apply(Command::AudioStart { clip, frame: 96130 })
        .unwrap();
    r.frame(vec![]);
    assert!(r.hit("record-confirm").is_err());
    assert!(r.app.simulate_checked_take(&[0.25; 1024]).is_err());
    assert!(!r.app.active());
    r.press("punch-reset").unwrap();
    assert_eq!(r.app.punch.unwrap().range.from, 96130);
    r.press("punch-frames").unwrap();
    assert!(r.app.punch.unwrap().frames);
}

#[test]
fn count_in_and_dry_capture_can_be_cancelled_without_leaving_mutations() {
    let mut r = stacked();
    r.app
        .simulate_checked_take(&[0.3, -0.2].repeat(180000))
        .unwrap();
    let revision = r.app.session.rev;
    assert!(r
        .app
        .apply(Command::Master {
            db: -8.,
            return_db: -6.
        })
        .is_none());
    assert_eq!(r.app.session.rev, revision);
    r.app.started = Instant::now() - Duration::from_secs(18);
    r.frame(vec![]);
    assert!(!r.app.recording());
    assert_eq!(r.app.selected().len(), 2);
    assert!(r.app.notice().contains("timed out"));
}

fn enter_value(r: &mut Rig, field: &str, value: &str) {
    r.press(field).unwrap();
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
    }
    r.frame(vec![Event::Text(value.to_owned())]);
    key(r, Key::Enter);
}

#[test]
fn frame_entry_and_keyboard_pass_count_are_available_without_dragging() {
    let mut r = rig(2);
    r.press("punch-mode").unwrap();
    enter_value(&mut r, "punch-bars", "1");
    assert_eq!(r.app.punch.unwrap().range.to, 120000);
    r.press("punch-frames").unwrap();
    enter_value(&mut r, "punch-in", "39001");
    enter_value(&mut r, "punch-out", "92007");
    let req = r.app.punch.unwrap().range;
    assert_eq!((req.from, req.to), (39001, 92007));
    for _ in 0..48 {
        if r.hit("punch-more-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab);
    }
    r.hit("punch-more-focus").unwrap();
    key(&mut r, Key::Enter);
    assert_eq!(r.app.punch.unwrap().range.passes, 3);
    assert!(!r.app.active());
    enter_value(&mut r, "punch-out", "39000");
    assert!(r.hit("record-confirm").is_err());
    assert!(r.app.simulate_checked_take(&[0.25; 1400]).is_err());
}

#[test]
fn compact_setup_reveals_the_audible_take_and_keeps_every_choice_ready_for_comping() {
    let mut r = stacked();
    r.app
        .simulate_checked_take(&[0.24, -0.54].repeat(220500 + 200))
        .unwrap();
    r.frame(vec![]);
    r.press("transport-play").unwrap();
    r.frame(vec![]);
    let ids = r.app.selected();
    assert_eq!(ids.len(), 3);
    r.hit(&format!("clip-{}", ids[0])).unwrap();
    assert_eq!(r.app.focus(), r.app.session.p.clip(ids[0]).unwrap().block);
    assert!(r.hit("comp-open").is_ok());
}

#[test]
fn snap_tracks_the_tempo_step_and_position_reset_cannot_go_past_the_song() {
    let mut r = rig(2);
    r.app
        .session
        .apply(Command::Tempo {
            at: BAR,
            bpm: 120_000,
        })
        .unwrap();
    r.press("punch-mode").unwrap();
    r.press("punch-snap").unwrap();
    let rect = r.hit("punch-ruler").unwrap();
    let pt = |f: f32| egui::pos2(rect.left() + rect.width() * f, rect.center().y);
    r.drag(pt(0.265), pt(0.773));
    let req = r.app.punch.unwrap().range;
    assert_eq!((req.from, req.to), (60000, 168000));
    r.app.view.cursor = END;
    r.press("punch-reset").unwrap();
    assert!(r.hit("record-confirm").is_err());
    assert!(r.app.simulate_checked_take(&[0.5; 100]).is_err());
}
