//! Explicit silent diagnostic. Feed the actual transport with an ordinary
//! clocked consumer. No endpoint, input stream or output stream is created.
//! Hashing, sleeping and scheduling here are never part of the CPAL callback.
use super::*;
use sha2::{Digest, Sha256};
use std::time::Instant;

const COUNT: usize = RATE as usize / 100;
const PERIOD: Duration = Duration::from_millis(10);
const STALL: Duration = Duration::from_secs(10);
#[derive(serde::Serialize)]
pub(crate) struct Summary {
    pub(crate) delivery: PlaybackReport,
    arrangement_frames: u64,
    tail_frames: u64,
    clocked_ms: u64,
    period_us: u64,
    late_callbacks: u64,
    first_late_callback: Option<u64>,
    late_runs: u64,
    longest_late_run: u64,
    max_lateness_us: u64,
    clock_restarts: u64,
    pub(crate) stream_matches_offline: bool,
}
#[derive(Default)]
struct Schedule {
    calls: u64,
    first_late: Option<u64>,
    runs: u64,
    current: u64,
    longest: u64,
    late: u64,
    worst: Duration,
    restarts: u64,
}
impl Schedule {
    fn advance(&mut self, due: Instant, actual: Instant) -> Instant {
        let late = actual.saturating_duration_since(due);
        self.worst = self.worst.max(late);
        // One long sleep can leave several successive deadlines behind.
        // Count consecutive late calls as one run, independently of gaps.
        self.calls += 1;
        if late >= PERIOD {
            self.late += 1;
            self.first_late.get_or_insert(self.calls);
            if self.current == 0 {
                self.runs += 1;
            }
            self.current += 1;
            self.longest = self.longest.max(self.current);
        } else {
            self.current = 0;
        }
        // Don't simulate a long burst of callbacks after the PC resumes.
        if late >= Duration::from_secs(1) {
            self.restarts += 1;
            actual + PERIOD
        } else {
            due + PERIOD
        }
    }
}
struct Shutdown<'a>(&'a Pipe);
impl Drop for Shutdown<'_> {
    fn drop(&mut self) {
        self.0.stop.store(true, Release);
    }
}
#[derive(Default)]
struct Delivered {
    hash: Sha256,
    schedule: Schedule,
    elapsed: Duration,
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Acquire) {
        return Err("Playback check cancelled".into());
    }
    Ok(())
}

fn consume(
    pipe: &Pipe,
    cancel: &AtomicBool,
    worker: &thread::ScopedJoinHandle<'_, Result<()>>,
) -> Result<Delivered> {
    let mut transfer = Transfer::default();
    let mut out = [0.0_f32; COUNT * 2];
    let mut audit = Delivered::default();
    let start = Instant::now();
    let mut due = start;
    let mut progress = start;
    let mut frames = 0;
    loop {
        check_cancel(cancel)?;
        if worker.is_finished() && !pipe.eof.load(Acquire) {
            return Err("Playback producer stopped early".into());
        }
        let now = Instant::now();
        if now < due {
            thread::sleep(due - now);
        }
        let fired = Instant::now();
        due = audit.schedule.advance(due, fired);
        pipe.output(&mut out, 2, &mut transfer);
        let consumed = pipe.elapsed.load(Acquire);
        if consumed > frames {
            let n = (consumed - frames) as usize;
            // With no gap the only partial buffer is at EOF. Any gap
            // invalidates the comparison, even when its samples were zero.
            for sample in &out[..2 * n] {
                audit.hash.update(sample.to_le_bytes());
            }
            progress = fired;
            frames = consumed;
        } else if fired.duration_since(progress) > STALL {
            return Err("Playback check stalled".into());
        }
        if pipe.eof.load(Acquire) && pipe.queue.is_empty() {
            audit.elapsed = start.elapsed();
            return Ok(audit);
        }
    }
}

