use tracknest::{commands::*, project::*, render::*};
fn signal() -> Project {
    let mut p = Project::new();
    p.master_db = 0.;
    p.return_db = 0.;
    let b = p
        .add_audio("Signal", Asset::mono(vec![0.4; 44100], 44100).unwrap())
        .unwrap();
    let t = p.add_track(0, "Take").unwrap();
    p.place(t, b, 0).unwrap();
    p.tracks[0].mix.pan = -1.;
    p.tracks[0].mix.send = 0.25;
    p.refresh_locks(&Project::new());
    p
}
#[test]
fn aligned_wet_return_and_pan() {
    let p = signal();
    let mut r = Renderer::new(&p, 0).unwrap();
    assert_eq!(r.end, 48000);
    let mut out = vec![[0.; 2]; 1000];
    r.fill(&mut out).unwrap();
    assert!((out[500][0] - 0.4).abs() < 0.0001);
    assert!(out[500][1].abs() < 0.0001);
    for _ in 0..15 {
        r.fill(&mut out).unwrap();
    }
    assert!(r.wet[0].abs() + r.wet[1].abs() > 0.01);
    for ch in 0..2 {
        assert!((r.direct[0][ch] + r.wet[ch] - out[999][ch]).abs() < 1e-6);
    }
    let mut mix = p.tracks[0].mix;
    mix.mute = true;
    r.set_mix(p.tracks[0].id, mix);
    r.fill(&mut out).unwrap();
    assert!(r.direct[0].iter().all(|x| x.abs() < 1e-5));
}
#[test]
fn crossing_vocal_stays_in_time_and_notes_follow_markers() {
    let mut p = signal();
    p.tracks[0].mix.send = 0.;
    p.tracks[0].clips[0].at = BAR;
    p.refresh_locks(&Project::new());
    let mut s = Session::from_project(p);
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
    let mut r = Renderer::new(&s.p, 0).unwrap();
    let mut a = vec![[0.; 2]; 168000];
    r.fill(&mut a).unwrap();
    assert_eq!(r.end, 168000);
    assert_eq!(a[119999], [0.; 2]);
    assert!(a[120001][0] > 0.39 && a[167990][0] > 0.39);
}
#[test]
fn explicit_move_reanchors_but_unrelated_edits_do_not() {
    let mut s = Session::from_project(signal());
    let track = s.p.tracks[0].id;
    let clip = s.p.tracks[0].clips[0].id;
    s.apply(Command::Move {
        clip,
        track,
        at: BAR,
    })
    .unwrap();
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 120000);
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
    s.apply(Command::Name("Keep recording".into())).unwrap();
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 120000);
    s.apply(Command::Move {
        clip,
        track,
        at: BAR * 2,
    })
    .unwrap();
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 192000);
    assert!(s.undo());
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 120000);
}

#[test]
fn same_position_fork_keeps_held_audio_anchors_through_tempo_change_and_reopen() {
    for nesting in 0..=2 {
        let mut s = Session::from_project(signal());
        let mut root = s.p.tracks[0].clips[0].id;
        s.apply(Command::Move {
            track: s.p.tracks[0].id,
            clip: root,
            at: BAR,
        })
        .unwrap();
        for _ in 0..nesting {
            root = s
                .apply(Command::Group {
                    clips: vec![root],
                    name: "Verse".into(),
                })
                .unwrap();
        }
        s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
        let fork = s.isolate(root).unwrap();
        let anchor = |p: &Project, id| *p.clip(id).unwrap().locks.values().next().unwrap();
        assert_eq!(
            anchor(&s.p, fork),
            120000,
            "Failed at group depth {nesting}"
        );
        assert!(s.undo());
        assert_eq!(anchor(&s.p, root), 120000);
        assert!(s.redo());
        assert_eq!(anchor(&s.p, fork), 120000);
        let file = std::env::temp_dir().join(format!("Tracknest-hold-{}-{nesting}.nest", s.p.id));
        tracknest::storage::save(&s.p, &file).unwrap();
        let p = tracknest::storage::open(&file).unwrap();
        assert_eq!(anchor(&p, fork), 120000);
        let mut r = Renderer::new(&p, 0).unwrap();
        r.seek_forward(119999).unwrap();
        assert_eq!(r.next_frame().unwrap(), [0.; 2]);
        assert!(r.next_frame().unwrap()[0] > 0.3);
        let moved = s
            .apply(Command::Copy {
                clip: fork,
                deep: true,
                at: BAR * 2,
            })
            .unwrap();
        assert_eq!(anchor(&s.p, moved), 192000);
    }
}
#[test]
fn nested_child_replacement_retains_occurrence_specific_time() {
    let mut s = Session::from_project(signal());
    let child = s.p.tracks[0].clips[0].id;
    s.apply(Command::Move {
        track: s.p.tracks[0].id,
        clip: child,
        at: BAR,
    })
    .unwrap();
    let a = s
        .apply(Command::Group {
            clips: vec![child],
            name: "Nested".into(),
        })
        .unwrap();
    let b = s
        .apply(Command::Copy {
            clip: a,
            deep: false,
            at: BAR * 3,
        })
        .unwrap();
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
    let fork = s.isolate(child).unwrap();
    for (id, frame) in [(a, 120000), (b, 360000)] {
        assert_eq!(s.p.clip(id).unwrap().locks[&format!("/{fork}")], frame)
    }
}

