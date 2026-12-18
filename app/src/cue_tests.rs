//! Device-free checks for a parked song cursor. No speaker or input stream.
use super::*;
use crate::commands::{Command, Session};
use std::time::Instant;

fn test_song() -> Session {
    let mut p = Project::new();
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120_000,
    });
    let at = p.frame(BAR);
    // The direct signal ends before the cursor. Losing pre-roll loses
    // the echoes and room even though the playhead itself is correct.
    let mut x = vec![0.; (at + 48000) as usize];
    for (index, v) in x[(at - 7200) as usize..(at - 6600) as usize]
        .iter_mut()
        .enumerate()
    {
        *v = (index as f32 * 0.064).sin() * 0.4;
    }
    let id = p
        .add_audio("Room check", Asset::mono(x, RATE).unwrap())
        .unwrap();
    let t = p.add_track(0, "Answer").unwrap();
    p.place(t, id, 0).unwrap();
    p.refresh_locks(&Project::new());
    p.tracks[0].mix.send = 0.8;
    p.tracks[0].mix.reverb = 0.6;
    p.tracks[0].mix.chorus.on = true;
    p.tracks[0].mix.compression = true;
    p.effects.delay_ms = 170.;
    p.effects.decay = 1.8;
    p.validate().unwrap();
    Session::from_project(p)
}

fn parked(s: &Session, at: u64) -> cue::Cache {
    let t = Instant::now();
    let mut cache = cue::Cache::default();
    let wait = cache.idle(s, at, t).expect("debounce movement");
    assert!(wait <= Duration::from_millis(500));
    assert_eq!(cache.idle(s, at, t + wait), None);
    cache
}

#[test]
fn prepared_song_preserves_the_complete_tail_and_device_phase() {
    let s = test_song();
    let at = s.p.frame(BAR);
    for hz in [44100, 48000] {
        let window = Window::new(at, 0, None);
        let parked = parked(&s, at).take(&s, at).expect("reserved start");
        let a = Pipe::new(hz);
        let b = Pipe::new(hz);
        let mut cold = window.adapter(&s.p, hz, &a).unwrap().unwrap();
        let mut warm = window
            .with_cue(&s.p, hz, &b, Some(parked))
            .unwrap()
            .unwrap();
        assert_eq!(cold.render.cursor, warm.render.cursor);
        assert_eq!(warm.render.cursor, at);
        assert_eq!(warm.count, cold.count);
        let mut peak = 0_f32;
        for _ in 0..32 {
            warm.pump(&b).unwrap();
            cold.pump(&a).unwrap();
            while let Some(x) = a.queue.pop() {
                assert_eq!(Some(x), b.queue.pop());
                peak = peak.max(x[0].abs());
            }
            assert!(b.queue.is_empty());
        }
        assert!(peak > 0.02);
    }
}
#[test]
fn changing_the_song_or_cursor_abandons_a_prepared_start() {
    let mut s = test_song();
    let at = s.p.frame(BAR);
    assert!(cue::Cache::default().idle(&s, 0, Instant::now()).is_none());
    let mut waiting = cue::Cache::default();
    assert!(waiting.idle(&s, at, Instant::now()).is_some());
    assert!(waiting.take(&s, at).is_none());
    assert!(parked(&s, at).take(&s, at + 1).is_none());
    let old = parked(&s, at);
    s.apply(Command::Mix {
        track: s.p.tracks[0].id,
        value: Mix::default(),
    })
    .unwrap();
    assert!(old.take(&s, at).is_none());
    let edited = parked(&s, at);
    assert!(s.undo());
    assert!(edited.take(&s, at).is_none());
    let other = parked(&s, at);
    assert!(other.take(&test_song(), at).is_none());
    let until = Pipe::new(RATE);
    until.stop.store(true, Release);
    let ticket = parked(&s, at).take(&s, at).unwrap();
    assert!(Window::new(at, 0, None)
        .with_cue(&s.p, RATE, &until, Some(ticket))
        .unwrap()
        .is_none());
}
