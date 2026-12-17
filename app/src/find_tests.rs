//! Exercise the visible search controls with the same events as the editor.
use super::*;
use crate::check::Rig;
use egui::{Event, Key, Modifiers};

fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
}
fn control() -> Modifiers {
    Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    }
}
fn find(r: &mut Rig, words: &str) {
    r.frame(vec![]);
    key(r, Key::K, control());
    assert!(
        r.hit("find-input").is_ok(),
        "Ctrl+K opens Find from {:?}",
        r.app.page
    );
    r.frame(vec![Event::Text(words.into())]);
    r.frame(vec![]);
}
fn run(r: &mut Rig, words: &str) {
    find(r, words);
    key(r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
    assert!(r.hit("find-input").is_err(), "Still in Find after {words}");
    assert!(!r.app.active() && r.app.silent_preview.is_none());
}

#[test]
fn from_blank_search_can_prepare_a_vocal_and_draw_without_arming_a_device() {
    for (w, h) in [(980., 640.), (1440., 850.)] {
        let mut r = Rig::new(w, h);
        r.frame(vec![]);
        let spot = r.hit("find-open").unwrap();
        let title = r.hit("session-title").unwrap();
        assert!(spot.right() < title.left() && title.width() >= 100.);
        let clean = r.app.session.rev;
        r.press("find-open").unwrap();
        r.frame(vec![]);
        assert!(r.hit("find-focused").is_ok());
        r.frame(vec![Event::Text("record a vocal".into())]);
        key(&mut r, Key::Enter, Modifiers::NONE);
        assert_eq!(r.app.page, Page::Create);
        assert!(r.hit("record-confirm").is_ok());
        assert!(!r.app.active() && !r.app.session.dirty() && r.app.session.rev == clean);
        run(&mut r, "repeat recording");
        assert!(r.app.punch.is_some());
        assert!(!r.app.active() && !r.app.session.dirty());
        run(&mut r, "Piano Roll");
        assert_eq!(r.app.page, Page::Create);
        assert_eq!(r.app.session.p.blocks.len(), 1);
        assert!(r.app.session.p.tracks.is_empty());
        assert!(r.app.session.can_undo());
        key(&mut r, Key::Z, control());
        assert!(r.app.session.p.blocks.is_empty());
    }
}
#[test]
fn a_missing_or_disabled_command_and_escape_never_edit_the_timeline() {
    let mut r = Rig::new(980., 640.);
    let revision = r.app.session.rev;
    find(&mut r, "swap left and right");
    assert!(r.hit("find-blocked-mix").is_ok());
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert!(r.hit("find-input").is_ok());
    r.frame(vec![Event::Text(" xzz231".into())]);
    assert!(r.hit("find-empty").is_ok());
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert!(r.hit("find-input").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    assert!(r.hit("find-input").is_err());
    assert_eq!(r.app.page, Page::Arrange);
    assert_eq!(r.app.session.rev, revision);
    assert!(!r.app.active() && !r.app.session.can_undo());
}
#[test]
fn keyboard_cycle_and_mouse_activate_one_result_inside_the_window() {
    let mut r = Rig::new(980., 640.);
    find(&mut r, "copy");
    let chosen = |r: &Rig| {
        r.app
            .hits
            .keys()
            .find(|s| s.starts_with("find-highlight-"))
            .cloned()
            .unwrap()
    };
    let first = chosen(&r);
    key(&mut r, Key::ArrowDown, Modifiers::NONE);
    let second = chosen(&r);
    assert_ne!(first, second);
    key(&mut r, Key::Tab, Modifiers::SHIFT);
    assert_eq!(first, chosen(&r));
    key(&mut r, Key::Tab, Modifiers::NONE);
    assert_eq!(second, chosen(&r));
    key(&mut r, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(first, chosen(&r));
    key(&mut r, Key::Escape, Modifiers::NONE);
    find(&mut r, "routing");
    let row = r.hit("find-route").unwrap();
    assert!(row.min.x >= 0. && row.max.x <= 980. && row.max.y <= 640.);
    r.press("find-route").unwrap();
    r.frame(vec![]);
    assert_eq!(r.app.page, Page::Mixer);
    assert!(r.app.routing.open && !r.app.session.can_undo());
}

fn capture(r: &mut Rig, name: &str) {
    if let Some(root) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        for _ in 0..12 {
            r.frame(vec![]);
        }
        r.screenshot(&PathBuf::from(root).join(format!("{name}.png")))
            .unwrap();
    }
}

fn arranged(w: f32, h: f32) -> (Rig, Id, Id) {
    let mut r = Rig::new(w, h);
    let mut p = Project::new();
    let a = Asset::pcm(
        (0..48000)
            .map(|n| {
                let x = n as f32;
                [
                    (0.029 * x).sin() * (0.18 + 0.09 * (0.0007 * x).sin()),
                    (0.017 * x).cos() * 0.1,
                ]
            })
            .collect(),
        RATE,
        2,
    )
    .unwrap();
    let block = p.add_audio("Night guide", a).unwrap();
    let track = p.add_track(0, "Voice").unwrap();
    let at = p.place(track, block, 0).unwrap();
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    r.app.select_clip(at, false);
    r.frame(vec![]);
    r.frame(vec![]);
    (r, at, block)
}
#[test]
fn aliases_open_the_requested_stereo_tool_and_do_not_change_samples_or_history() {
    let (mut r, original, block) = arranged(980., 640.);
    let before = r.app.session.p.blocks[&block].clone();
    let rev = r.app.session.rev;
    find(&mut r, "noise");
    capture(&mut r, "Noise results");
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert_eq!(r.app.page, Page::Create);
    assert_eq!(r.app.focus(), block);
    assert!(
        r.hit("noise-sample").is_ok(),
        "noise sampling should be available"
    );
    run(&mut r, "SWAP right LEFT");
    assert!(r.hit("channel-split").is_ok());
    capture(&mut r, "Stereo destination");
    run(&mut r, "fix clicks");
    assert!(r.hit("repair-normalize").is_ok());
    run(&mut r, "time stretch");
    run(&mut r, "gain envelope");
    run(&mut r, "edit range");
    run(&mut r, "show timeline");
    assert_eq!(r.app.selected(), &[original]);
    assert!(!r.app.session.can_undo() && r.app.session.rev == rev);
    assert_eq!(r.app.session.p.blocks[&block], before);
}

#[test]
fn file_menu_focus_and_escape_preserve_text_edits_and_modal_ownership() {
    let (mut r, original, _) = arranged(980., 640.);
    r.press("block-search").unwrap();
    r.frame(vec![Event::Text("Night".into())]);
    key(&mut r, Key::K, control());
    assert!(
        r.hit("find-input").is_err(),
        "Do not take a shortcut from a text field."
    );
    assert_eq!(r.app.search, "Night");
    r.press("file-menu").unwrap();
    r.frame(vec![]);
    r.press("file-find").unwrap();
    r.frame(vec![]);
    assert!(r.hit("find-focused").is_ok());
    r.frame(vec![Event::Text("group".into())]);
    key(&mut r, Key::D, control());
    key(&mut r, Key::Z, control());
    key(&mut r, Key::Delete, Modifiers::NONE);
    key(&mut r, Key::Space, Modifiers::NONE);
    assert_eq!(r.app.selected(), &[original]);
    assert!(r.hit("find-input").is_ok());
    assert!(!r.app.session.can_undo() && !r.app.active());
    key(&mut r, Key::Escape, Modifiers::NONE);
    assert!(r.hit("find-input").is_err());
    assert_eq!(r.app.search, "Night");
    assert_eq!(r.app.selected(), &[original]);

    r.app.session.apply(Command::Name("Edited".into())).unwrap();
    r.app.request(Intent::Close);
    key(&mut r, Key::K, control());
    assert!(r.hit("find-input").is_err() && r.hit("save-first").is_ok());
    assert!(r.app.session.dirty() && !r.app.closing);
    key(&mut r, Key::Escape, Modifiers::NONE);
    assert!(r.app.intent.is_none());
    find(&mut r, "");
    r.app.request(Intent::Close);
    r.frame(vec![]);
    assert!(r.hit("find-input").is_err() && r.hit("save-first").is_ok());
    assert!(r.app.session.dirty());
}

#[test]
fn a_recording_and_an_unsaved_held_take_both_take_precedence_over_find() {
    let mut r = Rig::new(980., 640.);
    r.app.page = Page::Create;
    r.app.device = Some(Device::synthetic_recording());
    r.app.transport = Transport::Recording;
    key(&mut r, Key::K, control());
    assert!(r.app.recording() && r.app.finder.is_none());
    r.app.session.p.next = u64::MAX / 2;
    key(&mut r, Key::Space, Modifiers::NONE);
    assert!(!r.app.active() && r.app.held_take.is_some());
    key(&mut r, Key::K, control());
    assert!(r.app.finder.is_none() && r.app.held_take.is_some());
    assert_eq!(r.app.held_take.as_ref().unwrap().audio.frames, 4800);
}

#[test]
fn linked_and_deep_group_actions_follow_the_same_transactions_as_the_timeline() {
    let (mut r, _, block) = arranged(1360., 760.);
    run(&mut r, "Group placements");
    let first = r.app.selected()[0];
    let shared = r.app.focus();
    run(&mut r, "Ctrl+D");
    let second = r.app.selected()[0];
    assert_ne!(first, second);
    assert_eq!(r.app.focus(), shared);
    find(&mut r, "copy");
    capture(&mut r, "Copy choices");
    assert!(r.hit("find-linked").is_ok() && r.hit("find-deep").is_ok());
    assert!(r.hit("find-replace").is_err(), "Show only two copy modes");
    key(&mut r, Key::Escape, Modifiers::NONE);
    find(&mut r, "make unique");
    assert!(r.hit("find-highlight-deep").is_ok());
    key(&mut r, Key::Enter, Modifiers::SHIFT);
    let unique = r.app.focus();
    assert_ne!(unique, shared);
    assert!(r.app.session.p.clip(second).is_none());
    let child = r.app.session.p.tracks_in(unique).unwrap()[0].clips[0].block;
    assert_ne!(child, block);
    assert_eq!(
        r.app.session.p.blocks[&child].source(),
        r.app.session.p.blocks[&block].source()
    );
    run(&mut r, "Undo");
    assert!(r.app.session.p.clip(second).is_some());
    run(&mut r, "Redo");
    assert!(r.app.session.p.clip(second).is_none());
    r.app.select_clip(first, false);
    run(&mut r, "open group");
    assert_eq!(r.app.scope(), shared);
    find(&mut r, "bus");
    assert!(r.hit("find-blocked-route").is_ok() && r.hit("find-blocked-add-bus").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    run(&mut r, "back to parent");
    assert_eq!(r.app.scope(), 0);
    r.app.select_clip(first, false);
    run(&mut r, "deep copy");
    assert_ne!(r.app.focus(), shared);
    assert!(r.app.session.p.clip(first).is_some());
}

#[test]
fn deep_copy_uses_shift_at_enter_press_even_when_released_in_the_same_frame() {
    for group in [false, true] {
        for replace in [true, false] {
            let (mut r, _, _) = arranged(980., 640.);
            if group {
                run(&mut r, "Group placements");
            }
            let original = r.app.selected()[0];
            let shared = r.app.focus();
            run(&mut r, "Linked Copy");
            let second = r.app.selected()[0];
            let start = r.app.session.p.clip(second).unwrap().at;
            find(&mut r, "make unique");
            // A fast key chord can change the modifier state before the next paint.
            let enter = |pressed| Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed,
                repeat: false,
                modifiers: Modifiers {
                    shift: pressed == replace,
                    ..Modifiers::NONE
                },
            };
            r.frame(vec![enter(true), enter(false)]);
            r.frame(vec![]);
            let copy = r.app.selected()[0];
            assert_ne!(copy, second);
            assert_ne!(r.app.focus(), shared);
            assert_eq!(r.app.session.p.clip(original).unwrap().block, shared);
            assert_eq!(r.app.session.p.clip(copy).unwrap().at, start);
            assert_eq!(r.app.session.p.clip(second).is_none(), replace);
            run(&mut r, "Undo");
            assert!(r.app.session.p.clip(copy).is_none());
            assert_eq!(r.app.session.p.clip(second).unwrap().block, shared);
            run(&mut r, "Redo");
            assert!(r.app.session.p.clip(copy).is_some());
            assert_eq!(r.app.session.p.clip(second).is_none(), replace);
        }
    }
}

// Windows can deliver both transitions before one egui frame. The control
// key can already be up when Tracknest receives the letter's key-up event.
fn quick_command(r: &mut Rig, key: Key, shift: bool) {
    let press = Modifiers { shift, ..control() };
    let event = |pressed| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: if pressed { press } else { Modifiers::NONE },
    };
    r.frame(vec![event(true), event(false)]);
}

#[test]
fn quick_save_writes_the_known_path_and_marks_only_the_saved_edit_clean() {
    let (mut r, _, _) = arranged(980., 640.);
    let dir = crate::scratch::dir("quick-save");
    let path = dir.join("Phrase.nest");
    r.app.path = Some(path.clone());
    r.app.session.apply(Command::Name("Phrase".into())).unwrap();
    // Only the known local path is enabled for this frame. No device action.
    r.app.silent = false;
    quick_command(&mut r, Key::S, false);
    r.app.silent = true;
    r.await_job().unwrap();
    assert!(path.is_file(), "Quick Ctrl+S did not start a save");
    assert_eq!(crate::storage::open(&path).unwrap().name, "Phrase");
    assert!(!r.app.session.dirty());
    quick_command(&mut r, Key::Z, false);
    assert!(r.app.session.dirty());
    quick_command(&mut r, Key::Y, false);
    assert!(!r.app.session.dirty());
}

#[test]
fn quick_undo_and_redo_preserve_linked_and_independent_copy_choices() {
    let (mut r, first, block) = arranged(980., 640.);
    run(&mut r, "Linked Copy");
    let second = r.app.selected()[0];
    quick_command(&mut r, Key::Z, false);
    assert!(r.app.session.p.clip(second).is_none());
    quick_command(&mut r, Key::Z, true);
    assert_eq!(r.app.session.p.clip(second).unwrap().block, block);
    r.app.select_clip(first, false);
    quick_command(&mut r, Key::D, true);
    let independent = r.app.selected()[0];
    assert_ne!(r.app.focus(), block);
    r.press("block-search").unwrap();
    r.frame(vec![Event::Text("Night".into())]);
    quick_command(&mut r, Key::Z, false);
    assert!(r.app.session.p.clip(independent).is_some());
    assert_eq!(r.app.session.p.clip(first).unwrap().block, block);
}

#[test]
fn repeated_enter_never_passes_through_to_the_new_page() {
    let (mut r, clip, _) = arranged(980., 640.);
    find(&mut r, "linked copy");
    for (pressed, repeat) in [(true, false), (true, true), (true, true), (false, false)] {
        r.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        }]);
    }
    assert_eq!(
        r.app.page,
        Page::Arrange,
        "the key that selected Linked Copy also opened the editor"
    );
    assert_eq!(r.app.session.p.tracks[0].clips.len(), 2);
    assert_ne!(r.app.selected(), &[clip]);
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert_eq!(r.app.page, Page::Create);
}

