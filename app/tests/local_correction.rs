//! One recorded note, then one late phrase. The other channel is an independent timing witness.
use std::{f64::consts::TAU, fs, ops::Range, path::Path, sync::atomic::AtomicBool};
use tracknest::{
    commands::*,
    correction::{Plan, Settings},
    formats::{self, Output},
    project::*,
    render::Renderer,
    storage,
};
#[path = "../src/scratch.rs"]
mod scratch;

const MIDDLE: Range<u64> = 18000..50000;
const PHRASE: Range<u64> = 70000..94000;
fn line() -> (Session, Id, Id) {
    let mut phase = 0.;
    let data = (0..100000)
        .map(|i| {
            let t = (i as f64 - 18000.) / 48000.;
            let cents = 23. * (TAU * 5. * t).sin() - 110. * (1. - t / 0.16).clamp(0., 1.);
            let f = match i {
                2000..16000 => 196.,
                18000..50000 => 246.94 * 2f64.powf(cents / 1200.),
                52000..68000 => 293.665,
                73500..90600 => 330.,
                _ => 0.,
            };
            phase += TAU * f / 48000.;
            let x = if f == 0. {
                0.
            } else {
                0.23 * phase.sin() + 0.03 * (3. * phase).sin()
            };
            [
                x as f32,
                (0.26 * (i as f64 * TAU * 359. / 48000.).sin()) as f32,
            ]
        })
        .collect();
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p
        .add_audio("Line", Asset::pcm(data, RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Vocal").unwrap();
    p.tracks[0].mix.db = 0.;
    let clip = p.place(t, id, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id, clip)
}
fn fix(s: &mut Session, id: Id, range: Range<u64>, cents: i16, frames: i32) -> Result<Id> {
    let cmd = Plan::new(s, id, Some(0), range, Settings { cents, frames })?
        .run(&AtomicBool::new(false))?
        .command(s)?;
    s.apply(cmd)
}
fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut output = vec![[0.; 2]; r.end as usize];
    for chunk in output.chunks_mut(119) {
        r.fill(chunk).unwrap()
    }
    output
}
fn frequency(samples: &[[f32; 2]], a: usize, b: usize) -> f64 {
    let crossings: Vec<_> = (a + 1..b)
        .filter_map(|i| {
            let x = f64::from(samples[i - 1][0]);
            let y = f64::from(samples[i][0]);
            (x < 0. && y >= 0.).then(|| i as f64 - y / (y - x))
        })
        .collect();
    assert!(crossings.len() >= 5);
    (crossings.len() - 1) as f64 * 48000. / (crossings.last().unwrap() - crossings[0])
}
fn wave(path: &Path) -> Vec<f32> {
    let r = hound::WavReader::open(path).unwrap();
    assert_eq!((r.spec().channels, r.spec().sample_rate), (2, 48000));
    r.into_samples::<f32>().map(|x| x.unwrap()).collect()
}
#[test]
fn one_note_preserves_slide_vibrato_neighbors_and_another_input() {
    let (mut s, id, _) = line();
    let original = render(&s.p);
    let source = s.p.blocks[&id].source().unwrap().to_owned();
    fix(&mut s, id, MIDDLE, 50, 0).unwrap();
    let tuned = render(&s.p);
    assert_eq!(original.len(), tuned.len());
    for (i, (dry, wet)) in original.iter().zip(&tuned).enumerate() {
        assert_eq!(dry[1], wet[1], "right input at {i}");
        if !MIDDLE.contains(&(i as u64)) {
            assert_eq!(dry, wet, "neighbor at {i}");
        }
    }
    for i in [19300, 22000, 28000, 30400, 34600, 39900, 44500] {
        let offset =
            1200. * (frequency(&tuned, i, i + 2200) / frequency(&original, i, i + 2200)).log2();
        assert!(
            (offset - 50.).abs() < 12.,
            "offset during motion at {i} was {offset}"
        );
    }
    assert_eq!(original[18000], tuned[18000]);
    assert!((original[49999][0] - tuned[49999][0]).abs() < 0.001);
    assert!(s.undo() && render(&s.p) == original);
    assert!(s.redo() && render(&s.p) == tuned);
    fix(&mut s, id, MIDDLE, 0, 0).unwrap();
    assert!(render(&s.p) == original);
    assert!(s.p.blocks[&id].route().unwrap().neutral());
    assert_eq!(s.p.media.len(), 1);
    assert_eq!(s.p.media[&source].hash().unwrap(), source);
}
#[test]
fn early_and_late_phrases_move_by_exact_frames_inside_quiet_gaps() {
    let (mut s, id, _) = line();
    let dry = render(&s.p);
    for n in [1, -1, 1200, -1737, 2800] {
        fix(&mut s, id, PHRASE, 0, n).unwrap();
        let after = render(&s.p);
        for (i, (a, b)) in dry.iter().zip(&after).enumerate() {
            let v = if PHRASE.contains(&(i as u64)) {
                // The preceding note is deliberately closer than this nudge.
                // It must never be pulled into the selected phrase's quiet edge.
                let source = (i as i32 - n) as u64;
                if PHRASE.contains(&source) {
                    dry[source as usize][0]
                } else {
                    0.
                }
            } else {
                a[0]
            };
            assert_eq!(*b, [v, a[1]], "position {i}, nudge {n}")
        }
    }
    assert!(fix(&mut s, id, PHRASE, 0, 3500).is_err());
    fix(&mut s, id, PHRASE, 0, 0).unwrap();
    assert!(render(&s.p) == dry);
}
#[test]
fn format_sixteen_preserves_editable_audio_and_exact_export_after_portable_save_as() {
    let (mut s, id, clip) = line();
    let dir = scratch::dir("vocal");
    let prior = dir.join("Dry.nest");
    storage::save(&s.p, &prior).unwrap();
    let original = fs::read(&prior).unwrap();
    s = Session::from_project(storage::open(&prior).unwrap());
    fix(&mut s, id, MIDDLE, -35, 0).unwrap();
    fix(&mut s, id, PHRASE, 0, -960).unwrap();
    let tuned = render(&s.p);
    assert_eq!(storage::required_version(&s.p), 16);
    assert!(storage::save(&s.p, &prior).is_err());
    let path = dir.join("Edited.nest");
    storage::save(&s.p, &path).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN16");
    assert!(bytes.len() < original.len() + 4096);
    bytes[..8].copy_from_slice(b"TRACKN15");
    let bad = dir.join("Wrong.nest");
    fs::write(&bad, &bytes).unwrap();
    assert!(storage::open(&bad).unwrap_err().contains("header"));
    assert!(fs::read(&bad).unwrap() == bytes);
    let sub = dir.join("Elsewhere");
    fs::create_dir(&sub).unwrap();
    let moved = sub.join("New.nest");
    fs::rename(path, &moved).unwrap();
    let again = storage::open(&moved).unwrap();
    assert_eq!(again.media.len(), 1);
    assert_eq!(again.blocks, s.p.blocks);
    assert_eq!(again.start(again.clip(clip).unwrap()), 0);
    assert!(render(&again) == tuned);
    let master = dir.join("Master.wav");
    let stems = dir.join("Stems");
    let stop = AtomicBool::new(false);
    formats::export(&again, &master, Output::Float, 0, &stop).unwrap();
    formats::export(&again, &stems, Output::Stems, 0, &stop).unwrap();
    let stem = fs::read_dir(stems)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("track-")
        })
        .unwrap();
    assert!(wave(&master) == tuned.as_flattened());
    assert!(wave(&stem) == tuned.as_flattened());
    assert!(fs::read(&prior).unwrap() == original);
}
#[test]
fn reject_unsafe_edges_overlap_stale_and_cancel_without_changes() {
    let (mut s, id, _) = line();
    assert!(fix(&mut s, id, 19000..19073, -50, 0).is_err());
    assert!(fix(&mut s, id, MIDDLE, 0, 480).is_err());
    assert!(fix(&mut s, id, 0..100001, -30, 0).is_err());
    assert!(fix(&mut s, id, PHRASE, 0, i32::MIN).is_err());
    assert!(fix(&mut s, id, PHRASE, i16::MAX, 0).is_err());
    assert!(!s.dirty() && !s.can_undo());
    let plan = || {
        Plan::new(
            &s,
            id,
            None,
            MIDDLE,
            Settings {
                cents: 25,
                frames: 0,
            },
        )
        .unwrap()
    };
    assert!(plan().run(&AtomicBool::new(true)).is_err());
    let stale = plan().run(&AtomicBool::new(false)).unwrap();
    fix(&mut s, id, MIDDLE, 30, 0).unwrap();
    let rev = s.rev;
    assert!(stale.command(&s).is_err());
    assert!(fix(&mut s, id, 29000..51000, 25, 0).is_err());
    assert_eq!(s.rev, rev);
}
#[test]
fn linked_and_deep_copies_retain_their_own_corrections_after_reopen() {
    let (mut s, id, clip) = line();
    let linked = s
        .apply(Command::Copy {
            clip,
            deep: false,
            at: BAR * 2,
        })
        .unwrap();
    fix(&mut s, id, MIDDLE, 35, 0).unwrap();
    let separate = s
        .apply(Command::Copy {
            clip: linked,
            deep: true,
            at: BAR * 4,
        })
        .unwrap();
    let fork = s.p.clip(separate).unwrap().block;
    assert_ne!(id, fork);
    let prior = s.p.blocks[&id].route().unwrap().clone();
    assert_eq!(s.p.blocks[&fork].route().unwrap(), &prior);
    fix(&mut s, id, MIDDLE, -30, 0).unwrap();
    let root = scratch::dir("linked-vocal");
    let path = root.join("Copies.nest");
    storage::save(&s.p, &path).unwrap();
    let p = storage::open(&path).unwrap();
    assert_eq!(p.clip(linked).unwrap().block, id);
    assert_eq!(p.blocks[&fork].route().unwrap(), &prior);
    assert_ne!(p.blocks[&id].route().unwrap(), &prior);
    assert_eq!(p.media.len(), 1);
}

