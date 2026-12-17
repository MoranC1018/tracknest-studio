use super::*;

#[test]
fn startup_an_interruption_spanning_callbacks_and_eof_are_distinct() {
    let p = Pipe::new(44100);
    let mut sink = Transfer::default();
    let mut b = [1.0_f32; 12];
    p.output(&mut b, 2, &mut sink);
    assert_eq!(b, [0.; 12]);
    p.ready.store(true, Release);
    p.queue.push([0., 0.]).unwrap();
    p.queue.push([1.3, -0.2]).unwrap();
    p.output(&mut b[..10], 2, &mut sink); // 2 real + 3 short
    assert_eq!(b[..4], [0., 0., 1., -0.2]);
    p.output(&mut b[..8], 2, &mut sink); // 4 short (same gap)
    p.queue.push([f32::NAN, -0.25]).unwrap();
    p.queue.push([0.25, -0.25]).unwrap();
    p.output(&mut b[..6], 2, &mut sink); // 2 consumed + 1 short
    assert_eq!(b[..6], [0., 0., 0.25, -0.25, 0., 0.]);
    p.queue.push([1., -1.]).unwrap();
    p.eof.store(true, Release);
    p.output(&mut b, 2, &mut sink); // 1 real + 5 padded
    let expected = PlaybackReport {
        sample_rate: 44100,
        channels: 2,
        callbacks: 5,
        largest_buffer: 6,
        startup_silence: 6,
        delivered_frames: 5,
        end_padding: 5,
        missing_frames: 8,
        starved_buffers: 3,
        longest_gap: 7,
        first_gap_after: Some(2),
        hot_frames: 1,
        invalid_frames: 1,
    };
    assert_eq!(p.report(44100), expected);
    p.stop.store(true, Release);
    p.output(&mut b, 2, &mut sink);
    assert_eq!(b, [0.; 12]);
    assert_eq!(p.report(44100), expected);
}
#[test]
fn channel_conversion_never_leaks_to_other_outputs_or_counts_half_a_frame() {
    let p = Pipe::new(RATE);
    let mut sink = Transfer::default();
    p.ready.store(true, Release);
    for f in [[-2., 2.], [-1., 1.], [0.5, 0.], [0.5, -0.5]] {
        p.queue.push(f).unwrap();
    }
    let mut surround = [999u16; 11];
    p.output(&mut surround, 4, &mut sink);
    assert_eq!(
        surround,
        [0, 65535, 32768, 32768, 0, 65535, 32768, 32768, 32768, 32768, 32768]
    );
    let r = p.report(RATE);
    assert_eq!(
        (
            r.channels,
            r.delivered_frames,
            r.hot_frames,
            r.missing_frames
        ),
        (4, 2, 1, 0)
    );
    let mut mono = [1i16; 2];
    p.output(&mut mono, 1, &mut sink);
    assert_eq!(mono, [8192, 0]);
    assert_eq!(p.report(RATE).delivered_frames, 4);
}
#[test]
fn real_rate_conversion_counts_device_frames_including_the_last_fractional_frame() {
    let hz = 44100;
    let mut p = Project::new();
    let source = p
        .add_audio(
            "Quiet reference",
            Asset::mono(vec![0.12; 8001], RATE).unwrap(),
        )
        .unwrap();
    let track = p.add_track(0, "Listen").unwrap();
    p.place(track, source, 0).unwrap();
    let pipe = Pipe::new(hz);
    let mut a = Adapter::new(Renderer::new(&p, 0).unwrap(), hz, 0, 8001).unwrap();
    let mut b = [0i32; 514];
    let mut sink = Transfer::default();
    while !(pipe.eof.load(Acquire) && pipe.queue.is_empty()) {
        while !pipe.eof.load(Acquire) && (!pipe.ready.load(Acquire) || pipe.queue.len() < 257) {
            a.pump(&pipe).unwrap();
        }
        pipe.output(&mut b, 2, &mut sink);
    }
    let r = pipe.report(hz);
    let exact = (8001_u64 * 44100).div_ceil(48000);
    assert_eq!(
        (r.delivered_frames, r.end_padding),
        (exact, exact.next_multiple_of(257) - exact)
    );
    assert_eq!(
        (
            r.hot_frames,
            r.invalid_frames,
            r.missing_frames,
            r.startup_silence
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(r.callbacks, exact.div_ceil(257));
    assert_eq!(r.largest_buffer, 257);
}
