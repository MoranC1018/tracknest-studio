use eframe::egui::*;
use tracknest::{check::*, commands::*, project::*, studio::*};
#[test]
fn blank_workflow_and_real_gestures() {
    let mut rig = Rig::new(1366., 808.);
    rig.verify_gestures().unwrap();
    assert!(!rig.app.active());
}
#[test]
fn native_panels_render_including_minimum_window() {
    for (w, h) in [(980., 640.), (1366., 768.), (1920., 1080.)] {
        let mut rig = Rig::new(w, h);
        rig.frame(vec![]);
        assert_eq!(rig.app.page, Page::Arrange);
        assert!(!rig.app.session.dirty());
        assert!(rig.app.session.p.tracks.is_empty());
        assert!(rig.app.session.p.blocks.is_empty());
        assert!(!rig.app.active());
        for page in [Page::Arrange, Page::Create, Page::Mixer, Page::Export] {
            rig.app.page = page;
            rig.frame(vec![]);
            let result = rig.frame(vec![]);
            assert!(result.shapes.len() > 50);
            assert!(!rig
                .ctx
                .tessellate(result.shapes, result.pixels_per_point)
                .is_empty());
            for (name, rect) in &rig.app.hits {
                if name.starts_with("page-") || name == "transport-play" {
                    assert!(
                        Rect::from_min_size(Pos2::ZERO, vec2(w, h)).contains(rect.center()),
                        "{name} offscreen at {w}"
                    );
                }
            }
        }
    }
}
#[test]
fn wheel_and_drag_are_reversible_and_do_not_edit_other_notes() {
    let mut rig = Rig::new(1280., 760.);
    let id = rig
        .app
        .session
        .apply(Command::Create(Block::notes(
            "Line",
            "soft-keys",
            BAR,
            vec![Note::new(64, 0, 240), Note::new(64, 960, 240)],
        )))
        .unwrap();
    rig.app.edit(id);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let pos = rig.hit("note-0").unwrap().center();
    rig.wheel(pos, 1.);
    let read = |r: &Rig| {
        r.app.session.p.blocks[&id]
            .notes_ref()
            .iter()
            .map(|n| n.len)
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&rig), [480, 240]);
    assert!(rig.app.session.undo());
    assert_eq!(read(&rig), [240, 240]);
    rig.frame(vec![]);
    let next = rig.hit("note-1").unwrap().center();
    rig.drag(next, next + vec2(55., 0.));
    assert!(rig.app.session.p.blocks[&id].notes_ref()[1].at > 960);
    assert!(rig.app.session.undo());
    assert_eq!(rig.app.session.p.blocks[&id].notes_ref()[1].at, 960);
}
#[test]
fn new_audio_and_pattern_can_be_dropped_without_a_default_track() {
    let mut rig = Rig::new(1200., 750.);
    let a = rig
        .app
        .session
        .transaction(|p| p.add_audio("Dry", Asset::mono(vec![0.2; 48000], 48000)?))
        .unwrap();
    rig.frame(vec![]);
    rig.frame(vec![]);
    let point = rig.hit(&format!("bin-{a}")).unwrap().center();
    let lane = rig.hit("drop-0").unwrap();
    rig.drag(point, lane.left_center() + vec2(5., 0.));
    assert_eq!(rig.app.session.p.tracks.len(), 1);
    let clip = &rig.app.session.p.tracks[0].clips[0];
    assert_eq!(clip.block, a);
    assert_eq!(clip.at, 0);
    assert!(!rig.app.active());
}

#[test]
fn rapid_clicks_on_different_placements_select_the_second_without_opening_it() {
    let mut r = Rig::new(1366., 808.);
    let a = r
        .app
        .session
        .apply(Command::Create(Block::notes(
            "A",
            "soft-keys",
            BAR,
            vec![Note::new(64, 0, 960)],
        )))
        .unwrap();
    let t = r
        .app
        .session
        .apply(Command::Track {
            scope: 0,
            name: "A".into(),
        })
        .unwrap();
    let c = r
        .app
        .session
        .apply(Command::Place {
            track: t,
            block: a,
            at: 0,
        })
        .unwrap();
    let d = r
        .app
        .session
        .apply(Command::Place {
            track: t,
            block: a,
            at: BAR,
        })
        .unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
    let p = r.hit(&format!("clip-{c}")).unwrap().center();
    let q = r.hit(&format!("clip-{d}")).unwrap().center();
    r.click(p);
    r.click(q);
    assert_eq!(r.app.page, Page::Arrange);
    assert_eq!(r.app.selected(), [d]);
    r.click(q);
    assert_eq!(r.app.page, Page::Create);
}

