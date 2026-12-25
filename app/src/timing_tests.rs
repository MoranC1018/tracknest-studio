//! The test source is rendered by the ordinary arrangement and output queue.
//! All fixtures stay in memory and use a fixed seed for the input noise.
use super::*;
use crate::device;

fn at(src: &[[f32; 2]], pos: f64) -> f32 {
    if pos < 0. || pos >= src.len() as f64 - 1. {
        return 0.;
    }
    let f = pos.floor() as usize;
    let t = (pos - f as f64) as f32;
    src[f][0] * (1. - t) + src[f + 1][0] * t
}
fn generated(output: u32, input: u32, shift: f64, drift: f64, pair: bool) -> Asset {
    let src = device::rehearse_window(&score().unwrap(), 0..FRAMES, output, 173).unwrap();
    let mut seed = 13u32;
    let v = (0..6 * input)
        .map(|i| {
            let t = i as f64 / input as f64;
            let cue = at(
                &src,
                (t - (shift + t * drift / 6.) / 48000.) * output as f64,
            );
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed as f32 / u32::MAX as f32 - 0.5) * 0.0006;
            let x = cue * 0.63 + white + 0.003;
            [x, if pair { -0.7 * cue + white - 0.0006 } else { x }]
        })
        .collect();
    Asset::pcm(v, input, if pair { 2 } else { 1 }).unwrap()
}
fn samples(raw: &mut Asset) -> &mut Vec<[f32; 2]> {
    let Content::Pcm(a) = &mut raw.data else {
        unreachable!()
    };
    std::sync::Arc::make_mut(a)
}
#[test]
fn quiet_reference_has_exactly_five_separated_pulses_on_both_outputs() {
    let p = score().unwrap();
    assert_eq!(p.song_frames(), 288000);
    assert_eq!(FRAMES, 288000);
    let frames = device::rehearse_window(&p, 0..FRAMES, 48000, 257).unwrap();
    let mut loud = 0.0f32;
    for (i, [l, r]) in frames.iter().copied().enumerate() {
        assert_eq!(l, r);
        loud = loud.max(l.abs());
        if !(28_800..30_336).contains(&(i % 57_600)) {
            assert_eq!(l, 0.);
        }
    }
    for part in frames.as_chunks::<57600>().0 {
        assert!(part.iter().filter(|x| x[0].abs() > 0.002).count() > 750);
    }
    assert!((0.010..=0.031623).contains(&loud), "{loud}");
}
#[test]
fn signed_offset_in_project_frames_despite_resampling_noise_and_reversed_wiring() {
    for (output, input, shift, pair) in [
        (48_000, 44_100, 2_519, true),
        (44_100, 48_000, -741, false),
        (96_000, 96_000, 0, false),
        (48_000, 192_000, 21_000, false),
        (48_000, 8_000, -18961, false),
        (48_000, 8_000, 1443, false),
        (8_000, 48_000, 1443, false),
        (48_000, 12_501, 1440, false),
    ] {
        let raw = generated(output, input, shift as f64, 0., pair);
        let check = measure(&raw).unwrap_or_else(|e| panic!("{input} Hz / {shift} frames: {e}"));
        let tolerance = 48_000_i64.div_euclid(i64::from(input)).max(1);
        assert!(
            (check.offset - shift).abs() <= tolerance,
            "{check:?} vs {shift} @ {input}"
        );
        assert!(check.spread <= 2 * tolerance && check.drift.abs() <= 2 * tolerance);
        assert_eq!(check.inverted, [false, pair]);
        assert!(check.minimum >= 0.75);
    }
}
#[test]
fn a_slowly_changing_clock_is_reported_and_an_unstable_clock_is_rejected() {
    let ok = measure(&generated(44100, 48000, 340., 15., false)).unwrap();
    assert!((ok.offset - 347).abs() <= 1);
    assert!((ok.drift - 12).abs() <= 2);
    assert!(ok.spread >= 10);
    let bad = generated(48000, 44100, 720., -480., false);
    assert!(measure(&bad).unwrap_err().contains("drift"));
}
#[test]
fn no_result_for_silence_dc_noise_corruption_incomplete_or_out_of_window_data() {
    let mut raw = generated(48000, 48000, 0., 0., false);
    let mut clipped = raw.clone();
    samples(&mut clipped)[30][0] = -1.;
    assert!(measure(&clipped).is_err());
    samples(&mut clipped)[30][0] = f32::NAN;
    assert!(measure(&clipped).is_err());
    raw.frames -= 1;
    assert!(measure(&raw).is_err());
    raw.frames += 1;
    samples(&mut raw)[140000..150000].fill([0.; 2]);
    assert!(measure(&raw).is_err());
    for level in [0., 0.12] {
        samples(&mut raw).fill([level; 2]);
        assert!(measure(&raw).is_err());
    }
    assert!(measure(&generated(48000, 48000, 25_000., 0., false)).is_err());
}
#[test]
fn ambiguous_echo_mismatched_channels_and_polarity_changes_block_a_suggestion() {
    let good = generated(48000, 48000, 400., 0., true);
    let mut echo = good.clone();
    let e = samples(&mut echo);
    for i in (9000..e.len()).rev() {
        e[i][0] += e[i - 9000][0] * 0.90;
    }
    assert!(measure(&echo).unwrap_err().contains("return"));
    let mut split = good.clone();
    let v = samples(&mut split);
    for i in (117..v.len()).rev() {
        v[i][1] = v[i - 117][1];
    }
    assert!(measure(&split).unwrap_err().contains("channels"));
    let mut flipped = good;
    for x in &mut samples(&mut flipped)[140000..150000] {
        x[0] = -x[0]
    }
    assert!(measure(&flipped).is_err());
}
