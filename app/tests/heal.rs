//! Compare edits with separately generated clean samples, before and after
//! re-opening. No device or external media is used here.
use std::{f64::consts::TAU, fs, ops::Range, sync::atomic::AtomicBool};
use tracknest::{
    commands::*,
    project::*,
    render::Renderer,
    repair::{Action, Plan},
    storage,
};

fn take(data: Vec<[f32; 2]>, rate: u32) -> (Session, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p
        .add_audio("Stereo voice", Asset::pcm(data, rate, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Take").unwrap();
    p.place(t, id, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id)
}
fn clean(i: usize, rate: u32, hz: f64) -> [f32; 2] {
    let t = i as f64 / rate as f64;
    let x = (0.32 * (TAU * hz * t).sin()
        + 0.067 * (TAU * 2. * hz * t + 0.3).cos()
        + 0.023 * (TAU * 4. * hz * t).sin()) as f32;
    let y = (0.25 * (TAU * 380. * t + 0.4).sin()) as f32;
    [x, y]
}
fn read(s: &Session, id: Id) -> Vec<[f32; 2]> {
    let b = &s.p.blocks[&id];
    let a = &s.p.media[b.source().unwrap()];
    let route = b.route().unwrap();
    let mut reader = a.reader().unwrap();
    (0..a.frames)
        .map(|i| route.repaired_sample(&mut reader, i).unwrap())
        .collect()
}
fn apply(
    s: &mut Session,
    id: Id,
    side: Option<usize>,
    range: Range<u64>,
    what: Action,
) -> Result<Id> {
    let c = Plan::new(s, id, side, range, what)?
        .run(&AtomicBool::new(false))?
        .command(s)?;
    s.apply(c)
}
fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut buf = vec![[0.; 2]; r.end as usize];
    r.fill(&mut buf).unwrap();
    buf
}
#[test]
fn heal_just_the_selected_side_and_samples_for_one_frame_or_a_small_gap() {
    for (rate, hz, width) in [
        (8000, 82.41, 12),
        (44100, 230., 1),
        (44100, 285., 16),
        (48000, 196., 96),
        (48000, 440., 144),
        (96000, 110., 236),
        (192000, 155., 512),
    ] {
        let n = rate as usize / 8;
        let start = n / 2 + 13;
        let region = start..start + width;
        let good: Vec<_> = (0..n).map(|i| clean(i, rate, hz)).collect();
        let mut damaged = good.clone();
        for i in region.clone() {
            damaged[i][0] = if i % 2 == 0 { -0.96 } else { 0.93 };
        }
        let (mut s, id) = take(damaged.clone(), rate);
        let hash = s.p.media.values().next().unwrap().hash().unwrap();
        let rev = s.rev;
        apply(
            &mut s,
            id,
            Some(0),
            start as u64..region.end as u64,
            Action::HealClick,
        )
        .unwrap();
        assert_eq!(s.rev, rev + 1);
        let repaired = read(&s, id);
        assert!(repaired
            .iter()
            .zip(&damaged)
            .enumerate()
            .all(|(i, (x, y))| x[1] == y[1] && (region.contains(&i) || x == y)));
        let error = region
            .clone()
            .map(|i| (repaired[i][0] - good[i][0]).abs())
            .fold(0., f32::max);
        println!("Rate {rate}, sustained {hz} Hz, {width} frames, maximum residual {error:.7}");
        assert!(
            error < if width == 1 { 0.0001 } else { 0.015 },
            "The new samples missed the clean tone"
        );
        assert_eq!(s.p.media.values().next().unwrap().hash().unwrap(), hash);
        assert!(s.undo() && read(&s, id) == damaged);
        assert!(s.redo() && read(&s, id) == repaired);
        apply(&mut s, id, Some(0), 0..n as u64, Action::ResetInput).unwrap();
        assert!(read(&s, id) == damaged);
    }
}

#[test]
fn refuse_missing_neighbors_long_selections_bad_inputs_and_stale_edits() {
    let mut data = vec![[0.; 2]; 4000];
    data[2000] = [0.9, -0.8];
    let (mut s, id) = take(data.clone(), RATE);
    for bad in [0..1, 3998..4000, 500..645, 0..4000, 99..99, 3000..4001] {
        assert!(
            Plan::new(&s, id, None, bad.clone(), Action::HealClick).is_err(),
            "{bad:?}"
        );
    }
    assert!(Plan::new(&s, id, Some(2), 2000..2001, Action::HealClick).is_err());
    let plan = || Plan::new(&s, id, None, 2000..2001, Action::HealClick).unwrap();
    assert!(plan().run(&AtomicBool::new(true)).is_err());
    let ready = plan().run(&AtomicBool::new(false)).unwrap();
    s.apply(Command::Name("Keep this".into())).unwrap();
    assert!(ready.command(&s).is_err());
    assert!(read(&s, id) == data);
    apply(&mut s, id, None, 2000..2001, Action::HealClick).unwrap();
    assert!(read(&s, id).iter().all(|v| *v == [0.; 2]));
    assert!(apply(&mut s, id, None, 2000..2001, Action::HealClick).is_err());
}
#[test]
fn heal_after_reversal_then_normalize_reopen_and_reverse_again() {
    let n = 9600;
    let dirty = 1234;
    let clean: Vec<_> = (0..n).map(|i| clean(i, RATE, 233.)).collect();
    let mut damaged = clean.clone();
    damaged[dirty][0] = 0.92;
    let (mut s, id) = take(damaged.clone(), RATE);
    let at = (n - 1 - dirty) as u64;
    apply(&mut s, id, Some(0), 0..n as u64, Action::Reverse).unwrap();
    apply(&mut s, id, Some(0), at..at + 1, Action::HealClick).unwrap();
    apply(&mut s, id, Some(0), 0..n as u64, Action::Normalize(-6.)).unwrap();
    apply(&mut s, id, Some(0), 0..n as u64, Action::Reverse).unwrap();
    let file = std::env::temp_dir().join(format!("Tracknest-spot-{}.nest", s.p.id));
    storage::save(&s.p, &file).unwrap();
    assert_eq!(&fs::read(&file).unwrap()[..8], b"TRACKN05");
    let p = storage::open(&file).unwrap();
    assert!(p.blocks == s.p.blocks && render(&p) == render(&s.p));
    let result = render(&p);
    let scale = 10f32.powf(-6. / 20.) / clean.iter().map(|v| v[0].abs()).fold(0., f32::max);
    for (i, (a, b)) in result.iter().zip(clean).enumerate() {
        assert_eq!(a[1], b[1]);
        assert!(
            (a[0] - b[0] * scale).abs() < 0.0002,
            "Sample {i}: {a:?} {b:?}"
        );
    }
    drop(p);
    fs::remove_file(file).unwrap();
}

#[test]
fn modest_pitch_motion_noise_and_stereo_phase_remain_bounded() {
    for (rate, n) in [(44100, 21), (48000, 72), (96000, 144)] {
        let anchor = rate as usize / 3;
        let mut seed = 1_u32;
        let clean = (0..anchor + rate as usize / 6)
            .map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (f64::from(seed) / f64::from(u32::MAX) - 0.5) * 0.00006;
                let t = i as f64 / rate as f64;
                let a = TAU * (157. * t + 29. * t * t) + 0.35 * (TAU * 5.5 * t).sin();
                let x = ((1. - 0.24 * (TAU * 4. * t).sin())
                    * (0.275 * a.sin() + 0.11 * (3. * a).sin())
                    + noise) as f32;
                [x, -x]
            })
            .collect::<Vec<_>>();
        let mut bad = clean.clone();
        bad[anchor..anchor + n].fill([0.97, -0.97]);
        let (mut s, id) = take(bad, rate);
        apply(
            &mut s,
            id,
            None,
            anchor as u64..(anchor + n) as u64,
            Action::HealClick,
        )
        .unwrap();
        let after = read(&s, id);
        let err = (anchor..anchor + n)
            .map(|j| (after[j][0] - clean[j][0]).abs())
            .fold(0., f32::max);
        println!("Moving voice {rate} Hz, {n} frames. Maximum residual {err:.6}");
        assert!(err < 0.035);
        assert!(after.iter().all(|v| v[0] == -v[1]));
    }
}
#[test]
fn long_noisy_input_does_not_generate_a_peak_or_duplicate_source_data() {
    let mut seed = 1451u32;
    let mut bad = (0..64000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            [(seed as f32 / u32::MAX as f32 - 0.5) * 0.4, 0.125]
        })
        .collect::<Vec<_>>();
    bad[31998..32032].fill([0.98, -0.9]);
    let (mut s, id) = take(bad, RATE);
    apply(&mut s, id, None, 31998..32032, Action::HealClick).unwrap();
    let after = read(&s, id);
    assert!(after
        .iter()
        .all(|v| v[0].abs() <= 0.24 && (v[1] - 0.125).abs() < 1e-6));
    assert_eq!(s.p.media.len(), 1);
}

