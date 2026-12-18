//! Rehearse edits without ever opening a device. Compare native samples to an
//! independent in-memory copy, including changes after project reopen.
use std::{fs, sync::atomic::AtomicBool};
use tracknest::{
    commands::*,
    project::*,
    render::Renderer,
    repair::{Action, Plan},
    storage,
};
fn fixture(data: Vec<[f32; 2]>, ch: u16) -> (Session, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p
        .add_audio("Take", Asset::pcm(data, RATE, ch).unwrap())
        .unwrap();
    let track = p.add_track(0, "Take").unwrap();
    p.place(track, id, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id)
}
fn signal(n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|j| {
            [
                ((j % 103) as f32 - 30.) / 128.,
                ((j % 47) as f32 - 32.) / 128.,
            ]
        })
        .collect()
}
fn get(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut v = vec![[0.; 2]; r.end as usize];
    r.fill(&mut v).unwrap();
    v
}
fn edit(s: &mut Session, id: Id, side: Option<usize>, a: u64, b: u64, what: Action) -> Result<Id> {
    let ready = Plan::new(s, id, side, a..b, what)?.run(&AtomicBool::new(false))?;
    let change = ready.command(s)?;
    s.apply(change)
}
fn close(a: &[[f32; 2]], b: &[[f32; 2]]) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        for side in 0..2 {
            assert!((x[side] - y[side]).abs() < 2e-6, "frame {i} {x:?} {y:?}")
        }
    }
}
#[test]
fn many_overlapping_reversals_match_a_destructive_reference_then_unwind() {
    let mut expected = signal(513);
    let (mut s, id) = fixture(expected.clone(), 2);
    let original = s.p.blocks[&id].clone();
    let mut list = vec![];
    for n in 1..=54 {
        let a = (n * 73) % 402;
        let b = a + 2 + (n * 17) % (511 - a);
        let side = [None, Some(0), Some(1)][n % 3];
        list.push((side, a, b));
        edit(&mut s, id, side, a as u64, b as u64, Action::Reverse).unwrap();
        for k in 0..(b - a) / 2 {
            let i = a + k;
            let j = b - 1 - k;
            for ch in 0..2 {
                if side.is_none_or(|v| v == ch) {
                    let t = expected[i][ch];
                    expected[i][ch] = expected[j][ch];
                    expected[j][ch] = t;
                }
            }
        }
        assert!(get(&s.p) == expected, "Incorrect reversal {n}");
    }
    while let Some((side, a, b)) = list.pop() {
        edit(&mut s, id, side, a as u64, b as u64, Action::Reverse).unwrap();
    }
    assert!(get(&s.p) == signal(513));
    assert_eq!(s.p.blocks[&id], original, "Reversing twice must be neutral");
}

#[test]
fn phase_safe_peak_and_dc_are_measured_per_selected_native_input() {
    let mut x = signal(512);
    for row in &mut x[50..350] {
        row[1] = row[0] * (-0.25) + 0.125
    }
    let (mut s, id) = fixture(x.clone(), 2);
    edit(&mut s, id, None, 50, 350, Action::RemoveDc).unwrap();
    for side in 0..2 {
        let mean = x[50..350].iter().map(|v| v[side] as f64).sum::<f64>() / 300.;
        for row in &mut x[50..350] {
            row[side] -= mean as f32;
        }
    }
    close(&get(&s.p), &x);
    let peak = x[50..350]
        .iter()
        .flatten()
        .map(|v| v.abs())
        .fold(0f32, f32::max);
    let scale = 10f32.powf(-3. / 20.) / peak;
    for v in x[50..350].iter_mut().flatten() {
        *v *= scale;
    }
    edit(&mut s, id, None, 50, 350, Action::Normalize(-3.)).unwrap();
    close(&get(&s.p), &x);
    edit(&mut s, id, Some(1), 68, 450, Action::Reverse).unwrap();
    let y = x.clone();
    for i in 68..450 {
        x[i][1] = y[449 + 68 - i][1]
    }
    close(&get(&s.p), &x);
    assert!(s.undo());
    close(&get(&s.p), &y);
    assert!(s.redo());
    close(&get(&s.p), &x);
    edit(&mut s, id, Some(0), 0, 512, Action::ResetInput).unwrap();
    for (row, v) in x.iter_mut().zip(signal(512)) {
        row[0] = v[0];
    }
    close(&get(&s.p), &x);
}

