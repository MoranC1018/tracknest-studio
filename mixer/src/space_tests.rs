use super::*;

fn room(decay: f32, pre: f32, damping: f32) -> Vec<Stereo> {
    let mut r = Room::new(48000);
    r.configure(decay, pre, damping);
    (0..96000)
        .map(|i| r.wet(if i == 0 { [1., 0.] } else { [0.; 2] }))
        .collect()
}
fn energy(x: &[Stereo]) -> f64 {
    x.iter().flatten().map(|v| (*v as f64).powi(2)).sum()
}
#[test]
fn wet_has_no_dry_leak_and_predelay_is_sample_accurate() {
    let a = room(1.4, 0., 0.42);
    let b = room(1.4, 37., 0.42);
    let i = a.iter().position(|s| *s != [0.; 2]).unwrap();
    assert!(i > 0);
    assert!(b[..1776 + i].iter().all(|s| *s == [0.; 2]));
    assert_eq!(&b[1776..], &a[..a.len() - 1776]);
    assert!(
        a[4800..12000]
            .iter()
            .filter(|s| s[0].abs() > 1e-6 && s[1].abs() > 1e-6)
            .count()
            > 6000
    );
    assert!(a
        .iter()
        .all(|s| s.iter().all(|x| x.is_finite() && x.abs() < 1.)));
    let cross = a.iter().map(|s| s[0] as f64 * s[1] as f64).sum::<f64>();
    assert!(cross.abs() < energy(&a) * 0.3);
}
#[test]
fn decay_and_damping_change_the_tail_in_different_ways() {
    let short = room(0.45, 8., 0.2);
    let long = room(3., 8., 0.2);
    let dark = room(3., 8., 0.94);
    assert!(energy(&long[29000..]) > 100. * energy(&short[29000..]));
    let diff = |x: &[Stereo]| {
        x.windows(2)
            .map(|s| ((s[1][0] - s[0][0]) as f64).powi(2))
            .sum::<f64>()
            / energy(x)
    };
    assert!(diff(&dark[4000..]) < 0.5 * diff(&long[4000..]));
    assert!(energy(&long[82000..]) < 0.03 * energy(&long[3000..12000]));
}
#[test]
fn variable_delay_matches_fixed_delay_then_follows_the_requested_tap() {
    let mut old = Delay::new(48000, 250., 0.25);
    let mut d = Echo::new(48000);
    for i in 0..60000 {
        let input = if i % 921 == 0 { [0.4, -0.125] } else { [0.; 2] };
        assert_eq!(old.wet(input), d.wet(input, 12000., 0.25));
    }
    d.clear();
    assert_eq!(d.wet([1., 0.], 8., 0.), [0.; 2]);
    for _ in 1..6 {
        d.wet([0.; 2], 8., 0.);
    }
    assert_eq!(d.wet([0.; 2], 6.5, 0.), [0.5, 0.]);
    assert_eq!(d.wet([0.; 2], 7., 0.), [1., 0.]);
}
#[test]
fn changing_rate_and_extreme_parameters_cannot_poison_the_mix() {
    for rate in [8000, 44100, 96000] {
        let mut room = Room::new(rate);
        let mut echo = Echo::new(rate);
        room.configure(f32::NAN, f32::INFINITY, -1.);
        for i in 0..rate {
            let x = if i == 0 { [1., f32::NAN] } else { [0.; 2] };
            let wet = room.wet(x);
            assert!(wet.into_iter().all(f32::is_finite));
            assert!(echo.wet(wet, f64::NAN, 1.5).into_iter().all(f32::is_finite));
        }
        room.clear();
        for _ in 0..rate / 4 {
            assert_eq!(room.wet([0.; 2]), [0.; 2]);
        }
    }
}
