use looproom_instruments::{preset, Family, Voice};

fn line(name: &str, key: u8, level: f32) -> Voice {
    let p = preset(name).expect(name);
    assert_eq!(p.family, Family::Lead);
    assert!(!p.stereo());
    Voice::new(p, key, level, 48000, 92).unwrap()
}
fn render(v: &mut Voice, frames: usize) -> Vec<f32> {
    (0..frames).map(|_| v.next_sample()).collect()
}
fn power(x: &[f32]) -> f32 {
    x.iter().map(|a| a * a).sum::<f32>() / x.len() as f32
}
fn brightness(x: &[f32]) -> f32 {
    x.windows(2).map(|a| (a[0] - a[1]).powi(2)).sum::<f32>() / x.len() as f32 / power(x)
}
fn amplitude(x: &[f32], hz: f32) -> f32 {
    let mut xy = [0.; 2];
    for (i, &a) in x.iter().enumerate() {
        let (s, c) = (std::f32::consts::TAU * (hz / 48000.) * i as f32).sin_cos();
        xy[0] += s * a;
        xy[1] += c * a;
    }
    2. * xy[0].hypot(xy[1]) / x.len() as f32
}

#[test]
fn brass_bloom_rolls_off_without_a_second_key_or_cutting_out() {
    let p = preset("brass-saw").expect("brass-saw");
    assert!(!p.legato());
    let x = render(&mut line(p.id, 45, 0.80), 120000);
    let front = &x[2400..12000];
    let tail = &x[96000..105600];
    assert!(amplitude(front, 220.) > 1.1 * amplitude(front, 110.));
    assert!(amplitude(front, 330.) > 0.025);
    assert!(
        brightness(front) > 2.5 * brightness(tail),
        "brightness {} to {}",
        brightness(front),
        brightness(tail)
    );
    assert!((0.02..0.36).contains(&(power(tail) / power(front))));
    assert!(!line(p.id, 53, 0.8).join(&line(p.id, 45, 0.6), 3000, 4000));
}

#[test]
fn lead_velocity_opens_the_filter_and_preserves_a_breathing_fundamental() {
    let p = preset("drift-lead").expect("drift-lead");
    assert!(p.legato());
    let quiet = render(&mut line(p.id, 69, 0.4), 48000);
    let hard = render(&mut line(p.id, 69, 0.89), 48000);
    let x = &quiet[4800..43200];
    let y = &hard[4800..43200];
    assert!(amplitude(x, 440.) > 0.03);
    assert!(brightness(y) > 2. * brightness(x));
    let side = |hz| amplitude(y, hz);
    assert!(side(440.) > 0.035 && side(443.) > 0.015);
    assert!(side(880.) > 0.02);
}

#[test]
fn queued_legato_matches_the_running_voice_even_in_a_short_slide() {
    let a = line("drift-lead", 61, 0.47);
    let mut b = line("drift-lead", 73, 0.76);
    let mut c = line("drift-lead", 70, 0.63);
    let (a_len, b_len) = (10093, 3200);
    assert!(b.join(&a, a_len, b_len));
    assert!(c.join(&b, b_len, 8000));
    for (mut before, mut next, len) in [(a, b.clone(), a_len), (b, c, b_len)] {
        render(&mut before, len as usize);
        let expected = before.next_sample();
        assert!((next.next_sample() - expected).abs() < 0.001);
    }
    assert!(!line("drift-lead", 70, 0.8).join(&line("brass-saw", 67, 0.7), 400, 400));
}
#[test]
fn frequencies_above_nyquist_stay_silent_instead_of_folding_back() {
    for id in ["drift-lead", "brass-saw"] {
        let mut v = Voice::new(preset(id).expect(id), 114, 1., 8000, 123).unwrap();
        assert_eq!(power(&render(&mut v, 4000)), 0.);
    }
}