#[test]
fn prepare_rejects_bad_selections_silence_cancellation_and_stale_results() {
    let (mut s, id) = fixture(vec![[0.; 2]; 400], 1);
    let original = s.p.blocks[&id].clone();
    for (side, a, b, job) in [
        (Some(1), 0, 400, Action::Reverse),
        (Some(2), 0, 400, Action::Reverse),
        (None, 0, 401, Action::Reverse),
        (None, 10, 10, Action::Reverse),
        (None, 2, 3, Action::Reverse),
        (None, 0, 400, Action::Normalize(1.)),
        (None, 0, 400, Action::Normalize(f32::NAN)),
        (None, 0, 400, Action::Normalize(-1.)),
        (None, 0, 400, Action::ResetInput),
    ] {
        assert!(edit(&mut s, id, side, a, b, job).is_err());
    }
    assert!(Plan::new(&s, id, None, 0..400, Action::RemoveDc)
        .unwrap()
        .run(&AtomicBool::new(true))
        .is_err());
    let ready = Plan::new(&s, id, None, 0..400, Action::Reverse)
        .unwrap()
        .run(&AtomicBool::new(false))
        .unwrap();
    assert_eq!(s.rev, 0);
    s.apply(Command::Name("New take".into())).unwrap();
    assert!(s.undo());
    assert!(
        ready.command(&s).is_err(),
        "Reject late work even if the user undid a change"
    );
    assert_eq!(s.p.blocks[&id], original);
}

#[test]
fn opposite_sides_of_a_paged_source_reopen_with_one_hash_and_stable_identity() {
    let n = 98_324;
    let mut x = signal(n);
    let (mut s, id) = fixture(x.clone(), 2);
    let hash = s.p.blocks[&id].source().unwrap().to_string();
    edit(&mut s, id, Some(0), 1, n as u64 - 1, Action::Reverse).unwrap();
    for (i, row) in x.iter_mut().enumerate().take(n - 1).skip(1) {
        row[0] = signal_value(n - 1 - i)
    }
    fn signal_value(i: usize) -> f32 {
        ((i % 103) as f32 - 30.) / 128.
    }
    let root = std::env::temp_dir().join(format!("Tracknest-side-{}", s.p.id));
    fs::create_dir(&root).unwrap();
    let path = root.join("Take.nest");
    storage::save(&s.p, &path).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN05");
    let p = storage::open(&path).unwrap();
    assert_eq!(p.media.len(), 1);
    assert!(matches!(p.media[&hash].data, Content::Indexed { .. }));
    assert_eq!(p.media[&hash].hash().unwrap(), hash);
    assert_eq!(s.p.blocks, p.blocks);
    assert!(get(&p) == x);
    let bad = root.join("Wrong version.nest");
    for wrong in [b"TRACKN04", b"TRACKN03", b"TRACKN02", b"LOOPRM02"] {
        bytes[..8].copy_from_slice(wrong);
        fs::write(&bad, &bytes).unwrap();
        assert!(storage::open(&bad).is_err());
        assert_eq!(fs::read(&bad).unwrap(), bytes);
    }
    drop(p);
    for file in [path, bad] {
        fs::remove_file(file).unwrap()
    }
    fs::remove_dir(root).unwrap();
}

