use looproom_instruments::{preset, Voice};

fn play(id: &str, note: u8, v: f32, frames: usize) -> Vec<[f32; 2]> {
    let mut synth = Voice::new(preset(id).expect(id), note, v, 48000, 9851).unwrap();
    (0..frames).map(|_| synth.next_frame()).collect()
}
fn rms(x: &[[f32; 2]]) -> f32 {
    (x.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * x.len()) as f32).sqrt()
}
fn partial(x: &[[f32; 2]], hz: f32) -> f32 {
    let inc = std::f32::consts::TAU * hz / 48000.;
    let mut re = 0.;
    let mut im = 0.;
    for (i, [v, _]) in x.iter().enumerate() {
        let (s, c) = (inc * i as f32).sin_cos();
        re += v * c;
        im += v * s;
    }
    re.hypot(im) * 2. / x.len() as f32
}
#[test]
fn live_snare_rings_beyond_the_attack_and_opens_into_stereo() {
    let x = play("live-snare", 38, 0.90, 48000);
    let early = rms(&x[..2352]);
    let tail = rms(&x[8200..10600]);
    assert!(
        early > 0.095 && (0.10..0.55).contains(&(tail / early)),
        "{early} {tail}"
    );
    let resonance = (157..189)
        .map(|h| partial(&x[2300..7500], h as f32))
        .fold(0., f32::max);
    assert!(resonance > 0.055, "{resonance}");
    let width = |v: &[[f32; 2]]| {
        (v.iter().map(|s| (s[0] - s[1]).powi(2)).sum::<f32>() / v.len() as f32).sqrt() / rms(v)
    };
    assert!(width(&x[8200..10600]) > 1.6 * width(&x[..1750]));
    assert!(x[43000..].iter().flatten().all(|s| *s == 0.));
}
#[test]
fn loose_hat_washes_past_a_tight_hat_and_responds_to_accents() {
    let a = play("loose-hat", 42, 0.6, 50000);
    let b = play("loose-hat", 42, 0.97, 50000);
    assert!(rms(&a[..1000]) > 0.025);
    assert!(rms(&a[6700..9800]) > 0.003);
    assert!(rms(&b[16800..20160]) > 0.009);
    assert!(rms(&b[16800..20160]) > rms(&a[16800..20160]) * 5.);
    for y in [a, b] {
        assert!(y.iter().any(|s| (s[0] - s[1]).abs() > 0.02));
        assert!(y[47999..].iter().flatten().all(|s| *s == 0.));
    }
}
#[test]
fn picked_bass_holds_an_octave_growl_and_has_a_dynamic_low_string() {
    let x = play("picked-bass", 33, 0.67, 115200);
    let y = play("picked-bass", 33, 0.97, 115200);
    for s in [&x, &y] {
        assert!(s.iter().all(|f| f[0] == f[1]));
        let begin = &s[2400..12000];
        let end = &s[96000..105600];
        assert!(partial(end, 110.) > partial(begin, 110.) * 0.65);
        assert!(partial(begin, 165.) > partial(end, 165.) * 1.6);
    }
    for (s, range) in [(x, 0.1..0.45), (y, 0.66..1.4)] {
        let body = &s[14400..24000];
        let ratio = partial(body, 55.) / partial(body, 110.);
        assert!(range.contains(&ratio), "{ratio}");
    }
}
#[test]
fn changing_frets_connects_a_held_note_without_a_click() {
    let p = preset("picked-bass").expect("picked-bass");
    assert!(p.legato());
    let make = |key, v, seed| Voice::new(p, key, v, 48000, seed).unwrap();
    let mut a = make(33, 0.78, 121);
    let mut b = make(37, 0.65, 194);
    assert!(!make(33, 0.68, 111).join(&a, 32221, 21000));
    assert!(b.join(&a, 32221, 21000));
    for _ in 0..32221 {
        a.next_sample();
    }
    let z: Vec<_> = (0..21000).map(|_| b.next_frame()).collect();
    assert!((a.next_sample() - z[0][0]).abs() < 0.002);
    // MIDI 37 is C#2. The newly fretted string should emphasize its
    // fundamental here, not the low-string octave of the previous note.
    assert!(partial(&z[8400..], 69.2957) > 0.18);
    assert!(partial(&z[8400..], 138.59) > 0.04);
    assert!(partial(&z[8400..], 110.) < 0.018);
}

#[test]
fn beater_and_shell_fall_from_a_higher_attack_into_a_low_tail() {
    let x = play("stage-kick", 35, 0.9, 30000);
    let peak = |range: std::ops::Range<usize>| {
        (30..148)
            .max_by(|&a, &b| {
                partial(&x[range.clone()], a as f32)
                    .total_cmp(&partial(&x[range.clone()], b as f32))
            })
            .unwrap()
    };
    let first = peak(600..2760);
    let body = peak(6500..10400);
    assert!(
        (66..99).contains(&first) && (44..57).contains(&body),
        "{first} {body}"
    );
    assert!(rms(&x[..1720]) > 0.18);
    let tail = rms(&x[7460..9840]);
    assert!((0.012..0.095).contains(&tail), "{tail}");
    assert!(x[26200..].iter().flatten().all(|s| *s == 0.));
    assert!(x.iter().all(|f| f[0] == f[1]));
}
#[test]
fn rim_has_a_short_solid_pitch_instead_of_a_full_head_or_wire_tail() {
    let x = play("rim-click", 40, 0.82, 18000);
    let body = &x[..1680];
    assert!(partial(body, 734.) > 0.062);
    assert!(partial(body, 734.) > partial(body, 176.) * 1.6);
    assert!(rms(&x[3840..4700]) < rms(body) / 15.);
    assert!(x[12960..].iter().flatten().all(|s| *s == 0.));
    assert!(x.iter().all(|f| f[0] == f[1]));
}
