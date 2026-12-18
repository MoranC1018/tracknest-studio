//! Drive the real timeline. These tests never start a device.
use super::*;
use crate::check::Rig;
use egui::{vec2, Event, Key, Modifiers, PointerButton};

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
fn button(r: &mut Rig, pos: Pos2, pressed: bool, modifiers: Modifiers) {
    r.frame(vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        },
    ]);
}
fn fixture(audio: bool, w: f32, h: f32) -> (Rig, Id) {
    let mut r = Rig::new(w, h);
    let p = &mut r.app.session.p;
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120000,
    });
    let block = if audio {
        p.add_audio("Guide", Asset::mono(vec![0.5; 216000], RATE).unwrap())
            .unwrap()
    } else {
        p.add(Block::notes(
            "Two bars",
            "soft-keys",
            BAR * 2,
            vec![Note::new(63, 0, PPQ), Note::new(66, BAR, PPQ)],
        ))
    };
    let track = p.add_track(0, "Lead").unwrap();
    let id = p.place(track, block, 0).unwrap();
    p.refresh_locks(&Project::new());
    r.app.zoom = if w < 1100. { 64. } else { 80. };
    r.app.snap = PPQ / 4;
    for _ in 0..4 {
        r.frame(vec![]);
    }
    r.press(&format!("clip-{id}")).unwrap();
    r.frame(vec![]);
    assert_eq!(r.app.selected(), &[id]);
    (r, id)
}
fn handle(r: &Rig, id: Id, name: &str) -> Pos2 {
    r.hit(&format!("{name}-{id}")).unwrap().center()
}
fn clip(r: &Rig, id: Id) -> Placement {
    r.app.session.p.clip(id).unwrap().clone()
}
fn drag(r: &mut Rig, id: Id, name: &str, pixels: f32) {
    let begin = handle(r, id, name);
    let rev = r.app.session.rev;
    r.drag(begin, begin + vec2(pixels, 0.));
    assert_eq!(r.app.session.rev, rev + 1, "one edit in {name}");
    assert_eq!(r.app.selected(), &[id]);
}

fn quick_drag(r: &mut Rig, from: Pos2, to: Pos2, deferred: bool, after: Option<Pos2>) {
    let event = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    let mut events = vec![Event::PointerMoved(from), event(from, true)];
    if deferred {
        r.frame(std::mem::take(&mut events));
    }
    events.extend([Event::PointerMoved(to), event(to, false)]);
    if let Some(p) = after {
        events.push(Event::PointerMoved(p));
    }
    r.frame(events);
    r.frame(vec![]);
}

fn library_drop(r: &mut Rig, id: Id, deferred: bool, after: Option<Pos2>) {
    let source = handle(r, clip(r, id).block, "bin");
    let drop = r.hit("drop-0").unwrap().left_center() + vec2(r.app.zoom, 0.);
    quick_drag(r, source, drop, deferred, after);
}

#[test]
fn library_drag_can_finish_in_the_same_frame_as_the_press() {
    for deferred in [false, true] {
        let (mut r, id) = fixture(false, 1372., 836.);
        let before = clip(&r, id);
        let rev = r.app.session.rev;
        let track = r.app.session.p.tracks[0].id;
        library_drop(&mut r, id, deferred, None);
        assert_eq!(
            r.app.session.p.tracks.len(),
            2,
            "press in prior frame: {deferred}"
        );
        assert_eq!(r.app.session.rev, rev + 1);
        assert_eq!(r.app.session.p.tracks[0].id, track);
        let c = &r.app.session.p.tracks[1].clips[0];
        assert_eq!((c.at, c.block), (PPQ, before.block));
        assert_eq!(clip(&r, id), before);
        r.app.history(false);
        assert_eq!(r.app.session.p.tracks.len(), 1);
        r.app.history(true);
        assert_eq!(r.app.session.p.tracks.len(), 2);
    }
}

#[test]
fn library_drag_uses_the_release_point_even_if_the_pointer_is_already_back_in_blocks() {
    let (mut r, id) = fixture(true, 980., 660.);
    library_drop(&mut r, id, true, Some(egui::pos2(100., 290.)));
    assert_eq!(r.app.session.p.tracks.len(), 2);
    assert_eq!(r.app.session.p.tracks[1].clips[0].at, PPQ);
}