#[test]
fn a_fresh_query_and_keyboard_scrolling_keep_the_highlight_visible() {
    let mut r = Rig::new(980., 640.);
    find(&mut r, "");
    capture(&mut r, "Blank commands");
    key(&mut r, Key::ArrowUp, Modifiers::NONE);
    for _ in 0..20 {
        r.frame(vec![]);
    }
    // Unavailable actions follow available ones. Redo is last on a blank session.
    assert!(
        r.hit("find-highlight-redo").is_ok(),
        "{:?}",
        r.app
            .hits
            .keys()
            .filter(|k| k.starts_with("find-"))
            .collect::<Vec<_>>()
    );
    key(&mut r, Key::ArrowDown, Modifiers::NONE);
    for _ in 0..20 {
        r.frame(vec![]);
    }
    assert!(r.hit("find-highlight-vocal").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    run(&mut r, "add a bus");
    assert_eq!(r.app.session.p.buses().len(), 1);
    assert!(r.app.routing.open && r.app.page == Page::Mixer);
    let rev = r.app.session.rev;
    find(&mut r, "export");
    capture(&mut r, "Export choices");
    assert!(
        r.hit("find-stems").is_ok(),
        "{:?}",
        r.app
            .hits
            .keys()
            .filter(|k| k.starts_with("find-"))
            .collect::<Vec<_>>()
    );
    r.press("find-stems").unwrap();
    r.frame(vec![]);
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::Stems));
    assert_eq!(r.app.page, Page::Export);
    assert_eq!(r.app.folder_name, "Stems");
    run(&mut r, "tracks before buses");
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::TrackFeeds));
    assert_eq!(r.app.folder_name, "Track feeds");
    run(&mut r, "export FLAC");
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::Flac));
    assert_eq!(r.app.session.rev, rev);
    assert!(!r.app.busy());
}

