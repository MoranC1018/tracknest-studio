use looproom_instruments::{preset, Voice};

fn play(name: &str, pitch: u8, velocity: f32) -> Vec<f32> {
    let mut v = Voice::new(preset(name).expect(name), pitch, velocity, 48000, 1029).unwrap();
    (0..48000).map(|_| v.next_sample()).collect()
}

fn energy(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32
}

fn strength(s: &[f32], pitch: f32) -> f32 {
    let step = std::f32::consts::TAU * pitch / 48000.;
    let (mut re, mut im) = (0., 0.);
    for (i, &x) in s.iter().enumerate() {
        let (b, a) = (i as f32 * step).sin_cos();
        re += a * x;
        im += b * x;
    }
    (re * re + im * im).sqrt() / s.len() as f32
}

#[test]
fn both_channels_stay_bounded_with_low_rates_extreme_notes_and_quiet_joins() {
    for id in [
        "bright-upright",
        "air-lead",
        "air-clap",
        "unison-saw",
        "live-snare",
        "loose-hat",
        "picked-bass",
    ] {
        let p = preset(id).unwrap();
        for rate in [8000, 44100, 96000] {
            for pitch in [0, 28, 78, 115, 127] {
                let previous = Voice::new(p, 57, 1., rate, 37).unwrap();
                for v in [1., f32::MIN_POSITIVE * 0.1, 0.] {
                    let mut current = Voice::tuned(p, pitch, v, rate, 450, 600).unwrap();
                    current.join(&previous, rate as u64, rate as u64 / 3);
                    for _ in 0..(rate / 10) {
                        let frame = current.next_frame();
                        assert!(
                            frame.into_iter().all(|x| x.is_finite() && x.abs() <= 1.),
                            "{id} {pitch} {rate} {v} {frame:?}"
                        );
                        if v == 0. {
                            assert_eq!(frame, [0.; 2]);
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn a_nearly_silent_target_fades_from_the_previous_held_level() {
    let lead = preset("air-lead").unwrap();
    let mut a = Voice::new(lead, 69, 0.95, 48000, 123).unwrap();
    let mut b = Voice::new(lead, 72, f32::from_bits(1), 48000, 345).unwrap();
    assert!(b.join(&a, 12000, 8000));
    for _ in 0..12000 {
        a.next_frame();
    }
    let at = a.next_frame();
    let first = b.next_frame();
    assert!(at[0].abs() + at[1].abs() > 0.01);
    for i in 0..2 {
        assert!((at[i] - first[i]).abs() < 0.001, "{first:?} vs {at:?}");
    }
    for _ in 0..2400 {
        b.next_frame();
    }
    assert!(b.next_frame().iter().all(|amp| amp.abs() < 1e-8));
}
#[test]
fn air_lead_sustains_a_clear_pitch_and_opens_up_with_pressure() {
    let soft = play("air-lead", 69, 0.34);
    let strong = play("air-lead", 69, 0.96);
    let a = &soft[12000..24000];
    let b = &strong[12000..24000];
    assert!(strength(a, 440.) > 0.025);
    assert!(strength(b, 440.) > 0.035);
    assert!(energy(&strong[36000..]) > 0.4 * energy(b));
    let brightness = |x: &[f32]| strength(x, 880.) / strength(x, 440.);
    assert!(
        brightness(a) < 0.25 && brightness(b) > 0.55,
        "{} vs {}",
        brightness(a),
        brightness(b)
    );
}

#[test]
fn bright_upright_has_a_hard_hammer_and_ringing_upper_strings() {
    let x = play("bright-upright", 69, 0.85);
    assert!(energy(&x[..2000]) > 0.001);
    assert!(energy(&x[17000..21000]) > 0.0001);
    let s = &x[900..4900];
    let upper = (878..886)
        .chain(1760..1785)
        .map(|f| strength(s, f as f32))
        .fold(0., f32::max);
    assert!(
        upper > 0.7 * strength(s, 440.) && upper > 0.015,
        "upper {upper}"
    );
}

#[test]
fn air_clap_has_a_wide_swell_then_decays_without_a_digital_cut() {
    let x = play("air-clap", 39, 0.9);
    let peak = energy(&x[3000..8000]);
    assert!(peak > 0.001);
    assert!(energy(&x[..580]) < peak * 0.35);
    assert!(energy(&x[9800..13900]) > peak * 0.4);
    assert!(energy(&x[25000..28000]) < peak * 0.04);
    assert!(x[39800..].iter().all(|&s| s == 0.));
}

#[test]
fn unison_saw_keeps_upper_harmonics_when_held() {
    let v = play("unison-saw", 45, 0.83);
    let held = &v[25400..34500];
    let high = (8..24)
        .map(|n| strength(held, 110. * n as f32))
        .fold(0., f32::max);
    assert!(high > 0.002, "strongest high partial {high}");
    assert!(strength(held, 220.) > 0.008 || strength(held, 330.) > 0.008);
}
