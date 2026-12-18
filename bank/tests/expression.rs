use looproom_instruments::*;

const SOUNDS: [&str; 22] = [
    "stage-kick",
    "rim-click",
    "live-snare",
    "loose-hat",
    "picked-bass",
    "air-clap",
    "air-lead",
    "unison-saw",
    "brass-saw",
    "drift-lead",
    "bright-upright",
    "paired-strings",
    "hammer-piano",
    "finger-bass",
    "steel-strings",
    "palm-mute",
    "drift-ensemble",
    "brush-snare",
    "frame-drum",
    "punch-kick",
    "wire-snare",
    "pedal-hat",
];

fn render(id: &str, v: f32, seed: u32) -> Vec<f32> {
    let p = preset(id).unwrap_or_else(|| panic!("Missing {id}"));
    let mut voice = Voice::new(
        p,
        if p.family == Family::Bass { 40 } else { 60 },
        v,
        48000,
        seed,
    )
    .unwrap();
    (0..36000).map(|_| voice.next_sample()).collect()
}
fn energy(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32
}
fn brightness(v: &[f32]) -> f32 {
    v.windows(2).map(|p| (p[0] - p[1]).powi(2)).sum::<f32>() / v.len() as f32 / energy(v)
}
#[test]
fn dynamics_change_timbre_and_repeated_attacks_stay_reproducible() {
    for id in SOUNDS {
        let light = render(id, 0.28, 91);
        let hard = render(id, 0.92, 91);
        assert_eq!(hard, render(id, 0.92, 91), "{id}");
        assert_ne!(hard, render(id, 0.92, 317), "{id} repeats");
        assert!(energy(&hard) > 3. * energy(&light), "{id} dynamics");
        assert!(
            brightness(&hard) > brightness(&light) * 1.08,
            "{id} spectrum {} vs {}",
            brightness(&hard),
            brightness(&light)
        );
        assert!(hard.iter().all(|x| x.is_finite() && x.abs() <= 1.));
    }
}
#[test]
fn palm_muting_shortens_the_ring_and_keeps_the_pick() {
    let a = render("steel-strings", 0.8, 79);
    let b = render("palm-mute", 0.8, 79);
    assert!(energy(&b[0..2400]) > 0.0001);
    assert!(energy(&a[18000..]) > 20. * energy(&b[18000..]));
}
#[test]
fn voices_release_quietly_even_at_low_rates() {
    for id in SOUNDS {
        for rate in [8000, 44100, 96000] {
            let mut v = Voice::new(preset(id).unwrap(), 67, 1., rate, 0).unwrap();
            for _ in 0..rate / 7 {
                let s = v.next_sample();
                assert!(s.is_finite() && s.abs() <= 1.);
            }
            v.release();
            for _ in 0..rate {
                let s = v.next_sample();
                assert!(s.is_finite() && s.abs() <= 1.);
            }
            assert!(v.finished(), "{id}");
            assert_eq!(v.next_sample(), 0.);
        }
    }
}
