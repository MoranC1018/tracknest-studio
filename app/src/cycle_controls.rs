//! Rehearse the real Arrange events. No endpoint is opened.
use super::*;
use crate::check::{key, Rig};
use egui::{vec2, Event, Key, Modifiers, PointerButton};
fn draw(r: &mut Rig) {
    for _ in 0..3 {
        r.frame(vec![]);
    }
    assert!(!r.app.active());
}
fn fixture(w: f32, h: f32) -> (Rig, Id) {
    let mut r = Rig::new(w, h);
    let p = &mut r.app.session.p;
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120000,
    });
    let block = p.add(Block::notes(
        "Walk",
        "tight-kick",
        4 * BAR,
        vec![Note::new(36, 0, PPQ)],
    ));
    let track = p.add_track(0, "Beat").unwrap();
    let clip = p.place(track, block, 0).unwrap();
    r.app.zoom = 50.;
    r.app.snap = PPQ / 4;
    draw(&mut r);
    (r, clip)
}
fn point(r: &Rig, beat: f32) -> Pos2 {
    Pos2::new(
        r.hit("drop-0").unwrap().left() + beat * r.app.zoom,
        r.hit("arrange-canvas").unwrap().top() + 12.,
    )
}
fn drag(r: &mut Rig, a: f32, b: f32) {
    r.drag(point(r, a), point(r, b));
    draw(r)
}
fn hold(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        },
    ]
}
#[test]
fn drag_either_way_keep_the_selected_clip_and_resize_both_ends() {
    for (w, h) in [(980., 640.), (1350., 800.)] {
        for (a, b) in [(1., 6.), (6., 1.)] {
            let (mut r, id) = fixture(w, h);
            r.press(&format!("clip-{id}")).unwrap();
            drag(&mut r, a, b);
            let strip = r.hit("cycle-strip").unwrap();
            assert!((strip.left() - point(&r, 1.).x).abs() < 0.5);
            assert!((strip.right() - point(&r, 6.).x).abs() < 0.5);
            assert!(r.hit("loop-active").is_ok());
            assert_eq!(r.app.cursor(), PPQ);
            assert_eq!(r.app.selected(), &[id]);
            let left = r.hit("cycle-in-grip").unwrap().center();
            r.drag(left, point(&r, 2.));
            draw(&mut r);
            let right = r.hit("cycle-out-grip").unwrap().center();
            r.drag(right, point(&r, 5.5));
            draw(&mut r);
            let trimmed = r.hit("cycle-strip").unwrap();
            assert!((trimmed.left() - point(&r, 2.).x).abs() < 0.5);
            assert!((trimmed.right() - point(&r, 5.5).x).abs() < 0.5);
            r.press("loop").unwrap();
            draw(&mut r);
            assert!(r.hit("loop-active").is_err() && r.hit("cycle-strip").is_ok());
            key(&mut r, Key::L, Modifiers::NONE);
            draw(&mut r);
            assert!(r.hit("loop-active").is_ok());
            r.click(point(&r, 3.25));
            draw(&mut r);
            assert_eq!(r.app.cursor(), PPQ * 13 / 4);
            assert_eq!(r.hit("cycle-strip").unwrap(), trimmed);
            assert!(!r.app.session.dirty() && !r.app.session.can_undo());
        }
    }
}
#[test]
fn cancel_on_escape_focus_loss_pointer_loss_history_and_escape_from_the_ruler() {
    for how in 0..5 {
        let (mut r, _) = fixture(1280., 780.);
        drag(&mut r, 2., 6.);
        let prior = r.hit("cycle-strip").unwrap();
        let (from, mut to) = (point(&r, 1.), point(&r, 5.));
        r.frame(hold(from, true, Modifiers::NONE));
        r.frame(vec![Event::PointerMoved(to)]);
        draw(&mut r);
        assert!(r.hit("cycle-preview").is_ok());
        match how {
            0 => key(&mut r, Key::Escape, Modifiers::NONE),
            1 => {
                r.frame(vec![Event::WindowFocused(false)]);
            }
            2 => {
                r.frame(vec![Event::PointerGone]);
            }
            3 => {
                r.app
                    .session
                    .apply(Command::Name("Changed".into()))
                    .unwrap();
            }
            _ => to.y += 300.,
        }
        r.frame(hold(to, false, Modifiers::NONE));
        draw(&mut r);
        assert!(r.hit("cycle-preview").is_err());
        assert_eq!(r.hit("cycle-strip").unwrap(), prior);
        assert_eq!(r.app.cursor(), 2 * PPQ);
    }
}
#[test]
fn song_and_nested_loop_settings_are_independent_and_back_restores_the_ruler() {
    let (mut r, id) = fixture(1290., 780.);
    let g = r
        .app
        .session
        .apply(Command::Group {
            clips: vec![id],
            name: "Beat group".into(),
        })
        .unwrap();
    draw(&mut r);
    drag(&mut r, 2., 7.);
    let before = r.hit("cycle-strip").unwrap();
    r.double(&format!("clip-{g}")).unwrap();
    draw(&mut r);
    assert_ne!(r.app.scope(), 0);
    assert!(r.hit("cycle-strip").is_err() && r.hit("loop-active").is_err());
    drag(&mut r, 1., 4.);
    assert!(r.hit("cycle-strip").is_ok());
    r.press("back").unwrap();
    draw(&mut r);
    assert_eq!(r.hit("cycle-strip").unwrap(), before);
    assert!(r.hit("loop-active").is_ok());
}
#[test]
fn a_plain_click_on_the_tempo_still_targets_that_point() {
    let (mut r, _) = fixture(988., 645.);
    drag(&mut r, 2., 6.);
    let tag = point(&r, 4.) + vec2(21., 18.);
    r.click(tag);
    draw(&mut r);
    assert_eq!(r.app.cursor(), BAR);
    assert!(r.hit("cycle-strip").is_ok());
    assert!(r.app.session.p.tempos.len() == 2 && !r.app.session.dirty());
}

