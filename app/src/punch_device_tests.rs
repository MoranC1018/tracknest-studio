use super::*;

#[test]
fn input_cuts_use_the_absolute_arm_time_including_a_fractional_pre_roll() {
    let rate = 44100;
    let lead = 3203;
    let length = 5204 * 3;
    let c = input_buffer(rate, 2, InputRoute::Stereo(0, 1), lead, length).unwrap();
    let end = ((lead + length) as f64 * rate as f64 / 48000.).round() as usize;
    assert_eq!(c.lead + c.level().capacity, end);
    c.arm();
    let mut incoming = vec![0.75f32; (end + 27) * 2];
    for i in c.lead..end {
        incoming[2 * i] = (i - c.lead) as f32 / end as f32;
        incoming[2 * i + 1] = -incoming[2 * i];
    }
    for b in incoming.chunks(137 * 2) {
        c.push(b, 2)
    }
    let a = c.finish().unwrap();
    assert_eq!(a.frames as usize, end - c.lead);
    let mut r = a.reader().unwrap();
    assert_eq!(r.get(0).unwrap(), [0., 0.]);
    assert_eq!(
        r.get(a.frames - 1).unwrap(),
        [incoming[end * 2 - 2], incoming[end * 2 - 1]]
    );
}

#[test]
fn a_regular_take_cannot_arm_past_the_song_limit() {
    let p = Project::new();
    assert!(record_range(&p, END, 1).is_err());
    assert!(record_range(&p, END - BAR, 1).is_ok());
}

use crate::{
    commands::Session,
    punch::{Lead, Punch},
};

fn window_song() -> (Session, crate::punch::Prepared) {
    let mut p = Project::new();
    let target = p
        .add_audio("Target", Asset::mono(vec![0.4; 10_000], RATE).unwrap())
        .unwrap();
    let mark = p.add_track(0, "Lead").unwrap();
    let id = p.place(mark, target, 0).unwrap();
    p.track_mut(mark).unwrap().clips[0].fade_out = 800;
    let backing = p
        .add_audio(
            "Guide",
            Asset::mono(
                (0..10_000)
                    .map(|i| ((i * 71 % 169) as f32 - 84.) / 512.)
                    .collect(),
                RATE,
            )
            .unwrap(),
        )
        .unwrap();
    let line = p.add_track(0, "Backing").unwrap();
    p.place(line, backing, 0).unwrap();
    // This second placement of the same block must remain in the monitor.
    p.place(line, target, 0).unwrap();
    let s = Session::from_project(p);
    let req = Punch {
        from: 3203,
        to: 8407,
        main: Some(id),
        passes: 3,
        lead: Lead::Backing,
    };
    let plan = req.prepare(&s).unwrap();
    (s, plan)
}

#[test]
fn backing_lead_in_preserves_the_original_until_in_then_only_the_target_drops_out() {
    let (s, plan) = window_song();
    let muted = s.p.tracks[0].clips[0].mute;
    let mut comparison = s.p.clone();
    comparison.tracks[0].clips[0].mute = true;
    let original = rehearse(&s.p, RATE, 128).unwrap();
    let backing = rehearse(&comparison, RATE, 128).unwrap();
    let mut expected = original[..3203].to_vec();
    for _ in 0..3 {
        expected.extend_from_slice(&backing[3203..8407]);
    }
    assert_ne!(backing[3203], original[3203]);
    let actual = rehearse_punch(&s, plan.request(), RATE, 173).unwrap();
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (a[0] - b[0]).abs() < 0.000001 && (a[1] - b[1]).abs() < 0.000001,
            "Unexpected guide sample {i} at pass seam {a:?} vs {b:?}"
        );
    }
    assert_eq!(s.p.tracks[0].clips[0].mute, muted);
    assert!(!s.dirty());
}

#[test]
fn resampling_keeps_one_phase_to_the_end_with_no_following_song_audio() {
    let (s, plan) = window_song();
    let dry = rehearse_punch(&s, plan.request(), RATE, 251).unwrap();
    for (hz, buffer) in [(8000, 37), (44100, 2048), (88200, 313), (192000, 127)] {
        let data = rehearse_punch(&s, plan.request(), hz, buffer).unwrap();
        assert_eq!(
            data.len(),
            (dry.len() * hz as usize).div_ceil(RATE as usize)
        );
        for (n, frame) in data.iter().enumerate() {
            let pos = n as f64 * f64::from(RATE) / f64::from(hz);
            let index = pos.floor() as usize;
            let a = dry[index];
            let b = dry.get(index + 1).copied().unwrap_or_default();
            for c in 0..2 {
                let want = a[c] + (b[c] - a[c]) * pos.fract() as f32;
                assert!(
                    (frame[c] - want).abs() < 0.000001,
                    "{hz} Hz output frame {n}"
                );
            }
        }
    }
}

#[test]
fn four_clicks_sound_once_and_silence_after_short_backing_advances_to_the_last_pass() {
    let s = Session::new();
    let mut req = Punch::at(&s.p, 0, 1).unwrap();
    req.to = 2251;
    req.passes = 4;
    let frames = rehearse_punch(&s, req, RATE, 353).unwrap();
    assert_eq!(frames.len(), 120000 + 4 * 2251);
    for i in 0..4 {
        assert!(frames[i * 30000 + 3][0].abs() > 0.005);
    }
    assert!(frames[120000..].iter().all(|v| *v == [0.; 2]));
    let (s, plan) = window_song();
    let req = Punch {
        to: 12000,
        main: None,
        ..plan.request()
    };
    let guide = rehearse_punch(&s, req, RATE, 127).unwrap();
    for i in 0..3 {
        let start = 3203 + i * (12000 - 3203);
        assert!(guide[start][0].abs() > 0.001);
        assert_eq!(guide[start + 8796], [0.; 2]);
    }
}

#[test]
fn transport_follows_the_consumed_guide_then_wraps_until_the_final_out() {
    let (_s, plan) = window_song();
    let mut d = Device::synthetic_playing();
    d.passage = Some(plan);
    d.start = plan.request().from;
    d.lead = plan.lead();
    for (elapsed, want) in [
        (0, 0),
        (99, 99),
        (3203, 3203),
        (8406, 8406),
        (8407, 3203),
        (13611, 3203),
        (18814, 8406),
        (18815, 8407),
    ] {
        d.pipe.elapsed.store(elapsed, Release);
        assert_eq!(d.frame(), want, "elapsed {elapsed}");
    }
}
