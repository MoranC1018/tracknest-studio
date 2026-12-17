use tracknest::{
    commands::{Command, Session},
    project::*,
    punch::{Lead, Punch},
    storage,
};

fn song() -> Session {
    let mut s = Session::new();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120_000,
    })
    .unwrap();
    s
}

fn voice(s: &mut Session) -> Id {
    let audio = Asset::mono(vec![0.125; 96000], 48000).unwrap();
    let block = s.transaction(|p| p.add_audio("Voice", audio)).unwrap();
    s.apply(Command::PlaceAudio {
        block,
        frame: 96_003,
        trim: 0,
    })
    .unwrap()
}

fn reading(p: &Project, clip: Id) -> &Asset {
    &p.media[p.blocks[&p.clip(clip).unwrap().block].source().unwrap()]
}

#[test]
fn tempo_changes_and_sub_tick_placement_determine_the_punch_and_guide_range() {
    let mut s = song();
    let mut request = Punch::at(&s.p, PPQ * 2, 1).unwrap();
    assert_eq!((request.from, request.to), (60_000, 168_000));
    request.passes = 3;
    let plan = request.prepare(&s).unwrap();
    assert_eq!((plan.lead(), plan.duration()), (120_000, 324_000));
    let clip = voice(&mut s);
    let mut over = Punch::over(&s.p, clip).unwrap();
    assert_eq!(
        (over.from, over.to, over.main),
        (96_003, 192_003, Some(clip))
    );
    over.lead = Lead::Backing;
    over.from = 168_003;
    let plan = over.prepare(&s).unwrap();
    // Bar one beats 3–4 at 96 BPM, then beats 1–2 at 120 BPM.
    assert_eq!(plan.lead(), 108_000);
    assert_eq!(plan.duration(), 24_000);
    over.from = 96_003;
    assert_eq!(over.prepare(&s).unwrap().lead(), 96_003);
}

#[test]
fn every_boundary_is_rounded_from_the_same_input_clock_including_the_cue() {
    let mut s = song();
    s.apply(Command::Tempo {
        at: 0,
        bpm: 117_811,
    })
    .unwrap();
    let mut req = Punch::at(&s.p, 0, 1).unwrap();
    req.to = 51_013;
    req.passes = 8;
    let plan = req.prepare(&s).unwrap();
    for hz in [8000, 11025, 44100, 48000, 88200, 96000, 192000] {
        let expected = |n: u64| (n as f64 * hz as f64 / 48000.).round() as usize;
        let cuts = plan.boundaries(hz).unwrap();
        assert_eq!(cuts.len(), 9);
        for (i, &cut) in cuts.iter().enumerate() {
            assert_eq!(
                cut + expected(plan.lead()),
                expected(plan.lead() + i as u64 * req.to)
            );
        }
    }
    let cuts = plan.boundaries(44100).unwrap();
    assert_ne!(cuts[8], 8 * cuts[1]);
    assert!(plan.boundaries(0).is_err());
}

