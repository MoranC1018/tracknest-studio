use serde_json::{json, Value};
use std::fs;
use tracknest::{commands::*, project::*, render::Renderer, storage};

fn lane(points: &[(u64, f32)], bypass: bool) -> Value {
    json!({"points":points.iter().map(|&(at,gain)|json!({"at":at,"gain":gain})).collect::<Vec<_>>(),"bypass":bypass})
}
fn volume(id: Id, curve: &Value) -> Command {
    serde_json::from_value(json!({"Volume":{"track":id,"value":curve}}))
        .expect("Track volume must be a versioned edit command")
}
fn at(p: &Project, id: Id) -> Value {
    serde_json::to_value(p.track(id).unwrap()).unwrap()["volume"].clone()
}
fn test_song(start: u64, frames: usize) -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p.add_track(0, "Accompaniment").unwrap();
    let b = p
        .add_audio(
            "Held input",
            Asset::pcm(vec![[0.5, -0.25]; frames], RATE, 2).unwrap(),
        )
        .unwrap();
    let c = p.place(id, b, start).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id, c)
}
#[test]
fn automation_is_versioned_undoable_and_not_silently_read_as_plain_mix() {
    let (mut s, id, _) = test_song(0, 64);
    let curve = lane(&[(0, 0.), (PPQ, 1.), (4 * PPQ, 0.25)], false);
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: 0,
        request: 88,
        command: volume(id, &curve),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.rev, 1);
    assert!(s
        .dispatch(
            &Request {
                request: 89,
                ..req.clone()
            },
            Grant::Edit
        )
        .is_err());
    assert_eq!(at(&s.p, id), curve);
    assert!(s.undo() && !s.dirty());
    assert!(at(&s.p, id).is_null());
    assert!(s.redo() && s.dirty());
    let root = std::env::temp_dir().join(format!("Tracknest-levels-{}", s.p.id));
    fs::create_dir(&root).unwrap();
    let path = root.join("Levels.nest");
    storage::save(&s.p, &path).unwrap();
    let copy = storage::open(&path).unwrap();
    assert_eq!(copy.tracks, s.p.tracks);
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN06");
    drop(copy);
    let bad = root.join("Wrong.nest");
    for old in [
        b"TRACKN05",
        b"TRACKN04",
        b"TRACKN03",
        b"TRACKN02",
        b"LOOPRM02",
    ] {
        bytes[..8].copy_from_slice(old);
        fs::write(&bad, &bytes).unwrap();
        assert!(storage::open(&bad).is_err());
        assert_eq!(fs::read(&bad).unwrap(), bytes);
    }
    s.apply(volume(id, &lane(&[], false))).unwrap();
    let plain = root.join("Plain.nest");
    storage::save(&s.p, &plain).unwrap();
    assert!(fs::read(&plain).unwrap().starts_with(b"TRACKN02"));
    for path in [plain, bad, path] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(root).unwrap();
}

#[test]
fn lane_validation_is_atomic_even_for_invalid_group_or_request_data() {
    let (mut s, id, _) = test_song(0, 64);
    let huge = (0..4097).map(|n| (n, 1.)).collect::<Vec<_>>();
    for invalid in [
        lane(&[(3, 0.5), (2, 0.4)], false),
        lane(&[(1, 1.), (1, 0.)], false),
        lane(&[(END + 1, 1.)], false),
        lane(&[(0, -0.1)], false),
        lane(&[(0, 4.001)], false),
        lane(&[], true),
        lane(&huge, false),
    ] {
        let mut encoded = serde_json::to_value(&s.p).unwrap();
        encoded["tracks"][0]["volume"] = invalid.clone();
        if let Ok(project) = serde_json::from_value::<Project>(encoded) {
            assert!(project.validate().is_err(), "Invalid lane accepted");
        }
        assert!(s
            .apply(Command::Batch(vec![
                Command::Name("Change".into()),
                volume(id, &invalid)
            ]))
            .is_err());
        assert_eq!(s.p.name, "Untitled");
        assert!(at(&s.p, id).is_null());
        assert!(!s.can_undo());
        assert_eq!(s.rev, 0);
    }
}