#[test]
fn a_fast_drop_on_an_existing_lane_keeps_the_new_placement_linked() {
    let (mut r, id) = fixture(false, 1372., 836.);
    let before = clip(&r, id);
    let source = r.hit(&format!("bin-{}", before.block)).unwrap().center();
    let track = r.app.session.p.tracks[0].id;
    let dest = r.hit(&format!("drop-{track}")).unwrap().left_center() + vec2(9. * r.app.zoom, 0.);
    button(&mut r, source, true, Modifiers::NONE);
    button(&mut r, dest, false, Modifiers::NONE);
    let clips = &r.app.session.p.tracks[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[1].block, clips[1].at), (before.block, 9 * PPQ));
    assert_eq!(r.app.selected(), &[clips[1].id]);
}

#[test]
fn library_drop_needs_a_continuous_primary_gesture() {
    for how in 0..6 {
        let (mut r, id) = fixture(false, 1372., 836.);
        let source = r
            .hit(&format!("bin-{}", clip(&r, id).block))
            .unwrap()
            .center();
        let target = r.hit("drop-0").unwrap().left_center() + vec2(20., 0.);
        let start = if how == 5 {
            source - vec2(0., 42.)
        } else {
            source
        };
        button(&mut r, start, true, Modifiers::NONE);
        r.frame(vec![Event::PointerMoved(start + vec2(57., 0.))]);
        match how {
            0 => key(&mut r, Key::Escape, Modifiers::NONE),
            1 => {
                r.frame(vec![Event::PointerGone]);
            }
            2 => {
                r.frame(vec![Event::WindowFocused(false)]);
            }
            3 => {
                button(&mut r, source, false, Modifiers::NONE);
            }
            4 => {
                r.frame(vec![
                    Event::PointerButton {
                        pos: source,
                        pressed: false,
                        button: PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                    },
                    Event::PointerMoved(target),
                ]);
            }
            _ => {}
        }
        if how != 4 {
            button(&mut r, target, false, Modifiers::NONE);
        }
        r.frame(vec![]);
        assert_eq!(r.app.session.p.tracks.len(), 1, "gesture {how}");
        assert_eq!(r.app.session.rev, 0);
    }
}

#[test]
fn a_quick_timeline_move_or_trim_keeps_the_pressed_handle_and_release_sample() {
    for trim in [false, true] {
        for deferred in [false, true] {
            let (mut r, id) = fixture(true, 1372., 836.);
            let original = clip(&r, id);
            let from = if trim {
                handle(&r, id, "trim-in")
            } else {
                r.hit(&format!("clip-{id}")).unwrap().center()
            };
            let to = from + vec2(r.app.zoom, 0.);
            quick_drag(&mut r, from, to, deferred, Some(from));
            let edited = clip(&r, id);
            assert_eq!(edited.at, PPQ, "trim: {trim}, deferred: {deferred}");
            assert_eq!(edited.offset, if trim { 30000 } else { 0 });
            assert_eq!(r.app.session.rev, 1);
            r.app.history(false);
            assert_eq!(clip(&r, id), original);
        }
    }
}

#[test]
fn undo_and_redo_replace_old_trim_feedback_but_keep_warnings() {
    let (mut r, id) = fixture(false, 1372., 836.);
    let step = r.app.zoom;
    drag(&mut r, id, "trim-in", step);
    assert_eq!(clip(&r, id).offset, PPQ);
    assert!(r.app.notice().contains("Trim start"));
    key(&mut r, Key::Z, Modifiers::COMMAND);
    assert_eq!(clip(&r, id).offset, 0);
    assert_eq!(r.app.notice(), "Undid the last edit.");
    r.app.history(true);
    assert_eq!(clip(&r, id).offset, PPQ);
    assert_eq!(r.app.notice(), "Redid the last edit.");
    r.app.warn("Check your saved copy.");
    r.app.history(false);
    assert_eq!(clip(&r, id).offset, 0);
    assert!(r.app.warning);
    assert_eq!(r.app.notice(), "Check your saved copy.");
}

#[test]
fn pressing_a_clip_or_its_handles_without_dragging_does_not_edit_it() {
    let (mut r, id) = fixture(true, 980., 660.);
    let orig = clip(&r, id);
    for mark in ["trim-in", "trim-out", "fade-in", "fade-out", "clip"] {
        let a = handle(&r, id, mark);
        button(&mut r, a, true, Modifiers::NONE);
        button(&mut r, a + vec2(1., 0.), false, Modifiers::NONE);
        r.frame(vec![]);
        assert_eq!(clip(&r, id), orig);
        assert_eq!(r.app.session.rev, 0);
        r.frame(vec![]);
        if r.app.page == Page::Create {
            r.press("page-Arrange").unwrap();
        }
        r.app.last_pick = None;
    }
}

