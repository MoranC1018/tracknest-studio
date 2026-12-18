use looproom_instruments::*;
#[test]
fn presets_are_distinct_bounded_and_repeatable() {
    let mut prior = Vec::new();
    for p in &PRESETS {
        let mut a = Voice::new(p, 60, 0.8, 48000, 42).unwrap();
        let mut b = a.clone();
        let mut sig = Vec::new();
        let mut peak = 0f32;
        for i in 0..9600 {
            let s = a.next_sample();
            assert_eq!(s, b.next_sample());
            assert!(s.is_finite() && s.abs() <= 1.);
            peak = peak.max(s.abs());
            if i % 127 == 0 {
                sig.push((s * 10000.) as i32);
            }
        }
        assert!(peak > 0.025);
        assert!(!prior.contains(&sig));
        prior.push(sig);
        a.release();
        for _ in 0..48000 {
            a.next_sample();
        }
        assert!(a.finished());
    }
    assert!(PRESETS.len() >= 24);
}
#[test]
fn picker_keeps_each_instrument_family_together() {
    let mut groups = Vec::new();
    for preset in PRESETS {
        if groups.last() != Some(&preset.family) {
            assert!(
                !groups.contains(&preset.family),
                "duplicate heading for {}",
                preset.id
            );
            groups.push(preset.family);
        }
    }
}
#[test]
fn rates_and_velocity() {
    assert!(Voice::new(&PRESETS[0], 60, 1., 0, 0).is_none());
    let mut v = Voice::new(&PRESETS[0], 127, f32::NAN, 8000, 0).unwrap();
    assert_eq!(v.next_sample(), 0.);
}