#[test]
fn interpolates_in_beats_not_seconds_and_reaches_true_zero() {
    let (mut s, id, _) = test_song(0, 220001);
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120_000,
    })
    .unwrap();
    s.apply(volume(id, &lane(&[(8 * PPQ, 0.)], false))).unwrap();
    let mut r = Renderer::new(&s.p, 0).unwrap();
    for frame in 0..220001 {
        let beat = if frame < 120000 {
            frame as f64 / 30000.
        } else {
            4. + (frame - 120000) as f64 / 24000.
        };
        let g = (1. - beat / 8.).max(0.) as f32;
        let x = r.next_frame().unwrap();
        assert!(
            (x[0] - 0.5 * g).abs() < 2e-7 && (x[1] + 0.25 * g).abs() < 2e-7,
            "{frame} {x:?} {g}"
        );
        if frame >= 216000 {
            assert_eq!(x, [0.; 2]);
        }
        assert_eq!(r.direct[0], x);
    }
    s.apply(volume(id, &lane(&[(0, 0.)], true))).unwrap();
    assert_eq!(
        Renderer::new(&s.p, 0).unwrap().next_frame().unwrap(),
        [0.5, -0.25]
    );
}

#[test]
fn grouping_rebases_the_selected_span_and_isolation_keeps_its_own_copy() {
    let (mut s, id, c) = test_song(PPQ, 60000);
    let original = lane(&[(0, 0.), (4 * PPQ, 1.)], false);
    s.apply(volume(id, &original)).unwrap();
    let raw = render(&s.p);
    let wrapper = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Answer".into(),
        })
        .unwrap();
    let group = s.p.clip(wrapper).unwrap().block;
    let child = s.p.tracks_in(group).unwrap()[0].id;
    assert_eq!(at(&s.p, id), original);
    let expected = lane(&[(0, 0.25), (2 * PPQ, 0.75)], false);
    assert_eq!(at(&s.p, child), expected);
    assert_eq!(render(&s.p), raw);
    let copy = s
        .apply(Command::Copy {
            clip: wrapper,
            at: 4 * PPQ,
            deep: false,
        })
        .unwrap();
    let independent = s.isolate(copy).unwrap();
    let fork = s.p.clip(independent).unwrap().block;
    let other = s.p.tracks_in(fork).unwrap()[0].id;
    assert_ne!(child, other);
    assert_eq!(at(&s.p, other), expected);
    s.apply(volume(child, &lane(&[(0, 0.5)], false))).unwrap();
    assert_eq!(at(&s.p, other), expected);
    let rendered = render(&s.p);
    assert_eq!(rendered[30000], [0.25, -0.125]);
    assert_eq!(rendered[120000], [0.125, -0.0625]);
    let root = s.p.owner(wrapper).unwrap().id;
    s.apply(volume(root, &original)).unwrap();
    let x = s.isolate(wrapper).unwrap();
    let t = s.p.owner(x).unwrap().id;
    assert_ne!(t, root);
    assert_eq!(
        at(&s.p, t),
        original,
        "Make Unique must keep the outer lane at its original song positions"
    );
    s.apply(volume(root, &lane(&[], false))).unwrap();
    assert_eq!(at(&s.p, t), original);
}
fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut out = vec![[0.; 2]; r.end as usize];
    r.fill(&mut out).unwrap();
    out
}
#[test]
fn fractional_tempo_points_use_the_same_rounded_frame_as_a_note() {
    let (mut s, id, _) = test_song(0, 249000);
    for (at, bpm) in [
        (0, 107321),
        (1133, 89733),
        (2921, 158601),
        (4 * PPQ, 96100),
        (5633, 131053),
    ] {
        s.apply(Command::Tempo { at, bpm }).unwrap();
    }
    let knots = [
        (1, 1.3),
        (4, 0.),
        (1468, 0.25),
        (2921, 1.5),
        (2922, 0.5),
        (5328, 0.75),
        (7601, 3.5),
    ];
    s.apply(volume(id, &lane(&knots, false))).unwrap();
    let values = render(&s.p);
    for (t, g) in knots {
        assert_eq!(
            values[s.p.frame(t) as usize],
            [0.5 * g, -0.25 * g],
            "tick {t}"
        );
    }
    // Between two explicit points the tempo boundary still has its correct
    // *musical* value. The endpoints of each section land on integer frames.
    let mut edges = vec![(0, 1.)];
    edges.extend_from_slice(&knots);
    for t in [1133, 3840, 5633] {
        let ix = knots.partition_point(|(tick, _)| *tick < t);
        let (a, x) = knots[ix - 1];
        let (b, y) = knots[ix];
        edges.push((t, x + (y - x) * (t - a) as f32 / (b - a) as f32));
    }
    edges.sort_by_key(|k| k.0);
    for w in edges.windows(2) {
        let (a, b) = (s.p.frame(w[0].0) as usize, s.p.frame(w[1].0) as usize);
        let (x, y) = (w[0].1, w[1].1);
        for (i, v) in values[a..b].iter().enumerate() {
            let g = x + (y - x) * i as f32 / (b - a) as f32;
            assert!((v[0] - 0.5 * g).abs() < 4e-7, "{} {v:?} {g}", a + i);
        }
    }
    assert_eq!(values.last().unwrap(), &[1.75, -0.875]);
}