#[test]
fn shift_precision_and_play_use_the_same_song_samples_after_scrolling() {
    let (mut r, _) = fixture(980., 640.);
    r.app.view.first = PPQ;
    draw(&mut r);
    let a = point(&r, 1.) + vec2(0.125, 0.);
    let b = point(&r, 4.25) + vec2(0.125, 0.);
    r.frame(hold(a, true, Modifiers::SHIFT));
    assert_eq!(r.app.view.first, PPQ);
    r.frame(vec![Event::PointerMoved(b)]);
    r.frame(hold(b, false, Modifiers::SHIFT));
    draw(&mut r);
    let window = formats::Excerpt {
        start: 60075,
        end: 150060,
    };
    assert_eq!(r.app.view.cycle.span, Some(window.into()));
    r.press("transport-play").unwrap();
    draw(&mut r);
    assert_eq!(r.app.silent_span.take(), Some(window));
    let score = r.app.silent_preview.take().unwrap();
    let run = device::rehearse_marked(&score, window, RATE, 181, 2).unwrap();
    let (a, b) = run.split_at(89985);
    assert!(a == b);
    assert!(!r.app.session.dirty() && !r.app.active());
}

#[test]
fn fitted_arrangement_stays_visible_while_the_last_effect_rings_out() {
    let (mut r, clip) = fixture(980., 640.);
    r.press("fit").unwrap();
    draw(&mut r);
    let mut device = Device::synthetic_playing();
    device.start = r.app.session.p.frame(4 * BAR + PPQ);
    r.app.reset_at = BAR;
    r.app.start_audio(Ok(device), Transport::Song);
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(r.app.cursor() > 4 * BAR);
    assert_eq!(r.app.view.first, 0);
    assert!(r.hit(&format!("clip-{clip}")).is_ok());
    r.app.device.as_ref().unwrap().finish_playback_fixture();
    draw(&mut r);
    assert_eq!(r.app.cursor(), BAR);
    assert_eq!(r.app.view.first, 0);
}

#[test]
fn finishing_a_song_reveals_the_starting_cue_after_paging() {
    let (mut r, _) = fixture(980., 640.);
    let mut device = Device::synthetic_playing();
    device.start = r.app.session.p.frame(3 * BAR + 2 * PPQ);
    r.app.reset_at = PPQ;
    r.app.start_audio(Ok(device), Transport::Song);
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(r.app.view.first > PPQ);
    r.app.device.as_ref().unwrap().finish_playback_fixture();
    draw(&mut r);
    assert_eq!(r.app.cursor(), PPQ);
    assert!(r.app.view.first <= PPQ);
    assert!(!r.app.session.dirty());
}