#[test]
fn mixer_controls_fit_on_vertical_channel_strips() {
    for (w, h) in [(980., 640.), (1470., 886.)] {
        let mut r = Rig::new(w, h);
        let mut tracks = vec![];
        for i in 0..4 {
            tracks.push(
                r.app
                    .session
                    .apply(Command::Track {
                        scope: 0,
                        name: format!("Channel {i}"),
                    })
                    .unwrap(),
            );
        }
        r.app.page = Page::Mixer;
        r.frame(vec![]);
        r.frame(vec![]);
        let mut last = 0.;
        for id in tracks {
            let mute = r.hit(&format!("mute-{id}")).unwrap();
            let fader = r.hit(&format!("level-{id}")).unwrap();
            assert!(
                fader.top() > mute.bottom() + 20.,
                "Fader overlaps controls in strip {id}. {fader:?} {mute:?}"
            );
            assert!(
                fader.center().x > last && fader.right() < w && fader.bottom() < h - 10.,
                "Fader is offscreen. {fader:?} in {w}x{h}"
            );
            last = fader.right();
        }
    }
}

#[test]
fn fader_drag_undo_is_one_edit() {
    let mut r = Rig::new(1320., 820.);
    let id = r
        .app
        .session
        .apply(Command::Track {
            scope: 0,
            name: "Bass".into(),
        })
        .unwrap();
    r.app.page = Page::Mixer;
    r.frame(vec![]);
    r.frame(vec![]);
    let bounds = r.hit(&format!("level-{id}")).unwrap();
    let point = bounds.left_top() + vec2(22., 55.);
    let end = bounds.left_bottom() + vec2(22., -65.);
    r.drag(point, end);
    let moved = r.app.session.p.track(id).unwrap().mix.db;
    assert!(moved < -10., "Drag did not reach fader");
    assert!(r.app.session.undo());
    assert_eq!(r.app.session.p.track(id).unwrap().mix.db, 0.0);
    assert!(r.app.session.redo());
    assert_eq!(r.app.session.p.track(id).unwrap().mix.db, moved);
}
#[test]
fn actual_desktop_open_argument_is_safe_for_files_with_spaces_and_other_apps() {
    let dir = std::env::temp_dir().join(format!("Tracknest-open-{}", Project::new().id));
    std::fs::create_dir_all(&dir).unwrap();
    let p = Project::new();
    let name = dir.join("Our first song.nest");
    tracknest::storage::save(&p, &name).unwrap();
    let mut rig = Rig::new(1050., 700.);
    rig.app.launch_file(name.clone());
    rig.await_job().unwrap();
    assert_eq!(rig.app.session.p.id, p.id);
    assert_eq!(rig.app.saved_path(), Some(name.as_path()));
    assert!(!rig.app.active());
    let alternate = dir.join("Older name.tracknest");
    std::fs::copy(&name, &alternate).unwrap();
    rig.app.launch_file(alternate);
    rig.await_job().unwrap();
    assert!(rig.app.saved_path().is_none());
    assert!(rig.app.session.dirty());
    let wrong = dir.join("Other.nest");
    std::fs::write(&wrong, "Another product").unwrap();
    rig.app.launch_file(wrong);
    rig.await_job().unwrap();
    assert!(rig.app.notice().contains("another application"));
    assert_eq!(rig.app.session.p.id, p.id);
    assert!(!rig.app.active());
}

