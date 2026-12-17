//! Comp edits operate on project frames. They must not render new media.
use tracknest::{
    automation::{Point, Volume},
    commands::*,
    comp::{Choice, Comp},
    project::*,
    render::Renderer,
    storage,
};

fn take(s: &mut Session, label: &str, value: [f32; 2], len: usize, start: u64, trim: u64) -> Id {
    let block =
        s.p.add_audio(label, Asset::pcm(vec![value; len], RATE, 2).unwrap())
            .unwrap();
    s.apply(Command::PlaceAudio {
        block,
        frame: start,
        trim,
    })
    .unwrap()
}
fn pair(second: [f32; 2]) -> (Session, Id, Id) {
    let mut s = Session::new();
    s.p.master_db = 0.;
    let a = take(&mut s, "First", [0.5, -0.25], 20037, 1001, 37);
    let b = take(&mut s, "Second", second, 16063, 2005, 63);
    (s, a, b)
}
fn edit(a: Id, b: Id) -> Comp {
    let mut v = Comp::new(vec![a, b]);
    v.fade = 4;
    v.choose(b, 6007, 12011).unwrap();
    v
}
fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut v = vec![[0.; 2]; r.end as usize];
    r.fill(&mut v).unwrap();
    v
}
#[test]
fn hard_cut_starts_and_ends_at_the_chosen_sample_and_transfers_trim_exactly() {
    let (mut s, a, b) = pair([-0.5, 0.25]);
    let mut v = edit(a, b);
    v.fade = 0;
    let id = s.apply(Command::Comp(v)).unwrap();
    let t = s.p.track(id).unwrap();
    assert_eq!(t.clips.len(), 3);
    let slices = t
        .clips
        .iter()
        .map(|c| {
            (
                s.p.start(c),
                c.offset,
                c.span.unwrap(),
                c.fade_in,
                c.fade_out,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        slices,
        [
            (1001, 37, 5006, 0, 0),
            (6007, 4065, 6004, 0, 0),
            (12011, 11047, 8990, 0, 0)
        ]
    );
    assert!(s.p.clip(a).unwrap().mute && s.p.clip(b).unwrap().mute);
    let sound = render(&s.p);
    assert_eq!(sound.len(), 21001);
    for (i, x) in sound.iter().enumerate() {
        let expected = match i {
            0..=1000 => [0., 0.],
            6007..12011 => [-0.5, 0.25],
            _ => [0.5, -0.25],
        };
        assert_eq!(x, &expected, "sample {i}");
    }
}
#[test]
fn linear_blends_cancel_at_the_centre_and_identical_performances_stay_at_unity() {
    for sign in [1., -1.] {
        let (mut s, a, b) = pair([0.5 * sign, -0.25 * sign]);
        s.apply(Command::Comp(edit(a, b))).unwrap();
        let sound = render(&s.p);
        for (i, sample) in sound.iter().enumerate().skip(1001) {
            let portion = match i {
                6005..=6008 => (i - 6005) as f32 / 4.,
                6009..=12008 => 1.,
                12009..=12012 => (12013 - i) as f32 / 4.,
                _ => 0.,
            };
            let gain = 1. + (sign - 1.) * portion;
            assert_eq!(*sample, [0.5 * gain, -0.25 * gain], "sample {i}");
        }
    }
}
#[test]
fn painting_over_an_earlier_choice_preserves_the_uncovered_words_and_main_can_erase() {
    let (mut s, a, b) = pair([-0.5, 0.25]);
    let c = take(&mut s, "Third", [0.1, 0.2], 16000, 3000, 0);
    let mut v = Comp::new(vec![a, b, c]);
    v.choose(b, 4000, 13000).unwrap();
    v.choose(c, 5000, 9000).unwrap();
    v.choose(c, 8500, 9900).unwrap();
    v.choose(a, 7000, 7800).unwrap();
    assert_eq!(
        v.picks,
        [
            Choice {
                clip: b,
                from: 4000,
                to: 5000
            },
            Choice {
                clip: c,
                from: 5000,
                to: 7000
            },
            Choice {
                clip: c,
                from: 7800,
                to: 9900
            },
            Choice {
                clip: b,
                from: 9900,
                to: 13000
            },
        ]
    );
    s.apply(Command::Comp(v)).unwrap();
    assert_eq!(s.p.tracks.last().unwrap().clips.len(), 7);
}
#[test]
fn blends_shift_to_stay_inside_available_recording_at_both_edges() {
    let (mut s, a, b) = pair([-0.5, 0.25]);
    let mut v = Comp::new(vec![a, b]);
    v.choose(b, 2005, 18005).unwrap();
    v.fade = 48;
    s.apply(Command::Comp(v)).unwrap();
    let t = s.p.tracks.last().unwrap();
    assert_eq!(t.clips[0].span, Some(2005 + 49 - 1001));
    assert_eq!(s.p.start(&t.clips[1]), 2005);
    assert_eq!(t.clips[1].span, Some(16000));
    assert_eq!(s.p.start(&t.clips[2]), 18005 - 49);
    let x = render(&s.p);
    for (f, l) in [
        (2005, 0.5),
        (2029, 0.),
        (2053, -0.5),
        (17956, -0.5),
        (17980, 0.),
        (18004, 0.5),
    ] {
        assert!((x[f][0] - l).abs() < 1e-6, "at {f}");
    }
}
#[test]
fn copy_mode_mute_choice_track_automation_and_absolute_cues_survive_reopen() {
    for deep in [false, true] {
        let (mut s, a, b) = pair([0.125, -0.75]);
        let mut v = edit(a, b);
        v.deep = deep;
        v.mute_originals = deep;
        let main = &mut s.p.tracks[0];
        main.mix.db = -3.;
        main.mix.send = 0.25;
        main.clips[0].fade_in = 100;
        main.clips[0].fade_out = 101;
        main.volume = Volume {
            points: vec![Point { at: 0, gain: 0.8 }, Point { at: 120, gain: 1. }].into(),
            bypass: false,
        };
        s.p.tracks[1].clips[0].gain = -4.;
        s.p.tracks[1].clips[0].pan = -0.4;
        let before = s.p.clone();
        let id = s.apply(Command::Comp(v)).unwrap();
        let t = s.p.track(id).unwrap().clone();
        assert_eq!(t.mix, before.tracks[0].mix);
        assert_eq!(t.volume, before.tracks[0].volume);
        assert_eq!((t.clips[0].fade_in, t.clips[2].fade_out), (100, 101));
        assert_eq!((t.clips[1].gain, t.clips[1].pan), (-4., -0.4));
        assert_eq!(t.clips[0].block, t.clips[2].block);
        assert_eq!(s.p.media.len(), 2);
        assert_eq!(s.p.blocks.len(), if deep { 4 } else { 2 });
        for (old, i) in [(a, 0), (b, 1)] {
            let original = s.p.clip(old).unwrap();
            assert_eq!(original.mute, deep);
            assert_eq!(original.block != t.clips[i].block, deep);
            assert_ne!(original.id, t.clips[i].id);
            assert_eq!(
                s.p.blocks[&original.block].source(),
                s.p.blocks[&t.clips[i].block].source()
            );
        }
        assert!(s.undo());
        assert_eq!(s.p.tracks, before.tracks);
        assert_eq!(s.p.blocks, before.blocks);
        assert!(s.redo());
        assert_eq!(s.p.track(id), Some(&t));
        s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
        assert_eq!(s.p.track(id), Some(&t));
        let path = std::env::temp_dir().join(format!("Tracknest-comp-{}.nest", s.p.id));
        storage::save(&s.p, &path).unwrap();
        let p = storage::open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(p.tracks, s.p.tracks);
        assert_eq!(p.blocks, s.p.blocks);
        assert_eq!(p.media.len(), 2);
    }
}
#[test]
fn invalid_stale_and_unpermitted_edits_are_atomic_and_retries_do_not_double_place() {
    let (mut s, a, b) = pair([0.3, -0.2]);
    let orig = edit(a, b);
    let before = s.p.clone();
    let rev = s.rev;
    for i in 0..10 {
        let mut v = orig.clone();
        match i {
            0 => v.picks.clear(),
            1 => v.takes.push(b),
            2 => v.takes[0] = 0,
            3 => v.picks[0].to = 18006,
            4 => v.picks[0].clip = 999999,
            5 => v.picks.push(v.picks[0]),
            6 => v.picks[0].to = 6007,
            7 => v.fade = u32::MAX,
            8 => v.picks[0].to = 6008,
            _ => v.picks[0].from = u64::MAX,
        }
        assert!(s.apply(Command::Comp(v)).is_err(), "invalid case {i}");
        assert_eq!(s.rev, rev);
        assert_eq!(s.p.tracks, before.tracks);
        assert_eq!(s.p.blocks, before.blocks);
        assert_eq!(s.p.next, before.next);
    }
    let mut r = Request {
        version: 1,
        project: s.p.id,
        revision: rev,
        request: 17,
        command: Command::Comp(orig),
    };
    assert!(s.dispatch(&r, Grant::View).is_err());
    let id = s.dispatch(&r, Grant::Edit).unwrap();
    assert_eq!(s.dispatch(&r, Grant::Edit).unwrap(), id);
    r.request += 1;
    assert!(s.dispatch(&r, Grant::Edit).is_err());
    assert_eq!(s.p.tracks.len(), 3);
    assert_eq!(s.rev, rev + 1);
}

#[test]
fn grouping_and_an_independent_fork_keep_non_tick_cut_positions_after_a_tempo_change() {
    let (mut s, a, b) = pair([0.3, -0.2]);
    let id = s.apply(Command::Comp(edit(a, b))).unwrap();
    let reference = render(&s.p);
    let clips = s.p.track(id).unwrap().clips.iter().map(|c| c.id).collect();
    let group = s
        .apply(Command::Group {
            clips,
            name: "Verse".into(),
        })
        .unwrap();
    let original = s.p.clip(group).unwrap().clone();
    assert_eq!(original.locks.len(), 3);
    s.apply(Command::Tempo { at: 0, bpm: 119000 }).unwrap();
    let id = s.isolate(group).unwrap();
    let copy = s.p.clip(id).unwrap();
    assert_ne!(copy.block, original.block);
    // Lock keys contain decimal placement IDs. A fork can cross a digit
    // boundary, so compare the ordered children, never lexical map order.
    for parent in [&original, copy] {
        let child_frames = s.p.tracks_in(parent.block).unwrap()[0]
            .clips
            .iter()
            .map(|c| s.p.start(&parent.child(c)))
            .collect::<Vec<_>>();
        assert_eq!(child_frames, [1001, 6005, 12009]);
    }
    let result = render(&s.p);
    assert!(result.len() >= reference.len());
    assert_eq!(
        result.iter().zip(&reference).position(|(a, b)| a != b),
        None
    );
}
#[test]
fn failed_group_or_pattern_selection_and_a_touching_non_overlap_leave_every_take_intact() {
    let (mut s, a, b) = pair([0.3, -0.2]);
    let c = take(&mut s, "Later", [0.25, 0.75], 1024, 21001, 0);
    let pattern = s.p.add(Block::notes(
        "Pattern",
        "soft-keys",
        BAR,
        vec![Note::new(60, 0, PPQ)],
    ));
    let t = s.p.add_track(0, "Music").unwrap();
    let music = s.p.place(t, pattern, 0).unwrap();
    let g = s
        .apply(Command::Group {
            clips: vec![b],
            name: "Alternate".into(),
        })
        .unwrap();
    let tracks = s.p.tracks.clone();
    for alt in [b, c, music, g] {
        let candidate = edit(a, alt);
        assert!(s.apply(Command::Comp(candidate)).is_err());
        assert_eq!(s.p.tracks, tracks);
    }
}

#[test]
fn hearing_the_main_or_the_comp_is_bounded_and_does_not_change_any_saved_clip() {
    let (mut s, a, b) = pair([0.3, -0.2]);
    let music = take(&mut s, "Backing", [0.11, 0.2], 24000, 0, 0);
    s.p.tracks[0].mix.db = -6.;
    s.p.tracks[1].mix.db = -12.;
    let before = s.p.clone();
    let v = edit(a, b);
    for with_backing in [false, true] {
        let main = v.audition(&s.p, false, with_backing).unwrap();
        let comp = v.audition(&s.p, true, with_backing).unwrap();
        let range = 3007..13057;
        let a = tracknest::device::rehearse_window(&main, range.clone(), RATE, 37).unwrap();
        let b = tracknest::device::rehearse_window(&comp, range.clone(), RATE, 383).unwrap();
        assert_eq!(a.len(), 10050);
        assert_eq!(b.len(), a.len());
        assert_eq!(a[0], b[0]);
        assert_eq!(a[10049], b[10049]);
        let dry = s.p.tracks[0].mix.db;
        let gain = 10f32.powf(dry / 20.);
        let bed = if with_backing { 0.11 } else { 0. };
        assert!((a[5000][0] - bed - 0.5 * gain).abs() < 1e-6);
        assert!((b[5000][0] - bed - 0.3 * gain).abs() < 1e-6);
        let down = tracknest::device::rehearse_window(&comp, range, 44100, 17).unwrap();
        assert_eq!(down.len(), (10050usize * 44100).div_ceil(48000));
        assert!(tracknest::device::rehearse_window(&comp, 20..20, 48000, 47).is_err());
        assert!(!s.p.clip(music).unwrap().mute);
        assert_eq!(before.tracks, s.p.tracks);
        assert_eq!(before.blocks, s.p.blocks);
        assert_eq!(before.next, s.p.next);
    }
}

#[test]
fn upsampling_the_last_half_frame_cannot_leak_the_excluded_word() {
    let mut s = Session::new();
    s.p.master_db = 0.;
    let mut data = vec![[0., 0.]; 500];
    data[200] = [1., -1.];
    let b =
        s.p.add_audio("Excluded", Asset::pcm(data, RATE, 2).unwrap())
            .unwrap();
    s.apply(Command::PlaceAudio {
        block: b,
        frame: 0,
        trim: 0,
    })
    .unwrap();
    let window = tracknest::device::rehearse_window(&s.p, 100..200, 96000, 31).unwrap();
    assert_eq!(window.len(), 200);
    assert!(window.iter().all(|v| v == &[0.; 2]));
}

#[test]
fn independent_results_can_be_found_in_blocks_even_after_repeating_the_same_comp() {
    let (mut s, a, b) = pair([0.12, -0.33]);
    let original = s.p.blocks.clone();
    for _ in 0..2 {
        s.apply(Command::Comp(edit(a, b))).unwrap();
    }
    for (id, source) in original {
        assert_eq!(source, s.p.blocks[&id]);
    }
    let names =
        s.p.blocks
            .values()
            .map(|b| b.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(names.len(), s.p.blocks.len());
    let tracks =
        s.p.tracks
            .iter()
            .map(|t| t.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(tracks.len(), s.p.tracks.len());
    assert_eq!(s.p.media.len(), 2);
}

#[test]
fn the_primary_take_determines_the_comp_bus_and_dry_comparison_is_portable() {
    let (mut s, a, b) = pair([0.3, -0.2]);
    let first = s.p.owner(a).unwrap().id;
    let bus = s
        .apply(Command::Bus {
            name: "Vocal blend".into(),
            inputs: vec![first],
        })
        .unwrap();
    let v = edit(a, b);
    for use_comp in [false, true] {
        let dry = v.audition(&s.p, use_comp, false).unwrap();
        assert!(dry.buses().is_empty());
        assert_eq!(dry.tracks.len(), 1);
        let with_band = v.audition(&s.p, use_comp, true).unwrap();
        assert_eq!(
            with_band.output(with_band.tracks.last().unwrap().id),
            Some(bus)
        );
    }
    let comp = s.apply(Command::Comp(v)).unwrap();
    assert_eq!(s.p.output(comp), Some(bus));
    assert!(s.undo() && s.p.output(comp).is_none());
    assert!(s.redo() && s.p.output(comp) == Some(bus));
}
