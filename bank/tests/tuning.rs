use looproom_instruments::{preset, Voice, PRESETS};

fn tone(id: &str, cents: i16) -> Vec<f32> {
    let mut v = Voice::tuned(preset(id).unwrap(), 57, 0.83, 48000, 1035, cents).unwrap();
    (0..24000).map(|_| v.next_sample()).collect()
}

fn fundamental(samples: &[f32], centre: i32) -> f32 {
    let mut best = (0., 0.);
    for hz in centre * 4 / 5..=centre * 6 / 5 {
        let phase = std::f32::consts::TAU * hz as f32 / 48000.;
        let (mut re, mut im) = (0., 0.);
        for (i, &v) in samples.iter().enumerate() {
            let (s, c) = (phase * i as f32).sin_cos();
            re += v * c;
            im += v * s;
        }
        let strength = re * re + im * im;
        if strength > best.0 {
            best = (strength, hz as f32);
        }
    }
    best.1
}

#[test]
fn cents_shift_pitched_and_drum_resonances_without_moving_their_attack() {
    for (name, f) in [
        ("finger-bass", 220),
        ("steel-strings", 220),
        ("frame-drum", 89),
        ("deep-kick", 46),
        ("punch-kick", 49),
        ("wire-snare", 161),
        ("live-snare", 170),
        ("stage-kick", 51),
        ("rim-click", 734),
    ] {
        let base = tone(name, 0);
        let up = tone(name, 500);
        let a = fundamental(&base[2400..], f);
        let b = fundamental(&up[2400..], (f * 4) / 3);
        assert!((b / a - 2f32.powf(5. / 12.)).abs() < 0.04, "{name} {a} {b}");
        assert!(up[..256].iter().any(|x| x.abs() > 0.0001));
    }
}

#[test]
fn struck_heads_ring_at_different_pitches_after_a_brief_attack() {
    for (name, hz, margin) in [("punch-kick", 49, 3.), ("wire-snare", 161, 6.)] {
        let hit = tone(name, 0);
        let centre = fundamental(&hit[1450..6200], hz);
        assert!((centre - hz as f32).abs() < margin, "{name} at {centre} Hz");
    }
    let snare = tone("wire-snare", 0);
    let power = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32;
    let attack = power(&snare[..1230]);
    let tail = power(&snare[2400..3630]);
    assert!(
        attack > 0.03 && attack > tail * 5. && tail > 0.0001,
        "snare attack {attack} tail {tail}"
    );
}

#[test]
fn raising_noise_only_pieces_brightens_their_colour() {
    let brightness = |x: Vec<f32>| {
        x.windows(2).map(|v| (v[1] - v[0]).powi(2)).sum::<f32>()
            / x.iter().map(|v| v * v).sum::<f32>()
    };
    for name in ["metal-hat", "dry-shaker", "pedal-hat", "loose-hat"] {
        let [down, norm, up] = [-600, 0, 600].map(|c| brightness(tone(name, c)));
        assert!(down < norm && norm < up, "{name}: {down} {norm} {up}");
    }
}

#[test]
fn every_voice_has_an_exact_neutral_setting_and_a_bounded_repeatable_range() {
    for p in &PRESETS {
        let mut current = Voice::new(p, 57, 0.83, 48000, 1035).unwrap();
        let neutral = tone(p.id, 0);
        assert!(neutral.iter().all(|v| *v == current.next_sample()));
        for cents in [-600, 600] {
            let x = tone(p.id, cents);
            assert!(x.iter().all(|x| x.is_finite() && x.abs() <= 1.), "{}", p.id);
            assert_eq!(x, tone(p.id, cents));
            assert!(x != neutral, "{} does not respond to tuning", p.id);
        }
        assert!(Voice::tuned(p, 57, 0.83, 48000, 1035, 601).is_none());
        assert!(Voice::tuned(p, 57, 0.83, 48000, 1035, -601).is_none());
    }
}