#[test]
fn selecting_unsnapped_edges_preserves_the_performance() {
    let mut r = Rig::new(1200., 700.);
    let b = r
        .app
        .session
        .apply(Command::Create(Block::notes(
            "Sung",
            "soft-keys",
            BAR,
            vec![Note::new(64, 133, 724)],
        )))
        .unwrap();
    r.app.edit(b);
    r.frame(vec![]);
    r.frame(vec![]);
    let initial = r.app.session.p.blocks[&b].notes_ref().to_vec();
    for delta in [-1., 1.] {
        let n = r.hit("note-0").unwrap();

        let pos = n.center() + vec2(delta * (n.width() * 0.5 - 1.), 0.);
        r.click(pos);
        assert_eq!(r.app.session.p.blocks[&b].notes_ref(), initial);
    }
}
#[test]
fn popup_above_the_piano_never_paints_a_note() {
    let mut r = Rig::new(980., 640.);
    let id = r
        .app
        .session
        .apply(Command::Create(Block::notes(
            "Draft",
            "soft-keys",
            BAR,
            vec![],
        )))
        .unwrap();
    r.app.edit(id);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("instrument-picker").unwrap();
    r.frame(vec![]);
    let cell = r.hit("piano").unwrap();
    // egui lays out every row, including those beyond the scroll clip.
    // Only a visible menu item can exercise the overlay above the piano.
    let overlap = r.hit("instrument-list").unwrap().shrink(3.).intersect(cell);
    let (key, item) = r
        .app
        .hits
        .iter()
        .find(|(k, area)| {
            k.starts_with("sound-")
                && k.as_str() != "sound-soft-keys"
                && overlap.contains(area.center())
        })
        .map(|(k, r)| (k.clone(), r.center()))
        .expect("Need one popup item over the grid");
    r.click(item);
    assert!(
        r.app.session.p.blocks[&id].notes_ref().is_empty(),
        "Choosing an instrument inserted a hidden note"
    );
    r.press("apply-sound").unwrap();
    let block = &r.app.session.p.blocks[&id];
    assert!(matches!(&block.kind, Kind::Notes {preset, ..} if key == format!("sound-{preset}")));
    assert!(block.notes_ref().is_empty());
}

#[test]
fn last_visible_track_survives_the_first_half_of_a_double_click() {
    let mut r = Rig::new(980., 640.);
    let b = r
        .app
        .session
        .apply(Command::Create(Block::notes(
            "Line",
            "soft-keys",
            BAR,
            vec![Note::new(64, 0, 240)],
        )))
        .unwrap();
    let mut clips = vec![];
    for i in 0..6 {
        let t = r
            .app
            .session
            .apply(Command::Track {
                scope: 0,
                name: format!("Track {i}"),
            })
            .unwrap();
        clips.push(
            r.app
                .session
                .apply(Command::Place {
                    track: t,
                    block: b,
                    at: 0,
                })
                .unwrap(),
        );
    }
    r.frame(vec![]);
    r.frame(vec![]);
    let last = clips
        .iter()
        .rev()
        .find(|id| r.hit(&format!("clip-{id}")).is_ok())
        .unwrap();
    let key = format!("clip-{last}");
    let original = r.hit(&key).unwrap().center();
    r.click(original);
    assert!(
        r.hit(&key).is_ok_and(|rect| rect.contains(original)),
        "Selection moved or hid the clicked clip"
    );
    r.click(original);
    assert_eq!(r.app.page, Page::Create);
    assert_eq!(r.app.focus(), b);
}

fn key_tap(r: &mut Rig, key: Key) {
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
fn rendered_labels(output: &FullOutput) -> Vec<String> {
    fn walk(shape: &Shape, labels: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => labels.push(t.galley.text().to_owned()),
            Shape::Vec(v) => {
                for s in v {
                    walk(s, labels)
                }
            }
            _ => {}
        }
    }
    let mut labels = vec![];
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut labels)
    }
    labels
}
#[test]
fn blank_session_offers_real_actions_and_musical_lengths() {
    for (w, h) in [(980., 640.), (1366., 768.)] {
        let mut r = Rig::new(w, h);
        r.frame(vec![]);
        let labels = rendered_labels(&r.frame(vec![]));
        for name in [
            "Go to start",
            "Record a line",
            "Draw a pattern",
            "Import audio",
            "Untitled",
        ] {
            assert!(
                labels.iter().any(|x| x.contains(name)),
                "Missing {name} at {w}"
            );
        }
        for name in [
            "blank-record",
            "blank-pattern",
            "blank-import",
            "session-title",
        ] {
            let rect = r.hit(name).unwrap();
            assert!(rect.width() > 55. && rect.max.x <= w && rect.max.y <= h);
        }
        r.press("blank-record").unwrap();
        assert_eq!(r.app.page, Page::Create);
        assert!(r.hit("record-confirm").is_ok());
        assert!(!r.app.active());
        r.press("page-Arrange").unwrap();
        r.press("blank-pattern").unwrap();
        assert_eq!(r.app.page, Page::Create);
        assert!(!r.app.active() && r.app.session.dirty());
        let labels = rendered_labels(&r.frame(vec![]));
        assert!(
            labels.iter().any(|x| x.contains("1/16 note")),
            "Missing note duration"
        );
        assert!(!labels.iter().any(|x| x.contains("New 240 ticks")));
        assert!(
            labels
                .iter()
                .any(|x| x.contains("Untitled") && x.contains('*')),
            "The active session lost its dirty indicator"
        );
        assert!(r.hit("duration").is_ok());
    }
}

