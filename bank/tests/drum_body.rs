use looproom_instruments::{preset, Voice, Voicing, PRESETS};

fn hit(id: &str, body: i16, velocity: f32, seed: u32) -> Vec<[f32; 2]> {
    let mut voice = Voice::voiced(
        preset(id).unwrap(),
        38,
        velocity,
        48000,
        seed,
        Voicing {
            drum_body: body,
            ..Default::default()
        },
    )
    .unwrap();
    (0..48000).map(|_| voice.next_frame()).collect()
}
fn rms(v: &[[f32; 2]]) -> f32 {
    (v.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * v.len()) as f32).sqrt()
}
fn tone(v: &[[f32; 2]], hz: f32) -> f32 {
    let phase = std::f32::consts::TAU * hz / 48000.;
    let (mut re, mut im) = (0., 0.);
    for (i, [s, _]) in v.iter().enumerate() {
        let (y, x) = (i as f32 * phase).sin_cos();
        re += x * s;
        im += y * s;
    }
    re.hypot(im) * 2. / v.len() as f32
}
#[test]
fn drum_body_is_opt_in_and_inactive_on_other_instruments() {
    for p in &PRESETS {
        let has_body = matches!(
            p.id,
            "stage-kick" | "rim-click" | "live-snare" | "air-clap" | "loose-hat"
        );
        assert_eq!(p.has_drum_body(), has_body);
        let mut original = Voice::tuned(p, 48, 0.73, 44100, 44, 9).unwrap();
        let make = |drum_body| {
            Voice::voiced(
                p,
                48,
                0.73,
                44100,
                44,
                Voicing {
                    cents: 9,
                    drum_body,
                    ..Default::default()
                },
            )
        };
        assert!(make(101).is_none() && make(-1).is_none());
        let mut neutral = make(0).unwrap();
        let mut full = make(100).unwrap();
        let mut changed = false;
        for _ in 0..4410 {
            let normal = original.next_frame();
            assert_eq!(normal, neutral.next_frame());
            changed |= normal != full.next_frame();
        }
        assert_eq!(has_body, changed, "{}", p.id);
    }
}
#[test]
fn heavier_hits_repeat_remain_dynamic_and_end_cleanly() {
    for id in [
        "stage-kick",
        "rim-click",
        "live-snare",
        "air-clap",
        "loose-hat",
    ] {
        let a = hit(id, 100, 0.9, 17);
        assert_eq!(a, hit(id, 100, 0.9, 17));
        assert_ne!(a, hit(id, 100, 0.9, 18));
        assert_ne!(a, hit(id, 56, 0.9, 17));
        assert!(
            rms(&a[..2400]) > 1.65 * rms(&hit(id, 100, 0.38, 17)[..2400]),
            "{id}"
        );
        // Loose Hat has a 940 ms open tail. The other pieces finish sooner.
        let end = if id == "loose-hat" { 46_080 } else { 45_000 };
        assert!(a[end..].iter().flatten().all(|&v| v == 0.), "{id}");
        assert!(hit(id, 100, 0., 17).iter().flatten().all(|&v| v == 0.));
        for (rate, cents) in [(8000, -600), (11025, 600), (96000, 600), (384000, -600)] {
            let mut v = Voice::voiced(
                preset(id).unwrap(),
                38,
                1.,
                rate,
                19,
                Voicing {
                    cents,
                    drum_body: 100,
                    ..Default::default()
                },
            )
            .unwrap();
            for _ in 0..rate / 5 {
                assert!(v.next_frame().iter().all(|s| (-1.0..=1.0).contains(s)));
            }
        }
    }
}
#[test]
fn beater_falls_into_a_deep_head_and_the_rim_rebounds() {
    let kick = hit("stage-kick", 100, 0.93, 3);
    let strongest = |begin: usize, end: usize| {
        (32..260)
            .max_by(|a, b| {
                tone(&kick[begin..end], *a as f32).total_cmp(&tone(&kick[begin..end], *b as f32))
            })
            .unwrap()
    };
    let attack = strongest(290, 970);
    let head = strongest(5000, 9200);
    assert!(attack > 110 && (41..=58).contains(&head), "{attack} {head}");
    let rim = hit("rim-click", 100, 0.93, 3);
    let initial = tone(&rim[..480], 220.);
    let rebound = tone(&rim[800..1800], 730.);
    assert!(initial > 0.042 && rebound > 0.042, "{initial} {rebound}");
    assert!(rebound > tone(&rim[..480], 730.) * 1.65);
    assert!(rms(&rim[5800..]) < 0.001);
}
#[test]
fn snare_keeps_the_top_head_and_adds_a_lower_resonance() {
    let heavy = hit("live-snare", 100, 0.93, 3);
    let light = hit("live-snare", 0, 0.93, 3);
    let energy = |x: &[[f32; 2]], f: f32| tone(&x[2800..11000], f);
    assert!(energy(&heavy, 134.) > 2. * energy(&light, 134.));
    assert!(energy(&heavy, 170.) > 0.045);
}
#[test]
fn air_clap_closes_gradually_after_its_early_reflections() {
    let x = hit("air-clap", 100, 0.83, 77);
    let body = rms(&x[1900..7400]);
    let middle = rms(&x[12900..14900]);
    let end = rms(&x[19900..22300]);
    assert!(
        body > 0.04 && (0.25..0.9).contains(&(middle / body)) && end < middle * 0.42,
        "{body} {middle} {end}"
    );
    assert!(x[6000..18000].iter().any(|s| (s[0] - s[1]).abs() > 0.01));
}

#[test]
fn loose_cymbals_open_on_a_light_stroke_and_keep_a_stereo_image() {
    let tight = hit("loose-hat", 0, 0.49, 74);
    let open = hit("loose-hat", 100, 0.49, 74);
    let hang = |x: &[[f32; 2]]| rms(&x[4100..6600]) / rms(&x[..900]);
    assert!(hang(&open) > 1.35 * hang(&tight));
    let mono: Vec<_> = open[..2300]
        .iter()
        .map(|[a, b]| [(a + b) * 0.5; 2])
        .collect();
    let fraction = rms(&mono) / rms(&open[..2300]);
    assert!((0.44..0.83).contains(&fraction), "{fraction}");
}

#[test]
fn soft_cross_stick_uses_the_edge_and_firm_hits_move_the_head() {
    let edge = hit("rim-click", 100, 0.21, 104);
    let solid = hit("rim-click", 100, 0.72, 104);
    let contact = |x: &[[f32; 2]], freq| tone(&x[..700], freq) / rms(&x[..700]);
    assert!(contact(&edge, 1240.) > contact(&solid, 1240.) * 2.);
    assert!(contact(&solid, 186.) > contact(&edge, 186.) * 2.);
}

#[test]
fn drum_body_does_not_change_the_upright_when_both_controls_are_stored() {
    let make = |drum_body| {
        Voice::voiced(
            preset("bright-upright").unwrap(),
            63,
            0.84,
            44100,
            4003,
            Voicing {
                cents: 4,
                octave_ring: 79,
                drum_body,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut a = make(0);
    let mut b = make(92);
    for _ in 0..4100 {
        assert_eq!(a.next_frame(), b.next_frame());
    }
}