#[test]
fn centered_mono_levels_do_not_depend_on_other_placements() {
    let mut p = signal();
    p.tracks[0].mix.pan = 0.;
    let reference = Renderer::new(&p, 0).unwrap().next_frame().unwrap();
    assert!((reference[0] - 0.4 / std::f32::consts::SQRT_2).abs() < 1e-6);
    let mut s = Session::from_project(p);
    let first = s.p.tracks[0].clips[0].id;
    let second = s
        .apply(Command::Copy {
            clip: first,
            at: BAR,
            deep: false,
        })
        .unwrap();
    for mute in [false, true] {
        let mut c = s.p.clip(second).unwrap().clone();
        c.pan = 0.01;
        c.mute = mute;
        s.apply(Command::Adjust(c)).unwrap();
        assert_eq!(
            Renderer::new(&s.p, 0).unwrap().next_frame().unwrap(),
            reference,
            "Later pan changed the first clip"
        );
    }
    let t = s.p.tracks[0].id;
    s.transaction(|p| {
        let b = p.add_audio("Wide", Asset::pcm(vec![[0.4, 0.2]; 2048], 48000, 2)?)?;
        p.place(t, b, 2 * BAR)
    })
    .unwrap();
    assert_eq!(
        Renderer::new(&s.p, 0).unwrap().next_frame().unwrap(),
        reference
    );
}
#[test]
fn nested_track_meters_add_linked_occurrences_once_per_track() {
    let mut s = Session::from_project(signal());
    let c = s.p.tracks[0].clips[0].id;
    let a = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Main".into(),
        })
        .unwrap();
    s.apply(Command::Copy {
        clip: a,
        at: 0,
        deep: false,
    })
    .unwrap();
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.next_frame().unwrap();
    assert_eq!(r.meters.len(), s.p.tracks.len() + 1);
    let peak = r.meters.last().unwrap().peak;
    assert!(
        (peak[0] - 0.8).abs() < 1e-6 && peak[1].abs() < 1e-6,
        "Mirrored channel meter {peak:?}"
    );
}
#[test]
fn extending_a_nested_pattern_extends_parent_and_linked_instances() {
    let mut s = Session::new();
    let child = s
        .transaction(|p| {
            let b = p.add(Block::notes(
                "Line",
                "soft-keys",
                BAR,
                vec![Note::new(64, 0, PPQ)],
            ));
            let t = p.add_track(0, "Lead")?;
            p.place(t, b, 0)
        })
        .unwrap();
    let a = s
        .apply(Command::Group {
            clips: vec![child],
            name: "Hook".into(),
        })
        .unwrap();
    let outer = s
        .apply(Command::Group {
            clips: vec![a],
            name: "Verse".into(),
        })
        .unwrap();
    s.apply(Command::Copy {
        clip: child,
        deep: false,
        at: BAR,
    })
    .unwrap();
    let (_, end) = s.p.visible_ticks(s.p.clip(outer).unwrap());
    assert_eq!(end, 2 * BAR);
    assert_eq!(s.p.length(0), end);
    let b = s
        .apply(Command::Copy {
            clip: outer,
            deep: false,
            at: end,
        })
        .unwrap();
    assert_eq!(s.p.visible_ticks(s.p.clip(b).unwrap()), (2 * BAR, 4 * BAR));
    assert_eq!(s.p.uses(s.p.clip(child).unwrap().block), 4);
    assert_eq!(
        s.p.frame(s.p.length(0)),
        Renderer::new(&s.p, 0).unwrap().end
    );
    assert!(s.undo() && s.undo());
    assert_eq!(s.p.length(0), BAR);
}

#[test]
fn bar_two_change_moves_the_instrument_and_holds_the_dry_second() {
    let mut s = Session::from_project(signal());
    let musical = BAR + 2 * PPQ;
    let clip = s.p.tracks[0].clips[0].id;
    s.apply(Command::Move {
        clip,
        track: s.p.tracks[0].id,
        at: musical,
    })
    .unwrap();
    let keys = s
        .transaction(|p| {
            let b = p.add(Block::notes(
                "Keys",
                "soft-keys",
                PPQ,
                vec![Note::new(67, 0, PPQ)],
            ));
            let t = p.add_track(0, "Keys")?;
            p.place(t, b, musical)
        })
        .unwrap();
    assert_eq!(s.p.start(s.p.clip(keys).unwrap()), 180000);
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    let p = &s.p;
    assert_eq!(p.start(p.clip(keys).unwrap()), 168000);
    assert_eq!(p.start(p.clip(clip).unwrap()), 180000);
    let mut r = Renderer::new(p, 0).unwrap();
    assert_eq!(r.end, 228000);
    r.seek_forward(168000).unwrap();
    let mut keys_audible = false;
    while r.cursor < 180000 {
        r.next_frame().unwrap();
        assert_eq!(r.direct[0], [0.; 2]);
        keys_audible |= r.direct[1][0].abs() > 1e-4;
    }
    assert!(keys_audible);
    r.next_frame().unwrap();
    assert!(r.direct[0][0] > 0.39);
    r.seek_forward(227999).unwrap();
    r.next_frame().unwrap();
    assert!(r.direct[0][0] > 0.39);
}