#[test]
fn repeated_overlapping_groups_share_points_but_not_their_playback_phase() {
    let (mut s, _, c) = test_song(0, 120000);
    let x = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Rise".into(),
        })
        .unwrap();
    let def = s.p.clip(x).unwrap().block;
    let level = s.p.tracks_in(def).unwrap()[0].id;
    s.apply(Command::Copy {
        clip: x,
        deep: false,
        at: PPQ * 2,
    })
    .unwrap();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    s.apply(volume(level, &lane(&[(0, 0.), (BAR, 1.)], false)))
        .unwrap();
    let out = render(&s.p);
    // Independent positions. Both takes keep their original 120000 frames.
    for (frame, row) in out.iter().enumerate() {
        let beat = if frame < 120000 {
            frame as f64 / 30000.
        } else {
            4. + (frame - 120000) as f64 / 24000.
        };
        let a = if frame < 120000 { beat / 4. } else { 0. };
        let b = if (60000..180000).contains(&frame) {
            ((beat - 2.) / 4.).clamp(0., 1.)
        } else {
            0.
        };
        assert!((row[0] as f64 - 0.5 * (a + b)).abs() < 2e-7, "{frame}");
    }
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.seek_forward(149301).unwrap();
    assert_eq!(r.next_frame().unwrap(), out[149301]);
}

#[test]
fn volume_changes_direct_signal_send_and_meters_once_while_bounce_skips_outer_strip() {
    use tracknest::formats;
    let (mut s, id, c) = test_song(0, 60000);
    let strip = Mix {
        send: 0.5,
        db: -6.,
        ..Mix::default()
    };
    s.apply(Command::Mix {
        track: id,
        value: strip,
    })
    .unwrap();
    s.apply(Command::Master {
        db: 0.,
        return_db: 0.,
    })
    .unwrap();
    s.apply(volume(
        id,
        &lane(&[(0, 0.25), (PPQ, 0.), (2 * PPQ, 0.5)], false),
    ))
    .unwrap();
    let gain = 10f64.powf(-6. / 20.);
    let mut r = Renderer::new(&s.p, 12000).unwrap();
    let mut history = vec![0.0_f64; 12000];
    let mut high = 0.0_f64;
    for f in 0..72000 {
        let u = f as f64 / 30000.;
        let level = if f < 30000 {
            0.25 * (1. - u)
        } else if f < 60000 {
            (u - 1.) * 0.5
        } else {
            0.
        };
        let a = 0.5 * gain * level;
        let echo = history[f % 12000];
        history[f % 12000] = 0.5 * a + 0.25 * echo;
        let x = r.next_frame().unwrap();
        high = high.max(a);
        for (v, expected) in [(x, a + echo), (r.direct[0], a), (r.wet, echo)] {
            assert!(
                (v[0] as f64 - expected).abs() < 2e-7
                    && (v[1] as f64 + 0.5 * expected).abs() < 2e-7,
                "{f} {v:?} {expected}"
            );
        }
    }
    assert!((r.meters[0].peak[0] as f64 - high).abs() < 2e-7);
    let mut a = formats::bounce(&s.p, s.p.clip(c).unwrap(), 0)
        .unwrap()
        .reader()
        .unwrap();
    assert_eq!(a.get(30000).unwrap(), [0.5, -0.25]);
    let group = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Ducked".into(),
        })
        .unwrap();
    s.apply(volume(
        s.p.owner(group).unwrap().id,
        &lane(&[(0, 0.)], false),
    ))
    .unwrap();
    let b = formats::bounce(&s.p, s.p.clip(group).unwrap(), 0).unwrap();
    assert!((b.reader().unwrap().get(0).unwrap()[0] as f64 - gain * 0.125).abs() < 1e-7);
}

#[test]
fn invalid_levels_never_create_undo_history() {
    use tracknest::automation::{Point, Volume};
    let (mut s, id, _) = test_song(0, 64);
    for gain in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        let value = Volume {
            bypass: false,
            points: vec![Point { at: 0, gain }].into(),
        };
        assert!(s.apply(Command::Volume { track: id, value }).is_err());
    }
    assert!(!s.can_undo());
    assert_eq!(s.rev, 0);
}
