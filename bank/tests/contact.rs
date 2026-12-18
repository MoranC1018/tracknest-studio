use looproom_instruments::{preset, Voice, Voicing, PRESETS};

fn sound(key: u8, v: f32, amount: i16, seed: u32) -> Voice {
    Voice::voiced(
        preset("picked-bass").unwrap(),
        key,
        v,
        48000,
        seed,
        Voicing {
            string_contact: amount,
            ..Default::default()
        },
    )
    .unwrap()
}

fn power(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

fn upper(x: &[f32]) -> f32 {
    let diff = x.windows(2).map(|v| v[1] - v[0]).collect::<Vec<_>>();
    power(&diff)
}

#[test]
fn string_contact_is_opt_in_and_only_changes_picked_bass() {
    for p in &PRESETS {
        let make = |amount| {
            Voice::voiced(
                p,
                33,
                0.72,
                48000,
                31,
                Voicing {
                    string_contact: amount,
                    ..Default::default()
                },
            )
        };
        assert!(make(-1).is_none() && make(101).is_none());
        let mut prior = Voice::new(p, 33, 0.72, 48000, 31).unwrap();
        let mut off = make(0).unwrap();
        let mut full = make(100).unwrap();
        let mut changed = false;
        for _ in 0..5400 {
            let a = prior.next_frame();
            assert_eq!(a, off.next_frame());
            changed |= a != full.next_frame();
        }
        assert_eq!(p.id == "picked-bass", changed, "{}", p.id);
    }
}

#[test]
fn connected_frets_mute_the_string_briefly_then_restore_the_note() {
    let perform = |previous, next, seed| {
        let mut low = sound(31, 0.68, previous, 73);
        let mut high = sound(34, 0.65, next, seed);
        let at = 21803;
        assert!(high.join(&low, at, 42000));
        for _ in 0..at {
            low.next_sample();
        }
        let out = (0..38000).map(|_| high.next_sample()).collect::<Vec<_>>();
        assert!((low.next_sample() - out[0]).abs() < 0.002);
        out
    };
    let out = perform(100, 100, 118);
    assert_eq!(out, perform(100, 100, 118));
    assert_ne!(out, perform(100, 100, 104));
    let muted = power(&out[1800..3500]);
    let sustained = power(&out[10000..18000]);
    assert!(muted < sustained * 0.62, "{muted} {sustained}");
    let bright = |v: &[f32]| upper(v) / power(v);
    assert!(bright(&out[1800..3500]) > bright(&out[10000..18000]) * 1.8);
    assert!(sustained > 0.125);
    for (a, b) in [(0, 85), (90, 0), (33, 74)] {
        assert!(perform(a, b, 91).iter().all(|v| v.abs() < 0.98));
    }
}

#[test]
fn contact_plays_dynamically_and_stops_without_a_stuck_tail() {
    for key in [22, 29, 41, 58, 79] {
        let take = |v| {
            let mut voice = sound(key, v, 100, 8888);
            let a: Vec<_> = (0..67000)
                .map(|_| {
                    let [l, r] = voice.next_frame();
                    assert_eq!(l, r);
                    l
                })
                .collect();
            voice.release();
            for _ in 0..6000 {
                voice.next_frame();
            }
            assert!(voice.finished());
            assert_eq!(voice.next_frame(), [0., 0.]);
            a
        };
        let x = take(0.79);
        assert!(power(&x[37000..65000]) > 0.11);
        assert!(power(&x) > 1.5 * power(&take(0.38)));
        assert!(power(&take(0.)) == 0.);
        assert!(upper(&x[2500..9500]) > upper(&x[42000..58000]));
    }
    for rate in [8000, 11025, 44100, 96000, 192000, 384000] {
        for key in [0, 41, 88, 127] {
            let mut a = Voice::voiced(
                preset("picked-bass").unwrap(),
                key,
                1.,
                rate,
                66,
                Voicing {
                    string_contact: 100,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!((0..rate / 8).all(|_| a.next_sample().abs() <= 1.));
        }
    }
}