#[test]
fn shortening_the_song_does_not_reinterpret_a_loop_as_whole_song_playback() {
    let (mut r, id) = fixture(980., 640.);
    drag(&mut r, 2., 6.);
    r.app.session.apply(Command::Delete(id)).unwrap();
    draw(&mut r);
    r.press("transport-play").unwrap();
    assert!(r.app.silent_preview.is_none() && r.app.silent_span.is_none());
    assert!(r.app.notice().contains("past the song"));
}
#[test]
fn shift_alone_never_scrolls_the_timeline_but_shift_wheel_still_does() {
    let (mut r, _) = fixture(980., 640.);
    r.app.view.first = BAR;
    draw(&mut r);
    let pos = point(&r, 2.);
    for _ in 0..4 {
        r.frame(vec![
            Event::PointerMoved(pos),
            Event::Key {
                key: Key::F8,
                physical_key: Some(Key::F8),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            },
        ]);
    }
    assert_eq!(r.app.view.first, BAR);
    r.frame(vec![
        Event::PointerMoved(pos),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -23.),
            modifiers: Modifiers::SHIFT,
        },
        Event::Key {
            key: Key::F8,
            physical_key: Some(Key::F8),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        },
    ]);
    draw(&mut r);
    assert_eq!(r.app.view.first, BAR + PPQ);
}