#[test]
fn tab_focus_and_enter_activate_creation_without_a_note_or_recording() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    for _ in 0..3 {
        key_tap(&mut r, Key::Tab);
        if r.hit("focus-blank-pattern").is_ok() {
            break;
        }
    }
    assert!(
        r.hit("focus-blank-pattern").is_ok(),
        "Draw a pattern must be reachable within the first three Tab presses"
    );
    key_tap(&mut r, Key::Enter);
    assert_eq!(r.app.page, Page::Create);
    assert_eq!(r.app.session.p.blocks.len(), 1);
    assert!(r.app.session.p.tracks.is_empty());
    assert!(r.app.session.p.blocks[&r.app.focus()]
        .notes_ref()
        .is_empty());
    assert!(!r.app.active());
}

#[test]
fn timeline_scroll_stays_below_canvas_with_real_empty_actions() {
    for (w, h) in [(980., 640.), (1366., 768.), (1920., 1080.)] {
        let mut r = Rig::new(w, h);
        r.frame(vec![]);
        r.frame(vec![]);
        let canvas = r.hit("arrange-canvas").unwrap();
        let scroll = r.hit("arrange-scroll").unwrap();
        assert!(
            scroll.top() >= canvas.bottom(),
            "{w} scroll covers timeline at {scroll:?}, canvas {canvas:?}"
        );
        assert!(scroll.bottom() < h - 30.);
        for name in ["blank-record", "blank-pattern", "blank-import"] {
            assert!(canvas.contains_rect(r.hit(name).unwrap()));
        }
    }
}

fn modified_tap(r: &mut Rig, key: Key) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        }]);
    }
    r.frame(vec![]);
}

#[test]
fn command_shortcuts_survive_button_focus_but_text_history_is_local() {
    let mut rig = Rig::new(980., 640.);
    rig.frame(vec![]);
    rig.frame(vec![]);
    rig.press("blank-pattern").unwrap();
    rig.press("page-Arrange").unwrap();
    assert_eq!(rig.app.session.p.blocks.len(), 1);
    key_tap(&mut rig, Key::Tab);
    assert!(rig.ctx.wants_keyboard_input(), "expected focus on a button");
    modified_tap(&mut rig, Key::Z);
    assert!(
        rig.app.session.p.blocks.is_empty(),
        "Ctrl+Z ignored while a button has keyboard focus"
    );
    modified_tap(&mut rig, Key::Y);
    assert_eq!(rig.app.session.p.blocks.len(), 1);
    rig.press("block-search").unwrap();
    rig.frame(vec![Event::Text("phrase with a space".into())]);
    modified_tap(&mut rig, Key::Z);
    assert_eq!(
        rig.app.session.p.blocks.len(),
        1,
        "typing should use text history"
    );
    assert!(!rig.app.active());
}

#[test]
fn group_transport_scope_and_loop_are_visible_from_the_compact_timeline() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("blank-pattern").unwrap();
    r.press("put").unwrap();
    r.press("group").unwrap();
    let g = r.app.selected()[0];
    r.double(&format!("clip-{g}")).unwrap();
    assert_ne!(r.app.scope(), 0);
    let labels = rendered_labels(&r.frame(vec![]));
    assert!(
        labels.iter().any(|s| s == "Play group"),
        "the scope of playback must be visible"
    );
    r.press("loop").unwrap();
    assert!(r.hit("loop-active").is_ok());
    r.press("back").unwrap();
    assert_eq!(r.app.scope(), 0);
    let labels = rendered_labels(&r.frame(vec![]));
    assert!(labels.iter().any(|s| s == "Play"));
    assert!(!r.app.active());
}
