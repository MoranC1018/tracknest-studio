use tracknest::{
    capture::{Capture, InputRoute as Route},
    project::Asset,
};
fn frame(src: &Asset, t: u64) -> [f32; 2] {
    src.reader().unwrap().get(t).unwrap()
}
#[test]
fn opposite_inputs_survive_the_count_in_and_keep_different_signed_zeros() {
    let c = Capture::routed(44100, 3, 4, 4, Route::Stereo(3, 1)).unwrap();
    c.push(&[0.9f32; 80], 4);
    assert_eq!(c.position(), 0);
    c.arm();
    c.push(&[1.25f32; 8], 4);
    c.push(
        &[
            1.2f32,
            1.25,
            1.2,
            1.2,
            f32::NAN,
            -0.4,
            3.0,
            0.4,
            1.0,
            -0.,
            -3.0,
            0.0,
        ],
        4,
    );
    let interim = c.level();
    assert_eq!(
        (interim.frames, interim.capacity, interim.rate),
        (2, 4, 44100)
    );
    assert!(!interim.invalid && !interim.clipped);
    c.push(
        &[0., 0.2f32, 0., 0.9, 0., 0.3, 0., 0.7, 0., 1.5, 0., 1.5],
        4,
    );
    assert!(c.done());
    let l = c.channel_level(0).unwrap();
    let r = c.channel_level(1).unwrap();
    assert!(c.channel_level(2).is_none());
    assert_eq!((l.peak, r.peak), (0.9, 0.4));
    assert!(!l.clipped && !r.invalid && !r.clipped);
    assert!((l.rms - ((0.16f32 + 0.81 + 0.49) / 4.).sqrt()).abs() < 1e-6);
    assert!((r.rms - ((0.16f32 + 0.04 + 0.09) / 4.).sqrt()).abs() < 1e-6);
    assert_eq!(c.channel_envelope(0, 50).unwrap(), vec![0.9]);
    assert_eq!(c.channel_envelope(1, 50).unwrap(), vec![0.4]);
    let a = c.finish().unwrap();
    assert_eq!((a.frames, a.rate, a.channels), (4, 44100, 2));
    let expected = Asset::pcm(
        vec![[0.4, -0.4], [0., -0.], [0.9, 0.2], [0.7, 0.3]],
        44100,
        2,
    )
    .unwrap();
    assert_eq!(expected.hash().unwrap(), a.hash().unwrap());
    c.push(&[1.0f32; 4], 4);
    assert_eq!(c.position(), 7);
}
#[test]
fn select_one_without_the_adjacent_voice_or_its_meter_and_keep_the_mix_option() {
    let input = [f32::NAN, 0.2, 1.1, 0.3, -0.5, 0.6];
    let mono = Capture::routed(48000, 0, 100, 3, Route::Mono(1)).unwrap();
    mono.arm();
    mono.push(&input, 3);
    assert!(mono.channel_level(1).is_none());
    assert!(!mono.level().invalid && !mono.level().clipped);
    let a = mono.finish().unwrap();
    assert_eq!((a.frames, a.channels), (2, 1));
    assert_eq!(frame(&a, 0), [0.2; 2]);
    assert_eq!(frame(&a, 1), [-0.5; 2]);
    let mix = Capture::routed(48000, 0, 10, 2, Route::Mix).unwrap();
    mix.arm();
    mix.push(&[0.5f32, -0.5, -0.75, 0.5], 2);
    let a = mix.finish().unwrap();
    assert_eq!(a.channels, 1);
    assert_eq!(a.mono_region(0, 2).unwrap(), [0., -0.125]);
}
#[test]
fn integer_pair_across_waveform_columns_and_partial_stop() {
    let c = Capture::routed(8000, 29, 802, 3, Route::Stereo(0, 2)).unwrap();
    c.arm();
    let mut x = vec![0_i16; 3 * 812];
    x[3 * 29] = 8192;
    x[3 * 808 + 2] = -16384;
    x[3 * 811 + 2] = 8192;
    for q in x.chunks(3 * 37) {
        c.push(q, 3)
    }
    let l = c.channel_envelope(0, 5000).unwrap();
    let r = c.channel_envelope(1, 5000).unwrap();
    assert_eq!((l[0], l[9], r[0], r[9]), (0.25, 0., 0., 0.5));
    let a = c.finish().unwrap();
    assert_eq!(a.frames, 783);
    assert_eq!(frame(&a, 782), [0., 0.25]);
}
#[test]
fn overrange_and_invalid_are_isolated_to_the_faulty_input() {
    let c = Capture::routed(96000, 1, 3, 2, Route::Stereo(0, 1)).unwrap();
    c.arm();
    c.push(&[1.2f32, 1.2, 1.25, -0.125, f32::NAN, 0.25, 99., 0.5], 2);
    let a = c.channel_level(0).unwrap();
    let b = c.channel_level(1).unwrap();
    assert!(a.invalid && a.clipped && c.level().clipped);
    assert!(!b.invalid && !b.clipped);
    let audio = c.finish().unwrap();
    assert_eq!(frame(&audio, 0), [1.25, -0.125]);
    assert_eq!(frame(&audio, 1), [0., 0.25]);
    assert_eq!(frame(&audio, 2), [0., 0.5]);
}
#[test]
fn bad_routes_and_layout_changes_never_fall_back_to_another_microphone() {
    for route in [
        Route::Mono(3),
        Route::Stereo(1, 1),
        Route::Stereo(0, 3),
        Route::Stereo(usize::MAX, 0),
    ] {
        assert!(Capture::routed(48000, 0, 10, 3, route).is_err());
    }
    assert!(Capture::routed(48000, 0, 10, 0, Route::Mix).is_err());
    let c = Capture::routed(44100, 0, 100, 4, Route::Stereo(3, 1)).unwrap();
    c.arm();
    c.push(&[0.5f32; 6], 2);
    assert_eq!(c.position(), 0);
    assert!(c.level().invalid && c.finish().is_err());
}

#[test]
fn layout_changes_preserve_completed_frames_and_end_the_take() {
    let c = Capture::routed(48000, 1, 100, 2, Route::Stereo(0, 1)).unwrap();
    c.arm();
    c.push(&[0.5f32, 0.5, -0.2, 0.4], 2);
    c.push(&[0.99f32], 2);
    c.push(&[0.12f32, 0.74], 2);
    assert!(c.done() && c.level().invalid);
    let a = c.finish().unwrap();
    assert_eq!((a.frames, frame(&a, 0)), (1, [-0.2, 0.4]));
}