#[test]
fn a_stereo_pair_keeps_phase_and_rejects_malformed_corrections() {
    let mut p = Project::new();
    let data = (0..50000)
        .map(|i| {
            let x = if (2700..47000).contains(&i) {
                0.25 * (i as f64 * TAU * 217. / 44100.).sin() as f32
            } else {
                0.
            };
            [x, -x]
        })
        .collect();
    let block = p
        .add_audio("Sides", Asset::pcm(data, 44100, 2).unwrap())
        .unwrap();
    let track = p.add_track(0, "Both").unwrap();
    p.place(track, block, 0).unwrap();
    p.refresh_locks(&Project::new());
    let mut s = Session::from_project(p);
    let all = 0..50000;
    let settings = Settings {
        cents: -32,
        frames: 533,
    };
    let cmd = Plan::new(&s, block, None, all.clone(), settings)
        .unwrap()
        .run(&AtomicBool::new(false))
        .unwrap()
        .command(&s)
        .unwrap();
    s.apply(cmd).unwrap();
    let pair = render(&s.p);
    assert!(pair.iter().all(|v| v[0] == -v[1]));
    assert!(pair.iter().any(|v| v[0] > 0.05));
    let json = serde_json::to_value(&s.p).unwrap();
    for (name, bad) in [
        ("from", serde_json::json!(51_000)),
        ("to", serde_json::json!(49_990_000)),
        ("frames", serde_json::json!(i32::MIN)),
        ("map", serde_json::json!({})),
        ("foreign", serde_json::json!(true)),
    ] {
        let mut modified = json.clone();
        let edit = &mut modified["blocks"][block.to_string()]["kind"]["channels"]["inputs"][0]
            ["corrections"][0];
        assert!(edit.is_object());
        edit[name] = bad;
        if let Ok(value) = serde_json::from_value::<Project>(modified) {
            assert!(value.validate().is_err(), "accepted {name}");
        }
    }
    let mut substituted = json.clone();
    substituted["blocks"][block.to_string()]["kind"]["channels"]["inputs"][0]["corrections"][0]
        ["map"]["source"] = serde_json::json!("wrong");
    assert!(serde_json::from_value::<Project>(substituted)
        .unwrap()
        .validate()
        .is_err());
    let root = scratch::dir("stereo-note");
    let path = root.join("Sides.nest");
    storage::save(&s.p, &path).unwrap();
    assert!(render(&storage::open(&path).unwrap()) == pair);
    let revision = s.rev;
    let reverse =
        tracknest::repair::Plan::new(&s, block, None, all, tracknest::repair::Action::Reverse)
            .unwrap();
    assert!(reverse.run(&AtomicBool::new(false)).is_err());
    assert_eq!(s.rev, revision);
}
