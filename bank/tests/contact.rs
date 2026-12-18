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

#[test]
fn softer_plucks_let_the_initial_string_motion_settle_into_a_full_note() {
    // A light touch excites the winding first. The fundamental catches up
    // as the pick clears the string. Compare long windows over many cycles.
    for key in [35, 39, 45] {
        let played = |v| {
            let mut voice = sound(key, v, 100, 446);
            (0..16000).map(|_| voice.next_sample()).collect::<Vec<_>>()
        };
        let ratio = |x: &[f32]| power(&x[640..3600]) / power(&x[9600..15800]);
        let soft = ratio(&played(0.39));
        let firm = ratio(&played(0.71));
        assert!(
            soft < 0.87 && firm > soft * 1.12,
            "key {key}: {soft} vs {firm}"
        );
    }
}

#[test]
fn sliding_up_preserves_the_departure_before_the_finger_mutes_the_fret() {
    for (from, to) in [(27, 30), (29, 32), (34, 37)] {
        let mut note = sound(to, 0.69, 100, 193);
        let prev = sound(from, 0.69, 100, 1402);
        assert!(note.join(&prev, 66973, 40000));
        let x = (0..9500).map(|_| note.next_sample()).collect::<Vec<_>>();
        let held = power(&x[0..1440]);
        let muted = power(&x[2000..3400]);
        let full = power(&x[6800..9400]);
        assert!(
            held > full * 0.67 && muted < full * 0.46,
            "key {from}: held {held} muted {muted} full {full}"
        );
    }
}

#[test]
fn contact_keeps_some_pick_and_wire_detail_after_the_first_impact() {
    // The pick clearing the windings is audible above the strong, low
    // harmonic. Check for a short grainy tail, and that it dies away.
    for key in [26, 28, 31] {
        let mut note = sound(key, 0.69, 100, 900);
        let x = (0..61000).map(|_| note.next_sample()).collect::<Vec<_>>();
        let bite = |v: &[f32]| {
            let curvature: Vec<_> = v.windows(3).map(|a| a[2] + a[0] - 2. * a[1]).collect();
            power(&curvature) / power(v)
        };
        let first = bite(&x[3700..13800]);
        let tail = bite(&x[49000..60000]);
        assert!(
            first > 0.00060 && first > 2.1 * tail,
            "key {key}: first {first}, tail {tail}"
        );
    }
}

#[test]
fn a_light_fret_contact_has_a_quick_tap_before_the_swell() {
    // Curvature isolates the brief bright impact from a sustained sine.
    let detail = |v: &[f32]| {
        let d: Vec<_> = v.windows(3).map(|s| s[2] + s[0] - 2. * s[1]).collect();
        power(&d)
    };
    for key in [35, 41, 45] {
        let mut note = sound(key, 0.41, 100, 363);
        let x: Vec<_> = (0..8600).map(|_| note.next_sample()).collect();
        let first = detail(&x[..480]);
        let body = detail(&x[3000..8300]);
        assert!(
            first > body * 8. && first > 0.0006,
            "key {key}: tap {first}, body {body}"
        );
    }
}
