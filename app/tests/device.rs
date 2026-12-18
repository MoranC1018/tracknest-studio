use tracknest::{capture::Capture, device::*, project::*, render::Renderer};
fn score() -> Project {
    let mut p = Project::new();
    let b = p.add(Block::notes(
        "Soft",
        "soft-keys",
        BAR,
        vec![Note::new(65, 0, PPQ)],
    ));
    let t = p.add_track(0, "Keys").unwrap();
    p.place(t, b, 0).unwrap();
    p
}
#[test]
fn controlled_playback_uses_exact_offline_samples_at_session_rate() {
    let p = score();
    let mut r = Renderer::new(&p, 0).unwrap();
    let mut expected = vec![[0.; 2]; r.end as usize];
    r.fill(&mut expected).unwrap();
    let actual = rehearse(&p, 48000, 257).unwrap();
    assert_eq!(actual, expected);
    let smaller = rehearse(&p, 44100, 141).unwrap();
    assert_eq!(smaller.len(), 110250);
    assert!(smaller.iter().flatten().any(|x| x.abs() > 0.01));
    assert_eq!(smaller, rehearse(&p, 44100, 512).unwrap());
    assert!(rehearse(&p, 0, 512).is_err());
}
#[test]
fn capture_is_gated_stops_cleanly_and_keeps_partial_audio() {
    let c = Capture::new(48000, 10, 2000).unwrap();
    c.push(&[1f32; 64], 1);
    assert_eq!(c.position(), 0);
    c.arm();
    c.push(&[0.75; 20], 2);
    c.push(&[0.125; 128], 2);
    let a = c.finish().unwrap();
    assert_eq!(a.frames, 64);
    assert_eq!(a.reader().unwrap().get(0).unwrap(), [0.125; 2]);
    c.push(&[0.8; 25], 1);
    assert_eq!(c.position(), 74);
}
#[test]
fn cue_grid_follows_the_session_tempo_and_has_no_room_in_exports() {
    let mut p = score();
    p.tempos.push(Tempo {
        at: PPQ * 2,
        bpm: 120000,
    });
    let (lead, duration) = record_range(&p, 2 * PPQ, 2).unwrap();
    assert_eq!(lead, 96000);
    assert_eq!(duration, 192000);
    assert!(record_range(&p, 0, 0).is_err());
}

#[test]
fn loop_wraps_on_the_sample_and_preserves_fractional_phase_across_callbacks() {
    let mut p = score();
    p.tempos.push(Tempo {
        at: PPQ * 2 + 17,
        bpm: 123456,
    });
    let frames = p.frame(BAR);
    let samples = (0..frames)
        .map(|i| ((i % 97) as f32 - 48.) / 240.)
        .collect();
    let source = p
        .add_audio("Pulse", Asset::mono(samples, RATE).unwrap())
        .unwrap();
    let t = p.add_track(0, "Dry pulse").unwrap();
    p.place(t, source, 0).unwrap();
    let mut score = Renderer::new(&p, 0).unwrap();
    let mut raw = vec![[0.; 2]; score.end as usize];
    score.fill(&mut raw).unwrap();
    let start = PPQ - 173;
    let first = p.frame(start) as usize;
    let cycle = &raw[first..];
    let length = cycle.len() as u64;
    let passes = 4;
    for rate in [48000_u32, 44100] {
        let run = rehearse_loop(&p, rate, 243, start, passes).unwrap();
        let hz = u64::from(rate);
        assert_eq!(
            run.len() as u64,
            (length * passes * hz).div_ceil(u64::from(RATE))
        );
        for (i, sample) in run.iter().enumerate() {
            let pos = (i as u64) * u64::from(RATE);
            let n = pos / hz;
            let frac = (pos % hz) as f32 / hz as f32;
            let a = cycle[(n % length) as usize];
            let b = cycle[((n + 1) % length) as usize];
            let expected = std::array::from_fn(|c| a[c] + frac * (b[c] - a[c]));
            assert_eq!(*sample, expected, "frame {i} at {rate}");
        }
        assert_eq!(run, rehearse_loop(&p, rate, 1024, start, passes).unwrap());
    }
    assert!(rehearse_loop(&p, RATE, 1024, BAR, 2).is_err());
    assert!(rehearse_loop(&p, RATE, 1024, 0, 0).is_err());
}

#[test]
fn a_wet_send_decays_over_the_wrap_without_an_extra_second_of_silence() {
    let mut p = Project::new();
    let mut impulse = vec![0.; 24000];
    impulse[23000] = 0.5;
    let sound = p
        .add_audio("Impulse", Asset::mono(impulse, RATE).unwrap())
        .unwrap();
    let t = p.add_track(0, "Return check").unwrap();
    p.track_mut(t).unwrap().mix.send = 1.;
    p.place(t, sound, 0).unwrap();
    let out = rehearse_loop(&p, RATE, 317, 0, 2).unwrap();
    assert_eq!(out.len(), 48000);
    assert!(out[23000][0] > 0.1);
    assert!(
        out[35000][0] > 0.03,
        "the 250 ms return must ring into pass two"
    );
    assert!(out[47000][0] > 0.1);
}