#[test]
fn searches_for_common_musical_jobs_give_the_expected_action_first() {
    let (mut r, _, _) = arranged(980., 640.);
    for (term, task) in [
        ("vocals", "vocal"),
        ("hum to notes", "extract"),
        ("sing", "vocal"),
        ("remove room noise", "noise"),
        ("fix clicks", "repair"),
        ("crossfeed", "mix"),
        ("reverse", "repair"),
        ("make louder", "range"),
        ("time stretch", "time"),
        ("piano roll", "pattern"),
        ("automation volume", "volume"),
        ("automate pan", "pan-lane"),
        ("delay send automation", "delay-lane"),
        ("bus", "route"),
        ("new bus", "add-bus"),
        ("tracks before buses", "feeds"),
        ("MIDI export", "midi-out"),
        ("save as", "save"),
        ("audio import", "audio"),
        ("deep copy", "deep"),
        ("open project", "open"),
        ("freeze", "bounce"),
        ("loop range", "loop-range"),
        ("loop selected clips", "loop-clips"),
    ] {
        find(&mut r, term);
        let available = r
            .app
            .hits
            .keys()
            .filter(|k| k.starts_with("find-highlight-"))
            .collect::<Vec<_>>();
        assert!(
            r.hit(&format!("find-highlight-{task}")).is_ok(),
            "{term}: expected {task}, saw {available:?}"
        );
        key(&mut r, Key::Escape, Modifiers::NONE);
    }
}