fn find(
    s: &Session,
    id: Id,
    side: Option<usize>,
    r: Range<u64>,
) -> Result<Option<(Id, usize, Range<u64>)>> {
    let c = tracknest::repair::ClickSearch::new(s, id, side, r)?.run(&AtomicBool::new(false))?;
    c.map(|x| x.selection(s)).transpose()
}
#[test]
fn locate_a_candidate_without_touching_the_song_across_pages_and_individual_inputs() {
    let n = 81234;
    let mut pcm = (0..n).map(|j| clean(j, RATE, 215.)).collect::<Vec<_>>();
    pcm[1][0] = 1.; // no left context
    pcm[16383][1] = 0.93;
    pcm[16384][1] = -0.87;
    pcm[16385][1] = 0.84;
    pcm[49317][0] = 0.98;
    let (mut s, id) = take(pcm.clone(), RATE);
    let n = n as u64;
    let rev = s.rev;
    for (side, bounds, expected) in [
        (None, 0..n, Some((id, 1, 16383..16386))),
        (Some(0), 0..n, Some((id, 0, 49317..49318))),
        (Some(1), 16386..n, None),
        (None, 16383..16386, Some((id, 1, 16383..16386))),
        (None, 16384..16386, None),
        (None, 16386..49317, None),
    ] {
        assert_eq!(
            find(&s, id, side, bounds.clone()).unwrap(),
            expected,
            "{bounds:?}"
        );
    }
    assert_eq!(s.rev, rev);
    assert!(read(&s, id) == pcm);
    let search = || tracknest::repair::ClickSearch::new(&s, id, None, 0..n).unwrap();
    assert!(search().run(&AtomicBool::new(true)).is_err());
    let first = search().run(&AtomicBool::new(false)).unwrap().unwrap();
    apply(&mut s, id, Some(1), 16383..16386, Action::HealClick).unwrap();
    assert!(first.selection(&s).is_err());
    assert_eq!(
        find(&s, id, None, 0..n).unwrap(),
        Some((id, 0, 49317..49318))
    );
    apply(&mut s, id, Some(0), 0..n, Action::Reverse).unwrap();
    assert_eq!(
        find(&s, id, None, 0..n).unwrap(),
        Some((id, 0, n - 49318..n - 49317))
    );
    s.undo();
    apply(&mut s, id, Some(0), 49317..49318, Action::HealClick).unwrap();
    assert!(find(&s, id, None, 0..n).unwrap().is_none());
}
#[test]
fn do_not_call_drum_hits_steps_or_sustained_tones_clicks() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let n = rate as usize;
        let data = (0..n)
            .map(|j| {
                let t = j as f64 / rate as f64;
                let age = (t * 4.).fract() / 4.;
                let hit = 0.79
                    * (-age * 28.).exp()
                    * (TAU * (80. + 100. * (-age * 75.).exp()) * age).cos();
                let v = if t > 0.25 { 0.15 } else { 0. };
                let high = if (0.34..0.72).contains(&t) {
                    0.3 * (TAU * 2200. * t).sin()
                } else {
                    0.
                };
                [(v + high) as f32, hit as f32]
            })
            .collect();
        let (s, id) = take(data, rate);
        let found = find(&s, id, None, 0..u64::from(rate)).unwrap();
        assert!(found.is_none(), "{rate} Hz {found:?}");
    }
}
