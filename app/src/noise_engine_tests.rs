use super::*;
use std::f64::consts::TAU;

static FLAG: AtomicBool = AtomicBool::new(false);
static RUN: &AtomicBool = &FLAG;

fn recording(rate: u32) -> Asset {
    let mut rng = 9u32;
    let mut data = Vec::new();
    for i in 0..(2 * rate + 37) {
        let t = f64::from(i) / f64::from(rate);
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let hiss = 0.03 * (rng as f64 / u32::MAX as f64 - 0.5);
        let room = 0.013 * (TAU * 60. * t).sin() + hiss;
        let voice = if (0.75..1.75).contains(&t) {
            0.22 * (TAU * 220. * t).sin()
                + 0.08 * (TAU * 440. * t).sin()
                + 0.035 * (TAU * 1320. * t).sin()
        } else {
            0.
        };
        let x = (voice + room) as f32;
        data.push([x, -x]);
    }
    Asset::pcm(data, rate, 2).unwrap()
}
fn profile(rate: u32) -> Profile {
    Profile {
        from: 0,
        to: u64::from(rate) / 3,
        db: 12,
    }
}
fn read(a: &Asset) -> Vec<[f32; 2]> {
    let mut r = a.reader().unwrap();
    (0..a.frames).map(|i| r.get(i).unwrap()).collect()
}
fn energy(x: &[[f32; 2]]) -> f64 {
    x.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>()
}
fn pitch(x: &[[f32; 2]], rate: u32, freq: f64) -> f64 {
    let unit = TAU * freq / f64::from(rate);
    let (s, c) = x.iter().enumerate().fold((0., 0.), |(s, c), (i, x)| {
        let (sin, cos) = (i as f64 * unit).sin_cos();
        (s + sin * f64::from(x[0]), c + cos * f64::from(x[0]))
    });
    2. * s.hypot(c) / x.len() as f64
}

#[test]
fn steady_hum_and_hiss_fall_while_voice_and_opposite_phase_stay() {
    for rate in [8000, 22050, 44100, 48000, 96000, 192000] {
        let a = recording(rate);
        let before = read(&a);
        let output = process(
            &a,
            [Some(profile(rate)); 2],
            0..a.frames,
            Signal::Render,
            RUN,
        )
        .unwrap();
        assert!(matches!(output.data, Content::Indexed { .. }));
        assert_eq!(
            (output.rate, output.frames, output.channels),
            (a.rate, a.frames, 2)
        );
        let after = read(&output);
        assert!(after.iter().all(|v| v[0] + v[1] == 0. && v[0].is_finite()));
        let n = rate as usize;
        let room = n * 2 / 5..n * 7 / 10;
        let voice = n..n + n / 2;
        let delta = 10. * (energy(&after[room.clone()]) / energy(&before[room.clone()])).log10();
        let hum = 20.
            * (pitch(&after[room.clone()], rate, 60.) / pitch(&before[room], rate, 60.)).log10();
        let signal = [220., 440., 1320.].map(|f| {
            20. * (pitch(&after[voice.clone()], rate, f) / pitch(&before[voice.clone()], rate, f))
                .log10()
        });
        println!("{rate} room {delta:.3} dB hum {hum:.3} dB voice {signal:?}");
        assert!(delta < -6.0 && hum < -7.5);
        assert!(signal.into_iter().all(|v| v.abs() < 0.65));
    }
}
#[test]
fn isolated_cropped_preview_matches_the_print_and_its_residual_sums_to_raw() {
    let a = recording(44100);
    let full = read(
        &process(
            &a,
            [None, Some(profile(a.rate))],
            0..a.frames,
            Signal::Render,
            RUN,
        )
        .unwrap(),
    );
    let before = read(&a);
    assert!(full
        .iter()
        .zip(&before)
        .all(|(x, y)| x[0].to_bits() == y[0].to_bits()));
    for range in [
        0..1,
        55..974,
        23501..44121,
        55555..a.frames,
        a.frames - 1..a.frames,
    ] {
        let preview = |mode| {
            read(&process(&a, [None, Some(profile(a.rate))], range.clone(), mode, RUN).unwrap())
        };
        let dry = preview(Signal::Original);
        let reduced = preview(Signal::Reduced);
        let removed = preview(Signal::Removed);
        for (j, i) in range.enumerate() {
            let k = i as usize;
            assert_eq!(dry[j], [0., before[k][1]]);
            assert_eq!(reduced[j], [0., full[k][1]]);
            assert_eq!(removed[j][0], 0.);
            assert!((reduced[j][1] + removed[j][1] - dry[j][1]).abs() < 0.00000006);
        }
    }
}
#[test]
fn reject_silence_empty_input_bad_ranges_and_cancellation() {
    let a = recording(48000);
    let p = profile(a.rate);
    let run = |p| process(&a, [p, None], 0..a.frames, Signal::Render, RUN);
    for x in [
        None,
        Some(Profile { db: 0, ..p }),
        Some(Profile { db: 25, ..p }),
        Some(Profile {
            from: 90,
            to: 5,
            ..p
        }),
        Some(Profile { to: 4799, ..p }),
        Some(Profile {
            to: a.frames + 1,
            ..p
        }),
    ] {
        assert!(run(x).is_err());
    }
    let silent = Asset::mono(vec![0.; 48000], 48000).unwrap();
    assert!(process(
        &silent,
        [Some(p), None],
        0..silent.frames,
        Signal::Render,
        RUN
    )
    .is_err());
    assert!(process(
        &silent,
        [None, Some(p)],
        0..silent.frames,
        Signal::Render,
        RUN
    )
    .is_err());
    assert!(process(&a, [Some(p), None], 0..0, Signal::Render, RUN).is_err());
    assert!(process(
        &a,
        [Some(p), None],
        0..a.frames,
        Signal::Render,
        &AtomicBool::new(true)
    )
    .is_err());
}

#[test]
fn protect_short_percussive_attacks_and_make_the_depth_a_limit() {
    let mut x: Vec<_> = read(&recording(RATE))
        .iter()
        .map(|pair| pair[0] * 0.1)
        .collect();
    let cue = 30001;
    x[cue] = 0.85;
    let a = Asset::mono(x, RATE).unwrap();
    let before = read(&a);
    let mut last = 0.;
    for db in [1, 6, 12, 24] {
        let p = Profile {
            db,
            ..profile(RATE)
        };
        let z = read(&process(&a, [Some(p), None], 0..a.frames, Signal::Render, RUN).unwrap());
        let level = 10. * (energy(&z[20000..24000]) / energy(&before[20000..24000])).log10();
        assert!(
            level < last && level >= -f64::from(db) - 0.1,
            "depth {db} measured {level}"
        );
        last = level;
        let i = z
            .iter()
            .enumerate()
            .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()))
            .unwrap()
            .0;
        assert_eq!(i, cue);
        assert!(z[i][0] > 0.84 && z[i][0] < 0.86);
        assert!(z.iter().all(|s| s[0] == s[1]));
    }
}