#[test]
fn a_click_on_the_hidden_timeline_dismisses_find_without_opening_a_device_or_editing() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    let record = r.hit("prepare").unwrap().center();
    find(&mut r, "record");
    let panel = r.hit("find-panel").unwrap();
    assert!(
        panel.contains(record),
        "The compact overlay covers this label"
    );
    r.click(record);
    assert!(r.hit("find-input").is_ok() && !r.app.active());
    let create = r.hit("page-Create").unwrap().center();
    assert!(!panel.contains(create));
    r.click(create);
    assert!(r.hit("find-input").is_err() && !r.app.active());
    assert_eq!(r.app.page, Page::Arrange);
    assert!(!r.app.session.dirty());
}

#[test]
fn find_tempo_edits_exactly_one_song_point_and_escape_is_a_real_cancel() {
    let (mut r, _, block) = arranged(980., 640.);
    let initial = r.app.session.p.tempos.clone();
    let original = r.app.session.p.blocks[&block].clone();
    let at = BAR + PPQ / 2;
    r.app.seek_to(at);
    run(&mut r, "change bpm");
    assert!(r.hit("tempo-focused").is_ok());
    key(&mut r, Key::A, control());
    for v in ["1", "2", "3", ".", "4", "5"] {
        r.frame(vec![Event::Text(v.into())]);
        assert_eq!(
            r.app.session.p.tempos, initial,
            "partial typing changed the map"
        );
    }
    key(&mut r, Key::Escape, Modifiers::NONE);
    assert!(r.app.session.p.tempos == initial && !r.app.session.can_undo());
    assert_eq!(
        r.app.selected().len(),
        1,
        "Escape in BPM also cleared the timeline"
    );
    run(&mut r, "set tempo");
    key(&mut r, Key::A, control());
    r.frame(vec![Event::Text("123.45".into())]);
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert_eq!(r.app.session.p.tempos.len(), 2);
    assert_eq!(r.app.session.p.tempos[1], Tempo { at, bpm: 123450 });
    assert_eq!(r.app.session.p.blocks[&block], original);
    key(&mut r, Key::Z, control());
    assert_eq!(r.app.session.p.tempos, initial);
    assert!(!r.app.session.can_undo());
    run(&mut r, "group placements");
    run(&mut r, "open group");
    find(&mut r, "bpm");
    assert!(r.hit("find-blocked-tempo").is_ok());
    key(&mut r, Key::Enter, Modifiers::NONE);
    assert!(r.hit("find-input").is_ok() && r.app.scope() != 0);
    assert_eq!(r.app.session.p.tempos, initial);
}

