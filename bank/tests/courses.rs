use looproom_instruments::{preset, Family, Voice};

fn note(key: u8, velocity: f32, seed: u32, rate: u32, cents: i16) -> Vec<f32> {
    let p = preset("paired-strings").expect("paired-string instrument");
    assert_eq!(p.family, Family::Pluck);
    let mut v = Voice::tuned(p, key, velocity, rate, seed, cents).unwrap();
    let output: Vec<_> = (0..rate)
        .map(|i| {
            if i == rate / 2 {
                v.release()
            }
            v.next_sample()
        })
        .collect();
    assert!(v.finished());
    assert_eq!(v.next_sample(), 0.);
    assert!(output.iter().all(|s| s.is_finite() && s.abs() <= 1.));
    output
}
fn power(s: &[f32]) -> f32 {
    s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32
}
fn level_at(samples: &[f32], hz: f32) -> f32 {
    let mut re = 0.;
    let mut im = 0.;
    for (i, &v) in samples.iter().enumerate() {
        let phase = std::f32::consts::TAU * i as f32;
        let window = 1. - (phase / samples.len() as f32).cos();
        let (s, c) = (phase * hz / 48000.).sin_cos();
        re += v * c * window;
        im += v * s * window;
    }
    (re * re + im * im).sqrt() / samples.len() as f32
}

#[test]
fn two_courses_beat_either_side_of_a_tuned_note() {
    for cents in [-400, 0, 375] {
        let samples = note(57, 0.8, 56, 48000, cents);
        let f = 220. * 2f32.powf(cents as f32 / 1200.);
        // The fifth to eighth partials resolve the two strings within half a second.
        let peak = |offset: i32| {
            (5..=8)
                .map(|n| {
                    level_at(
                        &samples[..23040],
                        f * n as f32 * 2f32.powf(offset as f32 / 1200.),
                    )
                })
                .sum::<f32>()
        };
        let lower = (-17..=0).map(peak).fold(0f32, f32::max);
        let higher = (1..=17).map(peak).fold(0f32, f32::max);
        let outside = peak(-30).max(peak(30));
        assert!(
            lower > 0.02 && higher > 0.02 && lower.min(higher) > outside * 5.,
            "two strings at {cents} cents: {lower}, {higher}, out {outside}"
        );
        assert!(level_at(&samples[..19000], f) > 0.002);
    }
}

#[test]
fn contact_adds_both_a_brief_edge_and_a_quieter_resonant_body() {
    let noise = |v: &[f32]| {
        // Fourth differences reject the low harmonics and isolate the
        // very top of the pick attack in a low-register note.
        let high: Vec<_> = v
            .windows(5)
            .map(|p| (p[0] - 4. * p[1] + 6. * p[2] - 4. * p[3] + p[4]) / 16.)
            .collect();
        power(&high) / power(v)
    };
    let samples = note(52, 0.65, 4, 48000, 0);
    let attack = &samples[1600..3900];
    let air: f32 = (85..=136)
        .map(|i| level_at(attack, (i * 100) as f32).powi(2))
        .sum();
    let amount = air / power(attack);
    assert!(
        (0.001..0.04).contains(&amount),
        "air at moderate velocity {amount}"
    );
    let samples = note(46, 0.85, 901, 48000, 0);
    let start = noise(&samples[1600..3900]);
    let body = noise(&samples[9000..13500]);
    assert!((0.0006..0.018).contains(&start), "pick edge {start}");
    assert!(body < start * 0.09, "tail {body}, edge {start}");
}

#[test]
fn a_bright_stroke_rings_then_releases_without_a_sustained_buzz() {
    for k in [40, 44, 51, 55, 60, 68, 76, 84] {
        let samples = note(k, 0.83, 12901, 48000, 0);
        let energy = power(&samples[2260..6080]);
        let body = power(&samples[8850..13550]);
        let sheen =
            |v: &[f32]| power(&v.windows(2).map(|a| a[1] - a[0]).collect::<Vec<_>>()) / power(v);
        assert!(
            energy > 0.002 && energy < 0.12 && body > energy * 0.18,
            "key {k} attack {energy} sustain {body}"
        );
        assert!(
            sheen(&samples[1250..4700]) > 1.20 * sheen(&samples[12600..18000]),
            "key {k}"
        );
        assert!(power(&samples[..240]) < body * 0.10);
        assert!(power(&samples[23700..24700]) > energy * 0.035);
        assert!(power(&samples[33000..]) < 1e-9);
    }
}

// A pick should leave a distinct fundamental even when the two courses
// happen to be in opposition. The combined bridge and pick edge should
// briefly light up the upper harmonics on the lower strings, too.
#[test]
fn low_strokes_have_a_stable_root_and_a_short_bright_pick() {
    for key in [45, 50, 55] {
        let f = 440. * 2f32.powf((key as f32 - 69.) / 12.);
        let mut body = 0.;
        let mut root = 0.;
        let mut edge = 0.;
        let mut decay = 0.;
        let mut faintest = f32::MAX;
        for seed in [1, 2001, 4419, 22017, 91078, 155000] {
            let v = note(key, 0.8, seed, 48000, 0);
            let tone = &v[2500..11500];
            let fundamental = level_at(tone, f).powi(2);
            root += fundamental;
            body += power(tone);
            faintest = faintest.min(fundamental / power(tone));
            // A 20 ms analysis window has 50 Hz bins.
            let sheen = |s: &[f32]| {
                (90..150)
                    .map(|i| level_at(s, (i * 50) as f32).powi(2))
                    .sum::<f32>()
                    / power(s)
            };
            edge += sheen(&v[2640..3600]);
            decay += sheen(&v[11100..12060]);
        }
        let root_share = root / body;
        let pick = edge / 6.;
        let ring = decay / edge;
        assert!(
            (0.006..0.12).contains(&root_share)
                && faintest > 0.001
                && (0.025..0.19).contains(&pick)
                && (0.012..0.29).contains(&ring),
            "key {key} fundamental {root_share} weakest {faintest} pick {pick} remaining {ring}"
        );
    }
}

// In the lead register, a pluck has a clear start and rings more quietly.
// A long fade-in with a steady body gives the impression of a held wind tone.
#[test]
fn upper_courses_speak_early_and_quieten_under_the_finger() {
    for key in [64, 69, 74] {
        let mut initial = 0.;
        let mut peak = 0.;
        let mut ring = 0.;
        for seed in 90..98 {
            let v = note(key, 0.72, seed, 48000, 0);
            initial += power(&v[600..1500]);
            peak += power(&v[1550..4050]);
            ring += power(&v[9400..13100]);
        }
        assert!(
            initial > 0.52 * peak
                && initial < 1.7 * peak
                && ring > 0.19 * peak
                && ring < 0.49 * peak,
            "key {key}, attack {} ring {}",
            initial / peak,
            ring / peak
        );
    }
}

#[test]
fn repeatable_strokes_remain_safe_at_the_supported_pitches_and_sample_rates() {
    for rate in [8000, 44100, 96000] {
        for k in [0, 26, 57, 71, 92, 127] {
            note(k, 1., 0, rate, 600);
            note(k, 1., u32::MAX, rate, -600);
        }
    }
    assert!(note(53, 0., 43, 48000, 0).iter().all(|v| *v == 0.));
}
