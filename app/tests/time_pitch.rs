//! Independent sample and frequency checks for the editable audio path.
use std::{f64::consts::TAU, sync::atomic::AtomicBool};
use tracknest::{
    commands::{Command, Session},
    device,
    elastic::{Plan, Settings},
    project::*,
    render::Renderer,
};

fn signal(rate: u32, frames: usize, f: impl Fn(usize) -> [f32; 2]) -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let source = Asset::pcm((0..frames).map(f).collect(), rate, 2).unwrap();
    let id = p.add_audio("Voice", source).unwrap();
    let track = p.add_track(0, "Guide").unwrap();
    let clip = p.place(track, id, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id, clip)
}

fn tone(rate: u32, hz: f64) -> (Session, Id, Id) {
    signal(rate, rate as usize, |i| {
        let x = (0.4 * (TAU * hz * i as f64 / rate as f64).sin()) as f32;
        [x, -x]
    })
}
fn prepared(s: &Session, id: Id, length: f64, cents: i16) -> Command {
    Plan::new(s, id, Settings { length, cents })
        .unwrap()
        .run(&AtomicBool::new(false))
        .unwrap()
        .command(s)
        .unwrap()
}
fn change(s: &mut Session, id: Id, length: f64, cents: i16) {
    let cmd = prepared(s, id, length, cents);
    assert_eq!(s.apply(cmd).unwrap(), id);
}
fn print(s: &Session) -> Vec<[f32; 2]> {
    let mut renderer = Renderer::new(&s.p, 0).unwrap();
    let mut out = vec![[0.; 2]; renderer.end as usize];
    renderer.fill(&mut out).unwrap();
    out
}
fn rms(audio: &[[f32; 2]]) -> f64 {
    (audio.iter().map(|v| (v[0] as f64).powi(2)).sum::<f64>() / audio.len() as f64).sqrt()
}
fn frequency(input: &[[f32; 2]]) -> f64 {
    let crossings = input
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0][0] <= 0. && w[1][0] > 0.)
        .map(|(i, w)| i as f64 - w[0][0] as f64 / (w[1][0] - w[0][0]) as f64)
        .collect::<Vec<_>>();
    assert!(crossings.len() > 8);
    (crossings.len() - 1) as f64 * f64::from(RATE) / (crossings[crossings.len() - 1] - crossings[0])
}
fn assert_voiced(audio: &[[f32; 2]], expected: f64) {
    let mid = &audio[3600..audio.len() - 3600];
    let measured = frequency(mid);
    let cents = 1200. * (measured / expected).log2();
    let level = rms(mid);
    let min = mid
        .as_chunks::<1920>()
        .0
        .iter()
        .map(|v| rms(v))
        .fold(1., f64::min);
    println!("Expected {expected:.3} Hz, measured {measured:.3}, {cents:+.2} cents. RMS {level:.4} minimum {min:.4}");
    assert!(cents.abs() < 3., "Unstable intonation {cents} cents");
    assert!(
        (0.25..0.31).contains(&level) && min > 0.21,
        "A hole between grains"
    );
    assert!(
        audio
            .iter()
            .all(|x| x[0].is_finite() && x[0].abs() < 0.65 && x[0] == -x[1]),
        "Image or polarity changed"
    );
}
#[test]
fn keep_pitch_change_length_or_tune_a_part_without_moving_the_beat() {
    for (rate, hz, length, cents) in [
        (44100, 221.7, 1.25, 0),
        (48000, 333., 0.75, 0),
        (48000, 196., 1., 700),
        (44100, 415.3, 1., -287),
        (48000, 110., 1.0625, 44),
        (96000, 333., 1.5, 500),
        (44100, 183., 0.5, -1200),
        (48000, 224.5, 2., 1200),
    ] {
        let (mut s, id, _) = tone(rate, hz);
        let original = s.p.media.values().next().unwrap().hash().unwrap();
        change(&mut s, id, length, cents);
        let audio = print(&s);
        assert_eq!(audio.len(), (length * 48000.).round() as usize);
        assert_eq!(s.p.media.len(), 1);
        assert_eq!(s.p.media.values().next().unwrap().hash().unwrap(), original);
        assert_voiced(&audio, hz * 2f64.powf(cents as f64 / 1200.));
    }
}
#[test]
fn a_changed_block_is_a_dry_source_plus_an_edit_and_reset_is_bit_exact() {
    let (mut s, id, _) = tone(44100, 317.);
    let original = print(&s);
    let dry = s.p.blocks[&id].clone();
    let pending = Plan::new(
        &s,
        id,
        Settings {
            length: 1.3,
            cents: 600,
        },
    )
    .unwrap();
    let prepared = pending.run(&AtomicBool::new(false)).unwrap();
    change(&mut s, id, 1.25, -300);
    assert!(prepared.command(&s).is_err());
    let longer = print(&s);
    assert_eq!(longer.len(), 60000);
    assert!(longer == device::rehearse(&s.p, RATE, 127).unwrap());
    assert_eq!(s.p.blocks[&id].source(), dry.source());
    let first_change = s.p.blocks[&id].clone();
    change(&mut s, id, 0.8, 700);
    assert_eq!(print(&s).len(), 38400);
    change(&mut s, id, 1., 0);
    assert!(original == print(&s));
    assert_eq!(s.p.blocks[&id], dry);
    s.undo();
    s.undo();
    assert_eq!(s.p.blocks[&id], first_change);
    assert!(longer == print(&s));
    s.redo();
    s.redo();
    assert!(original == print(&s));
}
#[test]
fn the_trim_is_an_absolute_boundary_and_adjacent_split_pieces_are_transparent() {
    let (mut s, id, clip) = signal(RATE, 96000, |i| {
        if (3877..75473).contains(&i) {
            let x = (i as f32 * 0.016).sin();
            [x * 0.3, x * 0.2]
        } else {
            [0.95, -0.95]
        }
    });
    let mut b = s.p.blocks[&id].clone();
    if let Kind::Audio { from, to, .. } = &mut b.kind {
        *from = 3877;
        *to = 75473;
    }
    s.apply(Command::Edit(b)).unwrap();
    change(&mut s, id, 1.24, 400);
    let audio = print(&s);
    assert_eq!(audio.len(), 88779);
    assert!(
        audio.iter().flatten().all(|x| x.abs() < 0.42),
        "Audio from outside trim leaked into the selection"
    );
    let split = 43211;
    let mut a = s.p.clip(clip).unwrap().clone();
    a.span = Some(split);
    s.apply(Command::Adjust(a)).unwrap();
    let b = s
        .apply(Command::PlaceAudio {
            block: id,
            frame: split,
            trim: split,
        })
        .unwrap();
    assert_eq!(s.p.start(s.p.clip(b).unwrap()), split);
    let output = print(&s);
    assert!(
        audio == output,
        "Splitting the placement changed interpolation phase"
    );
}
#[test]
fn the_original_high_band_cannot_fold_back_after_an_octave_up() {
    let (mut s, id, _) = tone(RATE, 17500.);
    change(&mut s, id, 1., 1200);
    let a = print(&s);
    let residual = rms(&a[2400..a.len() - 2400]);
    println!("High-band alias RMS {residual}");
    assert!(residual < 0.002);
}
#[test]
fn silence_and_invalid_requests_are_safe_and_cancellation_leaves_no_edit() {
    let (mut s, id, _) = signal(44100, 44100, |_| [0.; 2]);
    for (length, cents) in [(f64::NAN, 0), (0.49, 0), (2.01, 0), (1., 1201), (1., -1201)] {
        assert!(Plan::new(&s, id, Settings { length, cents }).is_err());
    }
    let plan = Plan::new(
        &s,
        id,
        Settings {
            length: 1.07,
            cents: -1,
        },
    )
    .unwrap();
    assert!(plan.run(&AtomicBool::new(true)).is_err());
    assert_eq!(s.rev, 0);
    change(&mut s, id, 1.07, -1);
    let a = print(&s);
    assert_eq!(a.len(), 51360);
    assert!(a.iter().all(|x| *x == [0.; 2]));
}
#[test]
fn isolated_attacks_move_with_duration_without_disappearing_or_doubling() {
    for (length, cents) in [(1.2, 0), (0.72, 0), (1., 700), (1., -500)] {
        let (mut s, id, _) = signal(RATE, 48000, |i| {
            if [7677, 35031].contains(&i) {
                [0.75, -0.5]
            } else {
                [0.; 2]
            }
        });
        change(&mut s, id, length, cents);
        let audio = print(&s);
        let peaks = audio
            .iter()
            .enumerate()
            .filter(|(_, x)| x[0].abs() > 0.32)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        println!("Attacks {length} {cents} {peaks:?}");
        for t in [7677, 35031] {
            let at = (t as f64 * length).round() as usize;
            assert!(
                peaks.iter().any(|p| p.abs_diff(at) <= 3),
                "Missing or displaced attack at {at}"
            );
        }
        assert!(
            peaks.iter().all(|p| [7677, 35031]
                .into_iter()
                .any(|i| p.abs_diff((i as f64 * length).round() as usize) <= 5)),
            "Duplicate attack"
        );
    }
}