fn compare(
    render: &mut Renderer,
    actual: Sha256,
    stats: PlaybackReport,
    cancel: &AtomicBool,
) -> Result<bool> {
    if stats.delivered_frames != render.end
        || stats.invalid_frames != 0
        || stats.missing_frames != 0
    {
        return Ok(false);
    }
    let mut expected = Sha256::new();
    for n in 0..render.end {
        if n % 1024 == 0 {
            check_cancel(cancel)?;
        }
        for sample in render.next_frame()? {
            if !sample.is_finite() {
                return Ok(false);
            }
            expected.update(sample.clamp(-1., 1.).to_le_bytes());
        }
    }
    Ok(actual.finalize() == expected.finalize())
}
pub(crate) fn run(p: &Project, cancel: &AtomicBool) -> Result<Summary> {
    check_cancel(cancel)?;
    let mut offline = Renderer::new(p, PLAY_TAIL)?;
    let pipe = Pipe::new(RATE);
    let score = p.clone();
    let sink = &pipe;
    let measured = thread::scope(|scope| -> Result<Delivered> {
        let worker = thread::Builder::new()
            .name("Tracknest silent render".into())
            .spawn_scoped(scope, move || {
                produce(score, RATE, Window::new(0, 0, None), sink, None)
            })
            .map_err(err)?;
        // Stop before joining on cancellation, panic or a consumer error,
        // including when a producer is waiting on a full queue.
        let shutdown = Shutdown(sink);
        let result = consume(sink, cancel, &worker);
        drop(shutdown);
        worker.join().map_err(|_| "Playback producer failed")??;
        result
    })?;
    let delivery = pipe.report(RATE);
    let stream_matches_offline = compare(&mut offline, measured.hash, delivery, cancel)?;
    Ok(Summary {
        delivery,
        arrangement_frames: offline.end - PLAY_TAIL,
        tail_frames: PLAY_TAIL,
        clocked_ms: measured.elapsed.as_millis() as u64,
        period_us: PERIOD.as_micros() as u64,
        late_callbacks: measured.schedule.late,
        first_late_callback: measured.schedule.first_late,
        late_runs: measured.schedule.runs,
        longest_late_run: measured.schedule.longest,
        max_lateness_us: measured.schedule.worst.as_micros() as u64,
        clock_restarts: measured.schedule.restarts,
        stream_matches_offline,
    })
}

#[cfg(test)]
mod checks {
    use super::*;
    fn project() -> Project {
        let mut p = Project::new();
        let mut notes = vec![[0.; 2]; 48000];
        notes[80] = [0.625, -0.325];
        notes[47999] = [0.25, 0.125];
        let a = p
            .add_audio("Cues", Asset::pcm(notes, RATE, 2).unwrap())
            .unwrap();
        let t = p.add_track(0, "Timing").unwrap();
        p.place(t, a, 0).unwrap();
        p
    }
    #[test]
    fn comparison_rejects_a_gap_a_swap_and_a_single_sample_slip() {
        let p = project();
        let mut clean = Sha256::new();
        let mut swapped = Sha256::new();
        let mut shifted = Sha256::new();
        let mut r = Renderer::new(&p, 0).unwrap();
        let mut previous = [0f32; 2];
        for _ in 0..r.end {
            let f = r.next_frame().unwrap();
            for i in 0..2 {
                clean.update(f[i].to_le_bytes());
                swapped.update(f[1 - i].to_le_bytes());
                shifted.update(previous[i].to_le_bytes());
            }
            previous = f;
        }
        let stats = PlaybackReport {
            delivered_frames: r.end,
            ..Default::default()
        };
        let cmp = |hash, stats| {
            compare(
                &mut Renderer::new(&p, 0).unwrap(),
                hash,
                stats,
                &AtomicBool::new(false),
            )
            .unwrap()
        };
        assert!(cmp(clean.clone(), stats));
        assert!(!cmp(
            clean,
            PlaybackReport {
                missing_frames: 1,
                ..stats
            }
        ));
        assert!(!cmp(swapped, stats));
        assert!(!cmp(shifted, stats));
    }
    #[test]
    fn cancellation_wakes_a_full_producer_and_returns_without_playing_the_remainder() {
        let cancel = AtomicBool::new(false);
        let p = project();
        thread::scope(|scope| {
            let job = scope.spawn(|| run(&p, &cancel));
            thread::sleep(Duration::from_millis(90));
            cancel.store(true, Release);
            let stopped = job.join().unwrap().err().unwrap();
            assert!(stopped.contains("cancelled"));
        });
    }
    #[test]
    fn successive_late_deadlines_form_one_run_and_separate_delays_form_two() {
        let start = Instant::now();
        let mut s = Schedule::default();
        let mut due = s.advance(start, start);
        let wake = due + Duration::from_micros(39570);
        // A single delayed wake, then three immediate calls before the next sleep.
        for _ in 0..4 {
            due = s.advance(due, wake);
        }
        assert_eq!(
            (s.calls, s.late, s.runs, s.longest, s.first_late),
            (5, 3, 1, 3, Some(2))
        );
        assert_eq!(s.worst, Duration::from_micros(39570));
        assert_eq!(due, start + 5 * PERIOD);
        due = s.advance(due, due + PERIOD);
        s.advance(due, due + Duration::from_micros(9999));
        assert_eq!(
            (s.calls, s.late, s.runs, s.longest, s.first_late),
            (7, 4, 2, 3, Some(2))
        );
        assert_eq!(s.restarts, 0);
    }
    #[test]
    fn scheduler_jitter_and_a_pause_are_reported_separately_from_the_queue() {
        let mut s = Schedule::default();
        let t = Instant::now();
        assert_eq!(s.advance(t, t + Duration::from_millis(8)), t + PERIOD);
        assert_eq!(s.advance(t, t + Duration::from_millis(25)), t + PERIOD);
        let wake = t + Duration::from_secs(3);
        assert_eq!(s.advance(t, wake), wake + PERIOD);
        assert_eq!(
            (s.late, s.restarts, s.worst),
            (2, 1, Duration::from_secs(3))
        );
    }
}
