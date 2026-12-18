//! A rehearsal returns to the chosen In before reading the first frame at Out.
use super::*;
fn song(samples: Vec<f32>) -> (Project, Id) {
    let mut p = Project::new();
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120000,
    });
    let a = p
        .add_audio("Guide", Asset::mono(samples, RATE).unwrap())
        .unwrap();
    let t = p.add_track(0, "Line").unwrap();
    p.place(t, a, 0).unwrap();
    (p, t)
}

#[test]
fn marked_repeat_does_not_borrow_from_the_next_line_or_round_each_pass() {
    let start = 119431;
    let end = 120024;
    let mut samples = vec![0.; 132000];
    for (n, sample) in samples.iter_mut().enumerate().take(end).skip(start) {
        *sample = ((n * 29) % 71) as f32 * 0.009 - 0.3;
    }
    samples[start - 1] = 0.99;
    samples[end] = -0.99;
    let (p, _) = song(samples);
    let span = Excerpt {
        start: start as u64,
        end: end as u64,
    };
    let cycle = rehearse_window(&p, span.start..span.end, RATE, 173).unwrap();
    assert_eq!(cycle.len(), 593);
    let passes = 39;
    for hz in [44100_u32, 48000, 96000] {
        let audio = rehearse_marked(&p, span, hz, 121, passes).unwrap();
        let rate = u64::from(hz);
        let len = (span.end - span.start) * passes;
        assert_eq!(audio.len() as u64, (len * rate).div_ceil(u64::from(RATE)));
        let mismatch = audio.iter().enumerate().find_map(|(i, &sample)| {
            let n = i as u64 * u64::from(RATE);
            let j = (n / rate) as usize % cycle.len();
            let f = (n % rate) as f32 / rate as f32;
            let (l, r) = (cycle[j], cycle[(j + 1) % cycle.len()]);
            let want = std::array::from_fn(|c| l[c] + (r[c] - l[c]) * f);
            (sample != want).then_some((i, sample, want))
        });
        assert_eq!(mismatch, None, "{hz} Hz");
        let other = rehearse_marked(&p, span, hz, 1024, passes).unwrap();
        assert!(other == audio, "callback size changed output at {hz} Hz");
    }
}
#[test]
fn a_mark_inside_a_sounding_note_restores_the_notes_phase() {
    let mut p = Project::new();
    let keys = p.add(Block::notes(
        "Keys",
        "nylon-pluck",
        BAR,
        vec![Note::new(63, 0, 2 * PPQ), Note::new(67, PPQ / 2, PPQ)],
    ));
    let t = p.add_track(0, "Track").unwrap();
    p.place(t, keys, 0).unwrap();
    let span = Excerpt {
        start: 7713,
        end: 15921,
    };
    let one = rehearse_window(&p, span.start..span.end, RATE, 238).unwrap();
    assert!(one[0][0].abs() > 0.0001);
    let run = rehearse_marked(&p, span, RATE, 1000, 4).unwrap();
    assert!(run.chunks(one.len()).all(|x| x == one.as_slice()));
}
#[test]
fn a_marked_delay_is_not_cleared_at_out_and_only_the_interior_hit_repeats() {
    let mut samples = vec![0.; 60000];
    samples[19999] = 0.55;
    samples[20000] = -0.5;
    let (mut p, t) = song(samples);
    p.track_mut(t).unwrap().mix.send = 1.;
    let span = Excerpt {
        start: 4000,
        end: 20000,
    };
    let run = rehearse_marked(&p, span, RATE, 73, 3).unwrap();
    assert_eq!(run.len(), 48000);
    assert_eq!(run[16000], [0.; 2]);
    assert!(run[15999][0] > 0.1 && run[31999][0] > 0.1);
    assert!(
        run[27999][0] > 0.01,
        "the delay should cross the loop boundary"
    );
}
#[test]
fn dropping_loop_continues_into_the_next_section_and_only_one_final_tail() {
    let mut samples = vec![0.; 41319];
    samples[4003] = 0.4;
    samples[20004] = -0.5;
    samples[41318] = 0.7;
    let (p, _) = song(samples);
    let span = Excerpt {
        start: 4003,
        end: 20004,
    };
    let pipe = Pipe::new(RATE);
    pipe.repeat.store(true, Release);
    let mut a = Window::cycle(&p, span)
        .unwrap()
        .adapter(&p, RATE, &pipe)
        .unwrap()
        .unwrap();
    let mut run = vec![];
    let mut block = [0.; 482];
    loop {
        while !pipe.eof.load(Acquire) && pipe.queue.len() < 2250 {
            a.pump(&pipe).unwrap();
        }
        let n = 241.min(pipe.queue.len());
        if n == 0 {
            break;
        }
        pipe.output::<f32>(&mut block[..n * 2], 2, &mut Transfer::default());
        run.extend_from_slice(block[..n * 2].as_chunks::<2>().0);
        let time = run.len() as u64;
        let period = span.end - span.start;
        assert_eq!(pipe.playhead(time), time - (time / period).min(2) * period);
        if time > 2 * period + 1000 {
            pipe.repeat.store(false, Release);
        }
        assert!(time < 142000);
    }
    let period = 16001;
    assert_eq!(pipe.starved.load(Acquire), 0);
    assert_eq!(run.len(), 41319 - 4003 + 2 * period + PLAY_TAIL as usize);
    assert!(run[0][0] > 0.1 && run[period] == run[0] && run[2 * period] == run[0]);
    assert!(run[3 * period][0] < -0.15);
    let end = run.len() - PLAY_TAIL as usize;
    assert!(run[end - 1][0] > 0.2 && run[end..].iter().all(|&x| x == [0.; 2]));
}
#[test]
fn one_frame_loops_do_not_grow_the_duration_and_invalid_ranges_never_start() {
    let mut samples = vec![0.4; 2000];
    samples[16] = -0.7;
    let (p, _) = song(samples);
    let one = Excerpt { start: 15, end: 16 };
    let run = rehearse_marked(&p, one, 44100, 127, 5000).unwrap();
    assert_eq!(run.len(), 4594);
    assert!(run.iter().all(|x| *x == run[0]));
    for (start, end) in [(5, 5), (7, 3), (15, 2001), (0, u64::MAX)] {
        assert!(Window::cycle(&p, Excerpt { start, end }).is_err());
    }
    for passes in [0, u64::MAX] {
        assert!(rehearse_marked(&p, one, RATE, 127, passes).is_err());
    }
    assert!(rehearse_marked(&p, one, 0, 127, 1).is_err());
    assert!(rehearse_marked(&p, one, RATE, 0, 1).is_err());
}