#[test]
fn low_bass_keeps_its_fundamental_through_tuning_or_length_edits() {
    // Down to a five-string low B, including shifts in both directions.
    let mut failed = Vec::new();
    for (rate, hz, length, cents) in [
        (44100, 30.868, 1.18, 0),
        (48000, 32.703, 1., 200),
        (48000, 41.203, 0.86, 0),
        (44100, 45., 1., -215),
        (96000, 55., 1.31, 74),
        (48000, 65.406, 1.125, -300),
    ] {
        let (mut s, id, _) = signal(rate, rate as usize * 2, |i| {
            let x = (0.4 * (TAU * hz * i as f64 / rate as f64).sin()) as f32;
            [x, -x]
        });
        change(&mut s, id, length, cents);
        let a = print(&s);
        let body = &a[5000..a.len() - 5000];
        let expected = hz * 2f64.powf(cents as f64 / 1200.);
        let measured = frequency(body);
        let error = (measured / expected).log2() * 1200.;
        let min = body
            .as_chunks::<3840>()
            .0
            .iter()
            .map(|w| rms(w))
            .fold(1., f64::min);
        println!("{hz:.2} Hz at {length}, {cents} cents. Expected {expected:.3} Hz, measured {measured:.3} ({error:+.2} cents), lowest 80 ms RMS {min:.4}");
        if error.abs() > 4. || min < 0.217 {
            failed.push(hz);
        }
    }
    assert!(failed.is_empty(), "Unstable bass at {failed:?} Hz");
}
#[test]
fn a_trim_of_one_native_frame_is_safe_at_every_supported_speed_extreme() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        for (length, speed, cents) in [(0.5, 4., 1200), (2., 0.25, -1200)] {
            let n = rate as usize / 25;
            let (mut s, id, _) = signal(rate, n, |k| {
                if k + 1 == n {
                    [0.27, -0.37]
                } else {
                    [0.75, 0.9]
                }
            });
            let mut b = s.p.blocks[&id].clone();
            if let Kind::Audio {
                from, speed: old, ..
            } = &mut b.kind
            {
                *from = n as u64 - 1;
                *old = speed;
            }
            s.apply(Command::Edit(b)).unwrap();
            change(&mut s, id, length, cents);
            let a = print(&s);
            assert!(
                !a.is_empty()
                    && a.iter()
                        .all(|v| (v[0] - 0.27).abs() < 1e-5 && (v[1] + 0.37).abs() < 1e-5),
                "{rate} Hz, {speed}x, {length}"
            );
        }
    }
}