fn recall(r: &mut Rig, id: Id) {
    r.press("cycle-list").unwrap();
    draw(r);
    r.press(&format!("cycle-load-{id}")).unwrap();
    draw(r);
}
#[test]
fn named_passages_use_explicit_saves_and_follow_history_in_a_compact_window() {
    use crate::check::type_in;
    use crate::regions::Span;
    let (mut r, clip) = fixture(980., 640.);
    drag(&mut r, 2., 6.);
    for tag in [
        "cycle-list",
        "cycle-name",
        "cycle-in",
        "cycle-out",
        "cycle-time",
        "cycle-save",
    ] {
        let b = r.hit(tag).unwrap();
        assert!(
            b.left() > 0. && b.right() <= 980. && b.bottom() < 625.,
            "{tag} {b:?}"
        );
    }
    type_in(&mut r, "cycle-name", "Hook").unwrap();
    assert!(!r.app.session.dirty() && r.app.selected().is_empty());
    r.press("cycle-save").unwrap();
    draw(&mut r);
    let first = r.app.session.p.regions()[0].clone();
    assert_eq!(first.name, "Hook");
    assert_eq!(
        first.span,
        Span::Beats {
            start: 2 * PPQ,
            end: 6 * PPQ
        }
    );
    assert!(r.app.session.dirty());
    drag(&mut r, 3., 7.);
    assert_eq!(r.app.session.p.region(first.id), Some(&first));
    type_in(&mut r, "cycle-name", "Refrain").unwrap();
    r.press("cycle-update").unwrap();
    draw(&mut r);
    let edited = r.app.session.p.region(first.id).unwrap().clone();
    assert_eq!(edited.name, "Refrain");
    assert_eq!(
        edited.span,
        Span::Beats {
            start: 3 * PPQ,
            end: 7 * PPQ
        }
    );
    key(&mut r, Key::Z, Modifiers::COMMAND);
    draw(&mut r);
    assert_eq!(r.app.session.p.region(first.id), Some(&first));
    assert_eq!(r.app.view.cycle.span, Some(first.span));
    key(&mut r, Key::Y, Modifiers::COMMAND);
    draw(&mut r);
    assert_eq!(r.app.view.cycle.span, Some(edited.span));
    r.press("cycle-time").unwrap();
    draw(&mut r);
    r.press("cycle-frames").unwrap();
    draw(&mut r);
    type_in(&mut r, "cycle-in", "90017").unwrap();
    type_in(&mut r, "cycle-out", "192037").unwrap();
    let precise = Span::Time {
        start: 90017,
        end: 192037,
    };
    assert_eq!(r.app.view.cycle.span, Some(precise));
    type_in(&mut r, "cycle-name", "Breath").unwrap();
    r.press("cycle-save").unwrap();
    draw(&mut r);
    assert_eq!(r.app.session.p.regions().len(), 2);
    let breath = r.app.session.p.regions()[1].clone();
    assert_eq!(breath.name, "Breath");
    assert_eq!(breath.span, precise);
    assert_eq!(r.app.session.p.region(first.id), Some(&edited));
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&std::path::Path::new(&dir).join("Saved loops.png"))
            .unwrap();
    }
    r.press("cycle-clear").unwrap();
    draw(&mut r);
    assert!(r.hit("cycle-strip").is_err() && r.hit("loop-active").is_err());
    assert_eq!(r.app.session.p.regions().len(), 2);
    recall(&mut r, first.id);
    assert_eq!(r.app.view.cycle.span, Some(edited.span));
    assert!(r.hit("loop-active").is_ok());
    r.press("cycle-remove").unwrap();
    draw(&mut r);
    assert_eq!(r.app.session.p.regions(), std::slice::from_ref(&breath));
    key(&mut r, Key::Z, Modifiers::COMMAND);
    draw(&mut r);
    assert_eq!(r.app.session.p.region(first.id), Some(&edited));
    recall(&mut r, breath.id);
    assert_eq!(r.app.view.cycle.span, Some(precise));
    r.press(&format!("clip-{clip}")).unwrap();
    draw(&mut r);
    assert!(r.hit("cycle-name").is_err() && r.hit("cycle-strip").is_ok());
    assert!(r.app.silent_preview.is_none());
}
#[test]
fn a_timed_clip_can_set_both_bounds_without_rounding_or_editing_the_model() {
    use crate::regions::Span;
    let (mut r, _) = fixture(1200., 710.);
    let p = &mut r.app.session.p;
    let track = p.add_track(0, "Voice").unwrap();
    let block = p
        .add_audio("Free", Asset::mono(vec![0.1; 60023], RATE).unwrap())
        .unwrap();
    let placed = p.place(track, block, PPQ).unwrap();
    p.refresh_locks(&Project::new());
    draw(&mut r);
    r.press(&format!("clip-{placed}")).unwrap();
    key(&mut r, Key::L, Modifiers::COMMAND);
    draw(&mut r);
    let exact = Span::Time {
        start: 30000,
        end: 90023,
    };
    assert_eq!(r.app.view.cycle.span, Some(exact));
    assert!(r.hit("cycle-frames").is_ok() && r.hit("loop-active").is_ok());
    r.press("cycle-beats").unwrap();
    draw(&mut r);
    assert!(matches!(r.app.view.cycle.span, Some(Span::Beats { .. })));
    r.press("cycle-selection").unwrap();
    draw(&mut r);
    assert_eq!(r.app.view.cycle.span, Some(exact));
    assert!(!r.app.session.dirty() && !r.app.session.can_undo());
}
#[test]
fn one_bar_and_automation_are_two_separate_inspectors_and_name_typing_has_priority() {
    use crate::regions::Span;
    let (mut r, id) = fixture(980., 640.);
    r.press(&format!("clip-{id}")).unwrap();
    r.click(point(&r, 1.5));
    draw(&mut r);
    r.press("cycle-panel").unwrap();
    draw(&mut r);
    r.press("cycle-bar").unwrap();
    draw(&mut r);
    assert_eq!(
        r.app.view.cycle.span,
        Some(Span::Beats {
            start: PPQ * 3 / 2,
            end: PPQ * 11 / 2
        })
    );
    r.press("cycle-name").unwrap();
    key(&mut r, Key::L, Modifiers::NONE);
    key(&mut r, Key::Delete, Modifiers::NONE);
    assert!(r.hit("loop-active").is_ok() && r.app.session.p.clip(id).is_some());
    key(&mut r, Key::Enter, Modifiers::NONE);
    draw(&mut r);
    r.press("track-volume").unwrap();
    draw(&mut r);
    assert!(r.app.view.volume && r.hit("cycle-name").is_err());
    r.press("cycle-panel").unwrap();
    draw(&mut r);
    assert!(!r.app.view.volume && r.hit("cycle-name").is_ok());
    key(&mut r, Key::Escape, Modifiers::NONE);
    draw(&mut r);
    assert!(r.hit("cycle-name").is_err() && r.hit("cycle-strip").is_ok());
    assert!(r.app.session.p.clip(id).is_some() && !r.app.session.dirty());
}