#[test]
fn trim_and_fade_one_take_from_either_end_with_one_undo_per_drag() {
    for (w, h) in [(980., 640.), (1420., 840.)] {
        let (mut r, id) = fixture(true, w, h);
        let beat = r.app.zoom;
        let src = clip(&r, id).block;
        let orig = r.app.session.p.blocks[&src].clone();
        drag(&mut r, id, "trim-in", beat);
        let first = clip(&r, id);
        assert_eq!(
            (r.app.session.p.start(&first), first.offset, first.span),
            (30000, 30000, None)
        );
        drag(&mut r, id, "trim-out", -beat);
        let second = clip(&r, id);
        assert_eq!((second.offset, second.span), (30000, Some(162000)));
        drag(&mut r, id, "fade-in", beat * 0.5);
        drag(&mut r, id, "fade-out", -beat * 0.5);
        let c = clip(&r, id);
        assert_eq!((c.fade_in, c.fade_out), (15000, 12000));
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!((clip(&r, id).fade_in, clip(&r, id).fade_out), (15000, 0));
        key(&mut r, Key::Y, Modifiers::COMMAND);
        assert_eq!(clip(&r, id), c);
        drag(&mut r, id, "trim-in", -beat);
        drag(&mut r, id, "trim-out", beat);
        let full = clip(&r, id);
        assert_eq!(
            (full.offset, full.span, full.fade_in, full.fade_out),
            (0, None, 15000, 12000)
        );
        assert_eq!(r.app.session.p.blocks[&src], orig);
    }
}

#[test]
fn preview_is_reversible_until_release_escape_and_a_lost_pointer_leave_no_edit() {
    for how in 0..4 {
        let (mut r, id) = fixture(true, 981., 641.);
        let before = clip(&r, id);
        let start = handle(&r, id, "trim-in");
        let end = start + vec2(65., 0.);
        button(&mut r, start, true, Modifiers::NONE);
        r.frame(vec![Event::PointerMoved(end)]);
        r.frame(vec![Event::PointerMoved(end + vec2(1., 1.))]);
        assert!(r.hit("edge-preview").is_ok());
        assert!(r.hit("edge-instructions").is_ok());
        assert_eq!(r.app.session.rev, 0);
        assert_eq!(clip(&r, id), before);
        match how {
            0 => key(&mut r, Key::Escape, Modifiers::NONE),
            1 => {
                r.frame(vec![Event::PointerGone]);
            }
            2 => {
                r.app
                    .session
                    .apply(Command::Name("Edited elsewhere".into()))
                    .unwrap();
            }
            _ => {
                r.frame(vec![Event::WindowFocused(false)]);
            }
        }
        button(&mut r, end, false, Modifiers::NONE);
        r.frame(vec![]);
        assert_eq!(clip(&r, id), before);
        assert_eq!(r.app.session.rev, u64::from(how == 2));
        assert!(r.hit("edge-preview").is_err());
        assert!(r.hit("edge-instructions").is_err());
    }
}

#[test]
fn free_audio_drag_reaches_sub_tick_frames_and_scrolling_does_not_invent_an_edge() {
    let (mut r, id) = fixture(true, 1240., 765.);
    let start = handle(&r, id, "trim-in");
    let end = start + vec2(17.07, 0.);
    button(&mut r, start, true, Modifiers::SHIFT);
    r.frame(vec![Event::PointerMoved(end)]);
    button(&mut r, end, false, Modifiers::SHIFT);
    r.frame(vec![]);
    let got = clip(&r, id);
    assert_eq!(got.offset, 6401);
    assert_eq!(r.app.session.p.start(&got), 6401);
    assert_ne!(r.app.session.p.frame(got.at), 6401);
    r.app.view.first = 2 * PPQ;
    r.frame(vec![]);
    assert!(r.hit(&format!("trim-in-{id}")).is_err());
    assert!(r.hit(&format!("trim-out-{id}")).is_ok());
    let mid = r.hit(&format!("clip-{id}")).unwrap().center();
    r.double(&format!("clip-{id}")).unwrap();
    assert!(mid.x > 0. && r.app.page == Page::Create);
}

