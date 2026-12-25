//! Counts are in output frames, including silence supplied by the source.
//! Diagnostic snapshots are read outside the playback callback.
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct PlaybackReport {
    pub sample_rate: u32,
    pub channels: usize,
    pub callbacks: u64,
    pub largest_buffer: u64,
    pub startup_silence: u64,
    pub delivered_frames: u64,
    pub end_padding: u64,
    pub missing_frames: u64,
    pub starved_buffers: u64,
    pub longest_gap: u64,
    /// Number of source frames delivered at the endpoint rate before the first gap.
    pub first_gap_after: Option<u64>,
    pub hot_frames: u64,
    pub invalid_frames: u64,
}

/// Aggregate once per callback, never atomically increment on every sample.
/// Live reads may overlap a publish. Close the stream before the final read.
#[derive(Default)]
pub(super) struct Counters {
    callbacks: AtomicU64,
    channels: AtomicU64,
    largest_buffer: AtomicU64,
    startup_silence: AtomicU64,
    end_padding: AtomicU64,
    missing_frames: AtomicU64,
    longest_gap: AtomicU64,
    first_gap_after: AtomicU64,
    hot_frames: AtomicU64,
    invalid_frames: AtomicU64,
}
#[derive(Default)]
pub(super) struct Transfer {
    pub(super) arm: Option<Arc<Capture>>,
    pub(super) gap: u64,
    pub(super) ramp: monitor::Ramp,
}
impl Pipe {
    pub(super) fn publish(&self, batch: PlaybackReport) {
        let h = &self.health;
        h.channels.store(batch.channels as u64, Relaxed);
        h.largest_buffer.fetch_max(batch.largest_buffer, Relaxed);
        if batch.startup_silence > 0 {
            h.startup_silence.fetch_add(batch.startup_silence, Relaxed);
        }
        if batch.end_padding > 0 {
            h.end_padding.fetch_add(batch.end_padding, Relaxed);
        }
        if batch.missing_frames > 0 {
            if self.starved.load(Relaxed) == 0 {
                let position = self.elapsed.load(Relaxed) + batch.first_gap_after.unwrap_or(0);
                h.first_gap_after.store(position, Relaxed);
            }
            h.missing_frames.fetch_add(batch.missing_frames, Release);
            h.longest_gap.fetch_max(batch.longest_gap, Relaxed);
            self.starved.fetch_add(1, Relaxed);
        }
        if batch.hot_frames > 0 {
            h.hot_frames.fetch_add(batch.hot_frames, Relaxed);
        }
        if batch.invalid_frames > 0 {
            h.invalid_frames.fetch_add(batch.invalid_frames, Relaxed);
        }
        self.elapsed.fetch_add(batch.delivered_frames, Release);
        h.callbacks.fetch_add(1, Release);
    }
    pub(super) fn report(&self, sample_rate: u32) -> PlaybackReport {
        let h = &self.health;
        let missing_frames = h.missing_frames.load(Acquire);
        PlaybackReport {
            sample_rate,
            callbacks: h.callbacks.load(Acquire),
            channels: h.channels.load(Relaxed) as usize,
            largest_buffer: h.largest_buffer.load(Relaxed),
            delivered_frames: self.elapsed.load(Acquire),
            startup_silence: h.startup_silence.load(Relaxed),
            end_padding: h.end_padding.load(Relaxed),
            starved_buffers: self.starved.load(Acquire),
            missing_frames,
            longest_gap: h.longest_gap.load(Relaxed),
            first_gap_after: (missing_frames > 0).then(|| h.first_gap_after.load(Relaxed)),
            hot_frames: h.hot_frames.load(Relaxed),
            invalid_frames: h.invalid_frames.load(Relaxed),
        }
    }
}
impl Device {
    pub fn playback_report(&self) -> PlaybackReport {
        self.pipe.report(self.hz)
    }
}