#[test]
#[ignore = "Release workload for the Windows checklist"]
fn analysis_and_streaming_render_cost() {
    use std::time::Instant;
    use tracknest::storage;
    const SECONDS: usize = 30;
    let (mut s, id, _) = signal(RATE, RATE as usize * SECONDS, |i| {
        let t = i as f64 / RATE as f64;
        let phi = TAU * 155. * t + 0.5 * (TAU * 5.8 * t).sin();
        let x = (0.085 * (phi.sin() + 0.16 * (2. * phi).sin())) as f32;
        [x, x * -0.75]
    });
    let settings = Settings {
        length: 1.075,
        cents: 237,
    };
    let now = Instant::now();
    let plan = Plan::new(&s, id, settings).unwrap();
    let construct = now.elapsed();
    let now = Instant::now();
    let done = plan.run(&AtomicBool::new(false)).unwrap();
    let analysis = now.elapsed();
    let now = Instant::now();
    s.apply(done.command(&s).unwrap()).unwrap();
    let edit = now.elapsed();
    let encoded = serde_json::to_vec(&s.p.blocks[&id]).unwrap().len();
    let file =
        std::env::temp_dir().join(format!("Tracknest-timing-cost-{}.nest", Project::new().id));
    storage::save(&s.p, &file).unwrap();
    let mut p = storage::open(&file).unwrap();
    let mut timings = vec![];
    for voices in [1, 4, 8, 16] {
        while p.tracks.len() < voices {
            let t = p.add_track(0, "Take").unwrap();
            p.place(t, id, 0).unwrap();
        }
        p.refresh_locks(&Project::new());
        let start = Instant::now();
        let mut r = Renderer::new(&p, 0).unwrap();
        let mut frames = vec![[0.; 2]; RATE as usize * 3];
        let allocated = start.elapsed();
        let start = Instant::now();
        for b in frames.chunks_mut(512) {
            r.fill(b).unwrap();
        }
        let elapsed = start.elapsed();
        assert!(frames.iter().all(|p| p[0].is_finite() && p[1].is_finite()) && rms(&frames) > 0.01);
        timings.push(serde_json::json!({"voices":voices,"prepare_us":allocated.as_micros(),"three_seconds_ms":elapsed.as_millis(),"multiple_of_real_time":3./elapsed.as_secs_f64()}));
    }
    drop(p);
    std::fs::remove_file(file).unwrap();
    println!(
        "{}",
        serde_json::json!({"source_seconds":SECONDS,"analysis_ms":analysis.as_millis(),"plan_us":construct.as_micros(),"apply_us":edit.as_micros(),"block_bytes":encoded,"render":timings})
    );
}