#[test]
fn pattern_trim_uses_ticks_and_a_group_offers_only_fades() {
    let (mut r, id) = fixture(false, 1180., 742.);
    drag(&mut r, id, "trim-in", 80.);
    drag(&mut r, id, "trim-out", -160.);
    let c = clip(&r, id);
    assert_eq!((c.at, c.offset, c.span), (PPQ, PPQ, Some(5 * PPQ)));
    let group = r
        .app
        .session
        .apply(Command::Group {
            clips: vec![id],
            name: "Hook".into(),
        })
        .unwrap();
    r.app.select_clip(group, false);
    r.frame(vec![]);
    assert!(r.hit(&format!("trim-out-{group}")).is_err());
    drag(&mut r, group, "fade-out", -80.);
    assert_eq!(clip(&r, group).fade_out, 24000);
    r.double(&format!("clip-{group}")).unwrap();
    assert_eq!(r.app.scope(), clip(&r, group).block);
}

#[test]
fn bracket_keys_trim_to_the_playhead_and_shift_sets_the_fade() {
    let (mut r, id) = fixture(true, 1200., 768.);
    r.app.view.cursor = PPQ;
    key(&mut r, Key::OpenBracket, Modifiers::NONE);
    r.app.view.cursor = BAR + 2 * PPQ;
    key(&mut r, Key::CloseBracket, Modifiers::NONE);
    let c = clip(&r, id);
    assert_eq!((c.offset, c.span), (30000, Some(138000)));
    r.app.view.cursor = PPQ * 2;
    key(&mut r, Key::OpenBracket, Modifiers::SHIFT);
    r.app.view.cursor = BAR + PPQ;
    key(&mut r, Key::CloseBracket, Modifiers::SHIFT);
    let c = clip(&r, id);
    assert_eq!((c.fade_in, c.fade_out), (30000, 24000));
    r.app.view.cursor = BAR * 2;
    let rev = r.app.session.rev;
    key(&mut r, Key::OpenBracket, Modifiers::NONE);
    assert_eq!(r.app.session.rev, rev);
}

#[test]
fn the_same_handles_are_available_in_a_nested_repeat_and_do_not_take_over_the_body() {
    let (mut r, id) = fixture(true, 980., 640.);
    let group = r
        .app
        .session
        .apply(Command::Group {
            clips: vec![id],
            name: "Refrain".into(),
        })
        .unwrap();
    let second = r
        .app
        .session
        .apply(Command::Copy {
            clip: group,
            deep: false,
            at: BAR * 2,
        })
        .unwrap();
    r.app.select_clip(second, false);
    r.app.edit(clip(&r, second).block);
    r.app.select_clip(id, false);
    r.frame(vec![]);
    drag(&mut r, id, "trim-in", 64.);
    let key = format!("/{id}");
    assert_eq!(clip(&r, group).locks[&key], 24000);
    assert_eq!(clip(&r, second).locks[&key], 240000);
    let before = clip(&r, id);
    let center = r.hit(&format!("clip-{id}")).unwrap().center();
    r.drag(center, center + vec2(64., 0.));
    let moved = clip(&r, id);
    assert_eq!(moved.at, before.at + PPQ);
    assert_eq!(moved.offset, before.offset);
    assert_eq!(moved.span, before.span);
    assert_eq!(clip(&r, second).locks[&key], 264000);
}

#[test]
fn fade_handles_and_body_are_separate_in_a_compact_view() {
    let (mut r, id) = fixture(true, 980., 640.);
    drag(&mut r, id, "fade-in", 64.);
    drag(&mut r, id, "fade-out", -128.);
    for _ in 0..4 {
        r.frame(vec![]);
    }
    let clip = r.hit(&format!("clip-{id}")).unwrap();
    let mut seen = vec![];
    for name in ["fade-in", "fade-out", "trim-in", "trim-out"] {
        let rect = r.hit(&format!("{name}-{id}")).unwrap();
        assert!(clip.contains(rect.center()));
        assert!(!rect.contains(clip.center()));
        assert!(seen.iter().all(|v| !rect.intersects(*v)));
        seen.push(rect);
    }
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        let dir = std::path::PathBuf::from(dir);
        r.screenshot(&dir.join("Compact fade.png")).unwrap();
        let begin = handle(&r, id, "trim-in");
        button(&mut r, begin, true, Modifiers::NONE);
        r.frame(vec![Event::PointerMoved(begin + vec2(48., 0.))]);
        r.capture_frame(&dir.join("Trim preview.png")).unwrap();
        assert!(r.hit("edge-preview").is_ok());
    }
}
