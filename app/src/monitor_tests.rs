use super::*;

fn listen(p: &Pipe, t: &mut Transfer, frame: Stereo, n: usize) -> Vec<Stereo> {
    for _ in 0..n {
        p.queue.push(frame).unwrap();
    }
    p.ready.store(true, Release);
    let mut out = vec![0.75f32; n * 2];
    p.output(&mut out, 2, t);
    out.as_chunks::<2>().0.to_owned()
}
#[test]
fn a_quiet_start_applies_to_the_first_sample_and_never_boosts() {
    for (db, scale) in [(-1000, 0.001), (-20, 0.1), (0, 1.), (24, 1.)] {
        let p = Pipe::new(RATE);
        p.monitor(Monitor {
            level_db: db,
            ..Default::default()
        });
        let f = listen(&p, &mut Transfer::default(), [0.8, -0.45], 4);
        for [l, r] in f {
            assert!(
                (l - 0.8 * scale).abs() < 1e-7 && (r + 0.45 * scale).abs() < 1e-7,
                "level {db} got {l} {r}"
            );
        }
    }
    let p = Pipe::new(RATE);
    let f = listen(&p, &mut Transfer::default(), [-0., 0.375], 1);
    assert_eq!(f[0].map(f32::to_bits), [-0.0f32, 0.375].map(f32::to_bits));
}
#[test]
fn a_preselected_mute_still_arms_and_preserves_every_dry_sample() {
    let p = Pipe::new(RATE);
    let c = Arc::new(Capture::new(RATE, 1, 4).unwrap());
    let mut t = Transfer {
        arm: Some(c.clone()),
        ..Default::default()
    };
    p.monitor(Monitor {
        muted: true,
        ..Default::default()
    });
    c.push(&[0.8f32; 8], 1);
    let mut pad = [1.; 16];
    p.output(&mut pad, 2, &mut t);
    c.push(&[0.3f32; 8], 1);
    assert_eq!(c.position(), 0);
    let heard = listen(&p, &mut t, [1.25, -0.4], 5);
    assert_eq!(heard, vec![[0.; 2]; 5]);
    let take = [0.28125f32, -0.0, 0.4375, -0.02];
    c.push(&[0.75f32], 1);
    c.push(&take, 1);
    let asset = c.finish().unwrap();
    let mut rd = asset.reader().unwrap();
    for (i, x) in take.into_iter().enumerate() {
        assert_eq!(rd.get(i as u64).unwrap()[0].to_bits(), x.to_bits());
    }
    assert_eq!(
        p.report(RATE).hot_frames,
        5,
        "hot mix measured upstream of mute"
    );
    assert_eq!(p.report(RATE).delivered_frames, 5);
}
#[test]
fn mono_averages_each_channel_and_cancels_opposite_polarity_before_hardware() {
    let p = Pipe::new(RATE);
    let mut t = Transfer::default();
    p.monitor(Monitor {
        mono: true,
        ..Default::default()
    });
    for (sample, sum) in [
        ([0.8, 0.], 0.4),
        ([0., -0.5], -0.25),
        ([-0.75, 0.75], 0.),
        ([0.8, 0.8], 0.8),
    ] {
        assert_eq!(listen(&p, &mut t, sample, 1)[0], [sum; 2]);
    }
}
#[test]
fn fades_span_callbacks_change_direction_and_mute_overrides_the_ramp() {
    for hz in [8000, 44100, 48000, 96000, 192000] {
        let p = Pipe::new(hz);
        let mut t = Transfer::default();
        let aim = Monitor {
            level_db: -20,
            ..Default::default()
        };
        let n = hz.div_ceil(200) as usize;
        let a = listen(&p, &mut t, [1., 0.], 1);
        assert_eq!(a[0], [1., 0.]);
        p.monitor(aim);
        let mut b = listen(&p, &mut t, [1., 0.], 11);
        b.extend(listen(&p, &mut t, [1., 0.], n - 11));
        assert!(b[0][0] > 0.96 && b.windows(2).all(|x| x[0][0] > x[1][0]));
        assert_eq!(b[n - 1], [0.1, 0.]);
        p.monitor(Monitor::default());
        let partial = listen(&p, &mut t, [1., 0.], n / 2).last().unwrap()[0];
        assert!((0.53..0.56).contains(&partial));
        p.monitor(aim);
        let turned = listen(&p, &mut t, [1., 0.], 1)[0][0];
        assert!(turned < partial && turned > partial - 0.03);
        p.monitor(Monitor { muted: true, ..aim });
        assert_eq!(listen(&p, &mut t, [1., 0.], 2), vec![[0.; 2]; 2]);
        p.monitor(Monitor {
            mono: true,
            ..Monitor::default()
        });
        let unmuted = listen(&p, &mut t, [1., 0.], n);
        assert!(unmuted[0][0] > 0. && unmuted[0][0] < 0.02);
        assert_eq!(unmuted[n - 1], [0.5, 0.5]);
    }
}