#[test]
fn partial_stereo_runs_keep_every_dry_frame_in_order_on_exact_song_anchors() {
    let mut s = song();
    let clip = voice(&mut s);
    let before = s.p.clip(clip).unwrap().clone();
    let mut req = Punch::over(&s.p, clip).unwrap();
    req.from += 715;
    req.to = req.from + 31_017;
    req.passes = 4;
    let plan = req.prepare(&s).unwrap();
    let cuts = plan.boundaries(44100).unwrap();
    let n = cuts[2] + 1307;
    let source: Vec<_> = (0..n)
        .map(|i| [i as f32 / n as f32, -0.0625 - i as f32 / (2 * n) as f32])
        .collect();
    let input = Asset::pcm(source.clone(), 44100, 2).unwrap();
    let file_hash = input.hash().unwrap();
    let rev = s.rev;
    let clips = plan.accept(&mut s, &input).unwrap();
    assert_eq!(clips.len(), 3);
    assert_eq!(s.rev, rev + 1);
    assert_eq!(s.p.tracks.len(), 4);
    assert_eq!(s.p.clip(clip), Some(&before));
    assert_eq!(input.hash().unwrap(), file_hash);
    for (i, &id) in clips.iter().enumerate() {
        let c = s.p.clip(id).unwrap();
        assert_eq!(s.p.start(c), req.from);
        assert!(c.mute);
        let media = reading(&s.p, id);
        let until = cuts[i + 1].min(n);
        assert_eq!(
            (media.channels, media.rate, media.frames),
            (2, 44100, (until - cuts[i]) as u64)
        );
        let mut reader = media.reader().unwrap();
        for (j, sample) in source[cuts[i]..until].iter().enumerate() {
            assert_eq!(reader.get(j as u64).unwrap(), *sample);
        }
    }
    let v: Vec<_> = clips
        .iter()
        .map(|id| s.p.clip(*id).unwrap().clone())
        .collect();
    assert!(s.undo());
    assert_eq!((s.p.tracks.len(), s.p.media.len()), (1, 1));
    assert!(s.redo());
    s.apply(Command::Tempo { at: 0, bpm: 84_000 }).unwrap();
    let path = std::env::temp_dir().join(format!("Tracknest-{}-punch.nest", s.p.id));
    storage::save(&s.p, &path).unwrap();
    let opened = storage::open(&path).unwrap();
    for c in v {
        assert_eq!(opened.clip(c.id), Some(&c));
        assert_eq!(opened.start(&c), req.from);
        assert_eq!(
            reading(&opened, c.id).hash().unwrap(),
            reading(&s.p, c.id).hash().unwrap()
        );
    }
    drop(opened);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn fresh_passes_stack_once_and_identical_sources_deduplicate_without_sharing_edits() {
    let mut s = song();
    let mut req = Punch::at(&s.p, 0, 1).unwrap();
    req.passes = 3;
    req.to = 4800;
    let plan = req.prepare(&s).unwrap();
    let input = Asset::mono(vec![0.25; 14400], 48000).unwrap();
    let clips = plan.accept(&mut s, &input).unwrap();
    assert_eq!(s.p.media.len(), 1);
    assert_eq!(s.p.blocks.len(), 3);
    assert_eq!(clips.len(), 3);
    for (i, &id) in clips.iter().enumerate() {
        let clip = s.p.clip(id).unwrap();
        assert_eq!(clip.mute, i != 0);
        assert_eq!(s.p.start(clip), 0);
        assert_eq!(reading(&s.p, id).frames, 4800);
    }
    assert!(plan.accept(&mut s, &input).is_err());
    assert!(s.undo());
    assert!(s.p.blocks.is_empty());
}

#[test]
fn a_single_high_rate_sample_in_the_last_pass_is_never_silently_dropped() {
    let mut s = song();
    let mut req = Punch::at(&s.p, 0, 1).unwrap();
    req.passes = 2;
    req.to = 400;
    let plan = req.prepare(&s).unwrap();
    let input = Asset::mono(vec![0.125; 1601], 192000).unwrap();
    let clips = plan.accept(&mut s, &input).unwrap();
    assert_eq!(clips.len(), 2);
    assert_eq!(reading(&s.p, clips[1]).frames, 1);
    assert_eq!(
        s.p.blocks[&s.p.clip(clips[1]).unwrap().block].audio_frames(&s.p),
        Some(1)
    );
    s.p.validate().unwrap();
}

#[test]
fn stop_on_a_seam_creates_no_empty_lane_and_short_first_pass_is_playable() {
    for (length, count) in [(15, 1), (4800, 1), (9600, 2), (9601, 3)] {
        let mut s = song();
        let mut req = Punch::at(&s.p, 0, 1).unwrap();
        req.passes = 3;
        req.to = 4800;
        let plan = req.prepare(&s).unwrap();
        let input = Asset::mono(vec![0.5; length], 48000).unwrap();
        assert_eq!(plan.accept(&mut s, &input).unwrap().len(), count);
        assert!(!s.p.tracks[0].clips[0].mute);
    }
}

#[test]
fn invalid_or_stale_requests_cannot_create_tracks_or_material() {
    let mut s = song();
    let base = Punch::at(&s.p, 0, 1).unwrap();
    for req in [
        Punch { passes: 0, ..base },
        Punch { passes: 9, ..base },
        Punch {
            from: base.to,
            ..base
        },
        Punch {
            from: u64::MAX,
            ..base
        },
        Punch {
            to: u64::MAX,
            ..base
        },
        Punch {
            to: 48_000 * 15 + 1,
            passes: 8,
            ..base
        },
        Punch {
            main: Some(404),
            ..base
        },
        Punch {
            lead: Lead::Backing,
            ..base
        },
    ] {
        assert!(req.prepare(&s).is_err());
    }
    assert!(Punch::at(&s.p, END, 1).is_err());
    assert!(Punch::at(&s.p, u64::MAX, 1).is_err());
    assert!(Punch::at(&s.p, 0, u64::MAX).is_err());
    assert!(Punch {
        to: 48_000 * 15,
        passes: 8,
        ..base
    }
    .prepare(&s)
    .is_ok());
    let full = base.prepare(&s).unwrap();
    let big = Asset::mono(vec![0.1; 120_001], 48000).unwrap();
    let changed = s.rev;
    assert!(full.accept(&mut s, &big).is_err());
    assert_eq!(s.rev, changed);
    assert!(s.p.media.is_empty());
    let clip = voice(&mut s);
    let req = Punch::over(&s.p, clip).unwrap();
    assert!(Punch {
        from: req.from - 1,
        ..req
    }
    .prepare(&s)
    .is_err());
    assert!(Punch {
        to: req.to + 1,
        ..req
    }
    .prepare(&s)
    .is_err());
    let plan = req.prepare(&s).unwrap();
    s.apply(Command::Delete(clip)).unwrap();
    assert!(s.undo());
    assert!(plan
        .accept(&mut s, &Asset::mono(vec![0.; 120], 48000).unwrap())
        .is_err());
    let other = song();
    let plan = Punch::at(&other.p, 0, 1).unwrap().prepare(&other).unwrap();
    let mut fresh = song();
    assert!(plan
        .accept(&mut fresh, &Asset::mono(vec![0.; 100], 48000).unwrap())
        .is_err());
    for _ in 0..255 {
        s.p.add_track(0, "T").unwrap();
    }
    assert!(req.prepare(&s).is_err());
    s.p.tracks.truncate(1);
    s.p.next = u64::MAX / 2 - 2;
    assert!(req.prepare(&s).is_err());
}
