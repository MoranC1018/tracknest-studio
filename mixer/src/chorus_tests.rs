use super::{Chorus, Stereo};

fn pulse(rate: u32, depth: f32, hz: f32, at: u64) -> Vec<Stereo> {
    let mut line = Chorus::new(rate, hz, depth, 1.);
    line.advance_silent(at);
    (0..rate / 20)
        .map(|i| line.apply(if i == 0 { [0.5, -0.25] } else { [0.; 2] }))
        .collect()
}

fn centre(x: &[Stereo], ch: usize) -> f64 {
    let mut area = 0.;
    let mut moment = 0.;
    for (i, v) in x.iter().enumerate() {
        area += v[ch] as f64;
        moment += v[ch] as f64 * i as f64;
    }
    assert!((area - [0.5, -0.25][ch]).abs() < 0.012, "{area}");
    moment / area
}

#[test]
fn moving_taps_trade_sides_keep_polarity_and_track_real_seconds() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        for (n, direction) in [(1, 1.), (3, -1.)] {
            let at = rate as u64 * n;
            let out = pulse(rate, 2.5, 0.25, at);
            for ch in [0, 1] {
                let ms = centre(&out, ch) * 1000. / rate as f64;
                let target = 10. + [direction, -direction][ch] * 2.5;
                assert!((ms - target).abs() < 0.015, "{ch} {ms}");
            }
        }
    }
}

#[test]
fn dry_is_exact_stereo_is_isolated_and_tails_clear() {
    let mut dry = Chorus::new(48000, 0.18, 3., 0.);
    let mut wet = Chorus::new(48000, 0.18, 3., 0.42);
    assert_eq!(dry.apply([0.61, -0.23]), [0.61, -0.23]);
    let first = wet.apply([-0.5, 0.]);
    assert!((first[0] + 0.29).abs() < 1e-6);
    assert!(wet.ringing());
    let mut total = 0.;
    for _ in 0..900 {
        let a = wet.apply([0.; 2]);
        assert_eq!(a[1], 0.);
        total += a[0];
    }
    assert!((total + 0.21).abs() < 0.005);
    assert!(!wet.ringing());
    assert_eq!(wet.apply([0.; 2]), [0.; 2]);
}

#[test]
fn active_bypass_ramps_and_reaches_the_unchanged_signal() {
    let mut line = Chorus::new(48000, 0.4, 4., 0.);
    let mut last = 0.5;
    for i in 0..4800 {
        if i == 0 {
            line.set(0.4, 4., 1.);
        }
        if i == 2100 {
            line.set(0.2, 0.1, 0.);
        }
        let x = if i % 2 == 0 { 0.5 } else { -0.5 };
        let v = line.apply([x, 0.])[0];
        if i < 130 {
            assert!((v.abs() - last).abs() < 0.004);
        }
        if i > 3600 {
            assert_eq!(x, v);
        }
        last = v.abs();
    }
}

#[test]
fn idle_skip_and_continuous_processing_agree_after_a_long_rest() {
    let mut a = Chorus::new(48000, 0.187, 3.2, 0.81);
    let mut b = Chorus::new(48000, 0.187, 3.2, 0.81);
    for t in 0..456789 {
        if t == 270001 {
            a.advance_silent(270001);
            for x in [&mut a, &mut b] {
                x.set(0.6, 2.4, 0.55);
            }
        }
        b.apply([0.; 2]);
    }
    a.advance_silent(456789 - 270001);
    for i in 0..4000 {
        let x = [(i as f32 * 0.137).sin(), 0.];
        let diff = (a.apply(x)[0] - b.apply(x)[0]).abs();
        assert!(diff < 0.00001, "{diff}");
    }
}

#[test]
fn extreme_controls_remain_finite_and_ring_buffer_is_reused() {
    let mut line = Chorus::new(8000, f32::NAN, 1e7, 1.);
    for i in 0..20000 {
        if i % 370 == 0 {
            line.set(1e6, -4., f32::INFINITY);
        }
        if i % 762 == 0 {
            line.set(2., 5., 0.9);
        }
        let frame = line.apply([if i == 3 { f32::NAN } else { 0.1 }, -0.65]);
        assert!(frame.iter().all(|s| s.is_finite() && s.abs() < 1.5));
    }
}