#[test]
fn a_reverse_precedes_fades_and_shared_versus_independent_content_survives_recovery() {
    use tracknest::channels::{Action as Channel, Point, Span};
    let data = signal(150);
    let (mut s, id) = fixture(data.clone(), 2);
    let orig = s.p.tracks[0].clips[0].id;
    let mut block = s.p.blocks[&id].clone();
    let lane = &mut block.route_mut().unwrap().inputs[0];
    lane.curve = vec![Point {
        frame: 12,
        gain: 0.5,
    }];
    lane.set(Span {
        from: 13,
        to: 15,
        gain: [0., 0.],
    });
    s.apply(Command::Edit(block)).unwrap();
    let link = s
        .apply(Command::Copy {
            clip: orig,
            deep: false,
            at: BAR,
        })
        .unwrap();
    let copy = s
        .apply(Command::Copy {
            clip: orig,
            deep: true,
            at: BAR * 2,
        })
        .unwrap();
    let fork = s.p.clip(copy).unwrap().block;
    // v4 definition is visited before the repaired one. The file must still be v5.
    edit(&mut s, fork, Some(0), 10, 50, Action::Reverse).unwrap();
    assert_eq!(s.p.clip(link).unwrap().block, id);
    assert_ne!(s.p.blocks[&id].route(), s.p.blocks[&fork].route());
    let heard = get(&s.p);
    assert_eq!(heard[12][0], data[12][0] * 0.5);
    assert_eq!(heard[s.p.frame(BAR) as usize + 12], heard[12]);
    assert_eq!(
        heard[s.p.frame(2 * BAR) as usize + 12],
        [data[47][0] * 0.5, data[12][1]]
    );
    assert_eq!(heard[s.p.frame(2 * BAR) as usize + 14][0], 0.);
    let left = s
        .apply(Command::Channels {
            block: fork,
            action: Channel::Split,
        })
        .unwrap();
    let right =
        s.p.blocks
            .keys()
            .copied()
            .find(|&b| s.p.blocks[&left].can_join(&s.p.blocks[&b]))
            .unwrap();
    let joined = s
        .apply(Command::Channels {
            block: left,
            action: Channel::Join(right),
        })
        .unwrap();
    assert_eq!(s.p.blocks[&fork].route(), s.p.blocks[&joined].route());
    let root = std::env::temp_dir().join(format!("Tracknest-source-map-{}", s.p.id));
    fs::create_dir(&root).unwrap();
    let path = root.join("Parts.nest");
    storage::save(&s.p, &path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"TRACKN05"));
    let mut loaded = Session::from_project(storage::open(&path).unwrap());
    assert_eq!(loaded.p.media.len(), 1);
    assert_eq!(get(&loaded.p), heard);
    let auto = storage::autosave_path(&path);
    edit(&mut loaded, id, Some(1), 0, 100, Action::Reverse).unwrap();
    storage::save(&loaded.p, &auto).unwrap();
    let recovered = storage::open(&auto).unwrap();
    assert_eq!(recovered.blocks[&fork], s.p.blocks[&fork]);
    assert_eq!(recovered.clip(link).unwrap().block, id);
    assert_eq!(recovered.blocks[&id], loaded.p.blocks[&id]);
    assert_eq!(get(&storage::open(&path).unwrap()), heard);
    drop(loaded);
    drop(recovered);
    for file in [auto, path] {
        fs::remove_file(file).unwrap()
    }
    fs::remove_dir(root).unwrap();
}

#[test]
fn repair_validation_rejects_truncated_duplicated_overlapping_or_foreign_samples() {
    use serde_json::json;
    let (mut s, id) = fixture(signal(32), 2);
    let seg = |from: u64, to: u64, first: u64| json!({"from":from,"to":to,"first":first,"backwards":true,"gain":1.,"bias":0.});
    for parts in [
        vec![seg(2, 8, 3)],
        vec![seg(2, 8, u64::MAX)],
        vec![seg(0, 8, 7), seg(7, 9, 8)],
        vec![seg(2, 8, 12)],
        vec![seg(0, 33, 32)],
        vec![seg(10, 10, 10)],
        vec![seg(1, u64::MAX, 7)],
        vec![json!({"from":0,"to":32,"first":31,"backwards":true,"gain":1e12,"bias":0.})],
    ] {
        let mut block = serde_json::to_value(&s.p.blocks[&id]).unwrap();
        block["kind"]["channels"] = json!({"inputs":[{"repairs":parts},{}]});
        if let Ok(v) = serde_json::from_value::<Block>(block) {
            assert!(s.apply(Command::Edit(v)).is_err());
        }
        assert_eq!(s.rev, 0);
        assert!(!s.can_undo());
    }
}

#[test]
fn mono_reverse_moves_the_transcribed_pitches_without_changing_the_take() {
    let data = (0..2 * RATE)
        .map(|i| {
            let f = if i < RATE { 220. } else { 329.62756 };
            let x = 0.4 * (std::f32::consts::TAU * f * ((i % RATE) as f32 / RATE as f32)).sin();
            [x; 2]
        })
        .collect();
    let (mut s, id) = fixture(data, 1);
    let hash = s.p.blocks[&id].source().unwrap().to_owned();
    let melody = |s: &Session| {
        let pattern = tracknest::capture::analyse_block(
            &s.p,
            id,
            0,
            "classic-keys",
            0,
            &AtomicBool::new(false),
        )
        .unwrap();
        pattern
            .notes_ref()
            .iter()
            .map(|n| n.key)
            .collect::<Vec<_>>()
    };
    let before = melody(&s);
    assert_eq!(before.first(), Some(&57));
    assert_eq!(before.last(), Some(&64));
    edit(&mut s, id, None, 0, 2 * RATE as u64, Action::Reverse).unwrap();
    let after = melody(&s);
    assert_eq!(after.first(), Some(&64));
    assert_eq!(after.last(), Some(&57));
    assert_eq!(s.p.media[&hash].hash().unwrap(), hash);
}