#[test]
fn keyboard_moves_stay_in_the_open_bus_or_nested_group_and_close_cleanly() {
    let (mut r, clip, _) = arranged(980., 640.);
    let channel = r.app.session.p.owner(clip).unwrap().id;
    let bus = r
        .app
        .session
        .apply(Command::Bus {
            name: "Vocal bus".into(),
            inputs: vec![channel],
        })
        .unwrap();
    r.press("page-Mixer").unwrap();
    r.press(&format!("mix-volume-{bus}")).unwrap();
    let rev = r.app.session.rev;
    run(&mut r, "pan automation");
    assert_eq!(r.app.session.rev, rev);
    assert_eq!(r.app.lane_id(), bus);
    key(&mut r, Key::Enter, Modifiers::NONE);
    key(&mut r, Key::ArrowLeft, Modifiers::NONE);
    key(&mut r, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(
        r.app.session.p.bus(bus).unwrap().motion.pan.points[0].gain,
        0.01
    );
    run(&mut r, "delay send automation");
    key(&mut r, Key::Insert, Modifiers::NONE);
    assert_eq!(
        r.app.session.p.bus(bus).unwrap().motion.delay.points.len(),
        1
    );
    key(&mut r, Key::Escape, Modifiers::NONE);
    assert_eq!(r.app.lane_id(), channel);
    assert!(r.app.session.p.track(channel).unwrap().motion.empty());
    assert!(r.app.selected().contains(&clip));
    run(&mut r, "group placements");
    let group = r.app.focus();
    run(&mut r, "open group");
    assert_eq!(r.app.scope(), group);
    let child = r.app.session.p.tracks_in(group).unwrap()[0].id;
    run(&mut r, "pan automation");
    assert_eq!(r.app.lane_id(), child);
    key(&mut r, Key::Enter, Modifiers::NONE);
    key(&mut r, Key::ArrowDown, Modifiers::NONE);
    let p = &r.app.session.p;
    assert_eq!(p.track(child).unwrap().motion.pan.points[0].gain, -0.01);
    assert!(p.track(channel).unwrap().motion.empty());
    assert_eq!(p.bus(bus).unwrap().motion.pan.points[0].gain, 0.01);
    run(&mut r, "back to parent");
    assert_eq!(r.app.scope(), 0);
    assert!(r.hit("volume-plot").is_err());
}

#[test]
fn find_all_four_clip_edges_with_a_real_playhead_and_no_source_edits() {
    let (mut r, id, block) = arranged(980., 640.);
    let source = r.app.session.p.blocks[&block].clone();
    find(&mut r, "trim start");
    assert!(r.hit("find-blocked-trim-start").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    for (query, tick) in [
        ("trim start", 240),
        ("trim end", 1200),
        ("fade in to playhead", 480),
        ("fade out from playhead", 960),
    ] {
        r.app.view.cursor = tick;
        let before = r.app.session.rev;
        run(&mut r, query);
        assert_eq!(r.app.session.rev, before + 1);
    }
    let c = r.app.session.p.clip(id).unwrap();
    assert_eq!(
        (c.offset, c.span, c.fade_in, c.fade_out),
        (7500, Some(30000), 7500, 7500)
    );
    assert_eq!(source, r.app.session.p.blocks[&block]);
    r.app.view.volume = true;
    find(&mut r, "trim end");
    assert!(r.hit("find-blocked-trim-end").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    r.app.view.volume = false;
    r.app.view.selected.clear();
    find(&mut r, "fade in to playhead");
    assert!(r.hit("find-blocked-fade-in").is_ok());
}

#[test]
fn finding_input_delay_is_setup_only_and_held_enter_cannot_enable_input() {
    for (w, h) in [(980., 640.), (1420., 850.)] {
        for words in ["latency", "input delay", "wired timing"] {
            let mut r = Rig::new(w, h);
            r.frame(vec![]);
            run(&mut r, words);
            assert_eq!(r.app.page, Page::Create);
            assert!(r.hit("timing-start").unwrap().bottom() < h - 31.);
            assert!(r.hit("check-devices").is_ok());
            assert!(r.hit("record-confirm").is_err());
            for _ in 0..3 {
                key(&mut r, Key::Enter, Modifiers::NONE);
            }
            assert!(!r.app.recording() && !r.app.session.dirty() && r.app.endpoint.is_none());
            assert!(r.hit("timing-start").is_ok());
            key(&mut r, Key::Escape, Modifiers::NONE);
            assert!(r.hit("timing-start").is_err() && r.hit("record-confirm").is_ok());
        }
    }
}
