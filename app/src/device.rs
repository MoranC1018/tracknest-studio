//! Production audio transport. The CPAL data callbacks only transfer samples
//! and update atomics. Disk reads, conversion and DSP happen on the worker.
use crate::{
    capture::{Capture, InputLevel, InputRoute},
    project::*,
    punch::{input_frame, Lead, Prepared, Punch},
    render::{Excerpt, Renderer},
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SampleFormat, SizedSample, Stream,
};
use crossbeam_queue::ArrayQueue;
use looproom_mixer::{Meter, Stereo};
use std::{
    f32::consts::TAU,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
#[derive(Default, Clone, Copy, Debug)]
pub struct Level {
    pub peak: Stereo,
    pub rms: Stereo,
    pub clip: bool,
}
impl Level {
    fn read(meter: &mut Meter) -> Self {
        let v = Self {
            peak: meter.peak,
            rms: meter.rms(),
            clip: meter.clipped.iter().any(|&x| x),
        };
        meter.reset();
        v
    }
}
#[derive(Default, Clone)]
pub struct Levels {
    pub tracks: Vec<(Id, Level)>,
    pub main: Level,
}
#[derive(Clone, Copy)]
pub enum Change {
    Strip(Id, Mix),
    Output(f32, f32),
    Effects(crate::effects::Settings),
}
#[path = "cable.rs"]
pub(crate) mod cable;
#[path = "cue.rs"]
pub(crate) mod cue;
#[cfg(test)]
#[path = "cue_tests.rs"]
mod cue_tests;
#[path = "health.rs"]
mod health;
#[path = "monitor.rs"]
mod monitor;
#[path = "paced.rs"]
pub(crate) mod paced;
#[path = "ports.rs"]
pub(crate) mod ports;
pub use monitor::Monitor;
#[cfg(test)]
#[path = "monitor_tests.rs"]
mod monitor_tests;
pub use health::PlaybackReport;
use health::Transfer;
#[cfg(test)]
#[path = "transfer_tests.rs"]
mod transfer_tests;
const PLAY_TAIL: u64 = RATE as u64;
struct Pipe {
    repeat: AtomicBool,
    period: AtomicU64,
    wrapped: AtomicU64,
    queue: ArrayQueue<Stereo>,
    changes: ArrayQueue<Change>,
    ready: AtomicBool,
    eof: AtomicBool,
    stop: AtomicBool,
    failed: AtomicBool,
    elapsed: AtomicU64,
    starved: AtomicU64,
    health: health::Counters,
    weights: AtomicU64,
    ramp_frames: u32,
    levels: Mutex<Levels>,
    error: Mutex<Option<String>>,
}
impl Pipe {
    fn new(hz: u32) -> Self {
        Self {
            repeat: false.into(),
            period: 0.into(),
            wrapped: 0.into(),
            queue: ArrayQueue::new((hz as usize / 16).max(2048)),
            changes: ArrayQueue::new(256),
            ready: false.into(),
            eof: false.into(),
            stop: false.into(),
            failed: false.into(),
            elapsed: 0.into(),
            starved: 0.into(),
            health: Default::default(),
            weights: Monitor::default().weights().into(),
            ramp_frames: hz.div_ceil(200).max(1),
            levels: Mutex::default(),
            error: Mutex::default(),
        }
    }
    /// The producer can be up to a queue ahead of the sound card. Wrap
    /// only after the callback has actually consumed the downbeat.
    fn playhead(&self, elapsed: u64) -> u64 {
        let wrapped = self.wrapped.load(Acquire);
        let period = self.period.load(Acquire);
        match elapsed.checked_div(period) {
            Some(cycles) => elapsed - (cycles * period).min(wrapped),
            None => elapsed,
        }
    }
    /// Called from the device, or directly by the device-free rehearsal.
    fn output<T: SizedSample + FromSample<f32>>(
        &self,
        out: &mut [T],
        channels: usize,
        transfer: &mut Transfer,
    ) {
        if channels == 0 || self.stop.load(Acquire) {
            out.fill(T::from_sample(0.));
            return;
        }
        let complete = out.len() / channels * channels;
        let (out, padding) = out.split_at_mut(complete);
        padding.fill(T::from_sample(0.));
        if out.is_empty() {
            return;
        }
        let mut batch = PlaybackReport {
            channels,
            largest_buffer: (complete / channels) as u64,
            ..Default::default()
        };
        if !self.ready.load(Acquire) {
            out.fill(T::from_sample(0.));
            batch.startup_silence = batch.largest_buffer;
            self.publish(batch);
            return;
        }
        transfer.ramp.refresh(self);
        let mut first = transfer.arm.is_some() && self.elapsed.load(Acquire) == 0;
        for frame in out.chunks_exact_mut(channels) {
            // A final push can race an empty pop. Acquire EOF and check again
            // before committing to silence so the last frame isn't lost.
            let sampled = match self.queue.pop() {
                Some(v) => Some(v),
                None if self.eof.load(Acquire) => match self.queue.pop() {
                    Some(v) => Some(v),
                    None => {
                        batch.end_padding += 1;
                        None
                    }
                },
                None => {
                    batch.first_gap_after.get_or_insert(batch.delivered_frames);
                    transfer.gap += 1;
                    batch.longest_gap = batch.longest_gap.max(transfer.gap);
                    batch.missing_frames += 1;
                    None
                }
            };
            let source = if let Some(v) = sampled {
                if first {
                    if let Some(input) = &transfer.arm {
                        input.arm();
                    }
                    first = false;
                }
                transfer.gap = 0;
                batch.delivered_frames += 1;
                if v[0].is_finite() && v[1].is_finite() {
                    batch.hot_frames += u64::from(v[0].abs() > 1. || v[1].abs() > 1.);
                    v
                } else {
                    batch.invalid_frames += 1;
                    [0.; 2]
                }
            } else {
                [0.; 2]
            };
            let [l, r] = transfer.ramp.frame(source);
            if channels == 1 {
                frame[0] = T::from_sample((l * 0.5 + r * 0.5).clamp(-1., 1.))
            } else {
                frame[0] = T::from_sample(l.clamp(-1., 1.));
                frame[1] = T::from_sample(r.clamp(-1., 1.));
                frame[2..].fill(T::from_sample(0.))
            }
        }
        self.publish(batch);
    }
}
pub fn record_range(p: &Project, at: u64, bars: u64) -> Result<(u64, u64)> {
    if p.blocks.len() >= MAX_BLOCKS || p.next >= u64::MAX / 2 {
        return Err(
            "The project is full. Save it and start a new session before recording.".into(),
        );
    }
    if !(1..=32).contains(&bars) || at > END - bars * BAR {
        return Err("Choose 1 to 32 bars within the timeline".into());
    }
    let lead = (RATE as f64 * 240. / p.bpm(at) as f64).round() as u64;
    let length = p.frame(at + bars * BAR) - p.frame(at);
    if length > RATE as u64 * 120 {
        return Err("Choose fewer bars. The take limit is two minutes.".into());
    }
    Ok((lead, length))
}
/// Integer phase prevents accumulated sample-rate drift. During the count-in
/// only a dedicated cue is rendered. It is absent from Renderer and exports.
struct Adapter {
    render: Renderer,
    origin: Option<crate::render::LoopOrigin>,
    passage: Option<Prepared>,
    pickup: Option<crate::render::LoopOrigin>,
    lead: u64,
    rate: u64,
    n: u64,
    count: u64,
    read: u64,
    /// Source frames from playback In to the next turn (or the end of an
    /// ordinary finite window). This excludes the final release for loops.
    boundary: u64,
    a: Stereo,
    b: Stereo,
}
impl Adapter {
    fn song(render: Renderer, rate: u32) -> Result<Self> {
        let length = render.end.saturating_sub(render.cursor);
        let tail = render.tail;
        if length <= tail {
            return Err("Put the playhead before the end of the arrangement".into());
        }
        let mut adapter = Self::new(render, rate, 0, length)?;
        adapter.origin = Some(adapter.render.loop_origin());
        adapter.boundary = length - tail;
        Ok(adapter)
    }
    fn new(render: Renderer, rate: u32, lead: u64, length: u64) -> Result<Self> {
        if !(8000..=192000).contains(&rate) || length == 0 {
            return Err("Empty playback range or unsupported sample rate".into());
        }
        let count = ((lead + length) * u64::from(rate)).div_ceil(u64::from(RATE));
        Ok(Self {
            render,
            origin: None,
            passage: None,
            pickup: None,
            lead,
            rate: rate as u64,
            n: 0,
            count,
            read: 0,
            boundary: lead + length,
            a: [0.; 2],
            b: [0.; 2],
        })
    }
    fn source(&mut self, pipe: &Pipe) -> Result<Stereo> {
        let i = self.read;
        if let Some(origin) = &self.origin {
            let end = origin.at + self.boundary;
            if self.render.cursor == end && pipe.repeat.load(Acquire) {
                // One continuous phase accumulator. Rounding the device-frame
                // length of every pass would drift when rates differ.
                let period = end - origin.at;
                self.render.rewind(origin);
                pipe.period.store(period, Release);
                pipe.wrapped.store(i, Release);
                // Keep the rest of the arrangement available. Switching Loop
                // off lets this pass run past Out into the following section
                // and render the final release once, even after many wraps.
                let remaining = self.render.end - origin.at;
                self.count = ((i + remaining) * self.rate).div_ceil(u64::from(RATE));
            }
        }
        self.read += 1;
        // A fractional final sample must not borrow audio from outside the chosen range.
        if self.origin.is_none() && i >= self.boundary {
            return Ok([0.; 2]);
        }
        if let Some(plan) = self.passage {
            if i < self.lead && plan.range.lead == Lead::Backing {
                return self.render.next_frame();
            }
            if i == self.lead {
                self.pickup = Some(self.render.loop_origin());
            } else if i > self.lead && (i - self.lead).is_multiple_of(plan.period()) {
                // Rewind the voices and automation at the selected entry.
                // Effects, output phase, input stream and count keep running.
                self.render
                    .rewind(self.pickup.as_ref().ok_or("Missing punch start")?);
            }
        }
        if i >= self.lead {
            return self.render.next_frame();
        }
        let beat = (self.lead / 4).max(1);
        let within = i % beat;
        let t = within as f32 / RATE as f32;
        let hz = if i < beat { 1210. } else { 880. };
        let x = if t < 0.04 {
            0.15 * (TAU * hz * t).sin() * (-115. * t).exp()
        } else {
            0.
        };
        Ok([x; 2])
    }
    fn pump(&mut self, pipe: &Pipe) -> Result<()> {
        while let Some(cmd) = pipe.changes.pop() {
            match cmd {
                Change::Strip(id, value) => self.render.set_mix(id, value),
                Change::Output(db, ret) => self.render.set_master(db, ret, 240),
                Change::Effects(s) => self.render.set_effects(s),
            }
        }
        let space = pipe.queue.capacity() - pipe.queue.len();
        for _ in 0..space.min(512) {
            if self.n == self.count {
                break;
            }
            let pos = self.n * u64::from(RATE);
            let i = pos / self.rate;
            let f = (pos % self.rate) as f32 / self.rate as f32;
            while self.read < i + 2 {
                self.a = self.b;
                self.b = self.source(pipe)?
            }
            let pair = if f == 0. {
                self.a
            } else {
                std::array::from_fn(|c| self.a[c] + (self.b[c] - self.a[c]) * f)
            };
            pipe.queue
                .push(pair)
                .map_err(|_| "Unexpected audio queue overflow")?;
            self.n += 1;
        }
        if self.n == self.count {
            pipe.eof.store(true, Release)
        }
        if self.n == self.count || pipe.queue.len() >= pipe.queue.capacity() * 3 / 4 {
            pipe.ready.store(true, Release)
        }
        Ok(())
    }
}
/// A bounded, device-free listen through the production renderer, rate
/// converter, playback queue and sample transfer callback.
pub fn rehearse_window(
    p: &Project,
    window: std::ops::Range<u64>,
    hz: u32,
    buffer: usize,
) -> Result<Vec<Stereo>> {
    let len = window.end.saturating_sub(window.start);
    if len == 0 || window.end > RATE as u64 * 180 {
        return Err("Choose a range inside the first three minutes of the rehearsal.".into());
    }
    let mut r = Renderer::isolated(p, 0)?;
    if window.end > r.end {
        return Err("Outside the arrangement.".into());
    }
    r.cursor = r.cursor.min(window.start);
    r.seek_forward(window.start)?;
    let adapter = Adapter::new(r, hz, 0, len)?;
    let count = adapter.count;
    drain(adapter, hz, buffer, count, false)
}

pub fn rehearse(p: &Project, hz: u32, buffer: usize) -> Result<Vec<Stereo>> {
    Ok(rehearse_monitor(p, hz, buffer, Monitor::default())?.0)
}
pub(crate) fn rehearse_monitor(
    p: &Project,
    hz: u32,
    buffer: usize,
    settings: Monitor,
) -> Result<(Vec<Stereo>, PlaybackReport)> {
    if buffer == 0 || buffer > 2048 {
        return Err("Invalid rehearsal buffer".into());
    }
    let r = Renderer::new(p, 0)?;
    let len = r.end;
    if len > RATE as u64 * 180 {
        return Err("Rehearsal limited to three minutes".into());
    }
    let adapter = Adapter::new(r, hz, 0, len)?;
    let count = adapter.count;
    drain_with_monitor(adapter, hz, buffer, count, false, settings)
}
/// Run the same rate converter, producer and callback as playback, without
/// opening a device. Collect only complete passes, omitting the final tail.
pub fn rehearse_loop(
    p: &Project,
    hz: u32,
    buffer: usize,
    at: u64,
    passes: u64,
) -> Result<Vec<Stereo>> {
    let mut render = Renderer::new(p, PLAY_TAIL)?;
    let start = p.frame(at);
    let span = render.end.saturating_sub(PLAY_TAIL).saturating_sub(start);
    let total = span.checked_mul(passes).ok_or("Rehearsal too long")?;
    if total == 0 || start.saturating_add(total) > RATE as u64 * 180 {
        return Err("Choose a nonempty rehearsal of at most three minutes".into());
    }
    render.seek_forward(start)?;
    let adapter = Adapter::song(render, hz)?;
    let frames = (total * u64::from(hz)).div_ceil(u64::from(RATE));
    drain(adapter, hz, buffer, frames, true)
}

/// Transfer a bounded number of marked passes through the production path
/// without opening any input or output devices. The span is in song frames.
pub fn rehearse_marked(
    p: &Project,
    span: Excerpt,
    hz: u32,
    buffer: usize,
    passes: u64,
) -> Result<Vec<Stereo>> {
    let window = Window::cycle(p, span)?;
    let total = (span.end - span.start)
        .checked_mul(passes)
        .ok_or("Rehearsal too long")?;
    if total == 0 || span.start.saturating_add(total) > u64::from(RATE) * 180 {
        return Err("Choose a nonempty rehearsal of at most three minutes".into());
    }
    let pipe = Pipe::new(RATE);
    let adapter = window.adapter(p, hz, &pipe)?.ok_or("Rehearsal stopped")?;
    let count = (total * u64::from(hz)).div_ceil(u64::from(RATE));
    drain(adapter, hz, buffer, count, true)
}
fn drain(
    adapter: Adapter,
    hz: u32,
    buffer: usize,
    frames: u64,
    repeat: bool,
) -> Result<Vec<Stereo>> {
    Ok(drain_with_monitor(adapter, hz, buffer, frames, repeat, Monitor::default())?.0)
}
fn drain_with_monitor(
    mut adapter: Adapter,
    hz: u32,
    buffer: usize,
    frames: u64,
    repeat: bool,
    settings: Monitor,
) -> Result<(Vec<Stereo>, PlaybackReport)> {
    if buffer == 0 || buffer > 2048 {
        return Err("Invalid rehearsal buffer".into());
    }
    let pipe = Pipe::new(hz);
    pipe.monitor(settings);
    pipe.repeat.store(repeat, Release);
    let mut out = Vec::with_capacity(frames as usize);
    let mut buf = vec![0.; buffer * 2];
    let mut sink = Transfer::default();
    while (out.len() as u64) < frames {
        while !pipe.eof.load(Acquire) && (!pipe.ready.load(Acquire) || pipe.queue.len() < buffer) {
            adapter.pump(&pipe)?;
        }
        let n = buffer
            .min(pipe.queue.len())
            .min(frames as usize - out.len());
        if n == 0 {
            return Err("Playback stopped before the requested pass".into());
        }
        pipe.output::<f32>(&mut buf[..2 * n], 2, &mut sink);
        out.extend_from_slice(buf[..2 * n].as_chunks::<2>().0);
    }
    Ok((out, pipe.report(hz)))
}
/// The same playback window is used for guide rehearsal, actual recording
/// and a silent test. Only a separate, verified input choice can arm a stream.
#[derive(Clone, Copy)]
struct Window {
    start: u64,
    lead: u64,
    duration: Option<u64>,
    passage: Option<Prepared>,
    excerpt: Option<(Excerpt, u64)>,
    cycle_out: Option<u64>,
}
impl Window {
    fn new(start: u64, lead: u64, duration: Option<u64>) -> Self {
        Self {
            start,
            lead,
            duration,
            excerpt: None,
            cycle_out: None,
            passage: None,
        }
    }
    fn cycle(p: &Project, span: Excerpt) -> Result<Self> {
        p.validate()?;
        span.length(p.song_frames(), 0)?;
        let mut w = Self::new(span.start, 0, None);
        w.cycle_out = Some(span.end);
        Ok(w)
    }
    fn punch(plan: Prepared) -> Self {
        Self {
            start: plan.range.from,
            lead: plan.lead(),
            duration: Some(plan.duration()),
            passage: Some(plan),
            excerpt: None,
            cycle_out: None,
        }
    }
    fn excerpt(p: &Project, span: Excerpt, tail: u64) -> Result<Self> {
        p.validate()?;
        let frames = span.length(p.song_frames(), tail)?;
        let mut w = Self::new(span.start, 0, Some(frames));
        w.excerpt = Some((span, tail));
        Ok(w)
    }
    fn preroll(self, p: &Project, stop: &AtomicBool) -> Result<Option<Renderer>> {
        if stop.load(Acquire) {
            return Ok(None);
        }
        let (mut r, start) = if let Some((span, tail)) = self.excerpt {
            (Renderer::excerpt(p, span, tail)?, span.start)
        } else if let Some(plan) = self.passage {
            let start = if plan.range.lead == Lead::Backing {
                self.start - self.lead
            } else {
                self.start
            };
            (Renderer::guide(p, plan.range.main, self.start)?, start)
        } else {
            (
                Renderer::isolated(
                    p,
                    if self.duration.is_none() {
                        if p.custom_effects() {
                            p.tail_frames()
                        } else {
                            PLAY_TAIL
                        }
                    } else {
                        0
                    },
                )?,
                self.start,
            )
        };
        // Seeking late into an isolated phrase can skip genuinely empty pre-roll.
        r.cursor = r.cursor.min(start);
        while r.cursor < start.min(r.end) {
            if stop.load(Acquire) {
                return Ok(None);
            }
            r.seek_forward(start.min(r.cursor + 1024))?;
        }
        Ok(Some(r))
    }
    fn adapter(self, p: &Project, hz: u32, pipe: &Pipe) -> Result<Option<Adapter>> {
        self.with_cue(p, hz, pipe, None)
    }
    fn with_cue(
        self,
        p: &Project,
        hz: u32,
        pipe: &Pipe,
        cue: Option<cue::Ticket>,
    ) -> Result<Option<Adapter>> {
        let ready = match cue.filter(|job| job.matches(self)) {
            Some(job) => job.receive(&pipe.stop)?,
            None => self.preroll(p, &pipe.stop)?,
        };
        let Some(r) = ready else { return Ok(None) };
        let mut source = match self.duration {
            Some(length) => Adapter::new(r, hz, self.lead, length)?,
            None => Adapter::song(r, hz)?,
        };
        if let Some(end) = self.cycle_out {
            if source.origin.is_none()
                || end <= self.start
                || end > source.render.end.saturating_sub(source.render.tail)
            {
                return Err("The loop must fit inside this arrangement.".into());
            }
            source.boundary = end - self.start;
        }
        source.passage = self.passage;
        Ok(Some(source))
    }
}

/// Use the production output queue and converter, without opening a device.
pub fn rehearse_excerpt(
    p: &Project,
    span: Excerpt,
    tail: u64,
    hz: u32,
    buffer: usize,
) -> Result<Vec<Stereo>> {
    if !(8000..=192000).contains(&hz) || span.end.saturating_add(tail) > u64::from(RATE) * 180 {
        return Err("Use a supported rate inside the first three minutes of the rehearsal.".into());
    }
    let source = Window::excerpt(p, span, tail)?
        .adapter(p, hz, &Pipe::new(hz))?
        .ok_or("Preview stopped")?;
    let count = source.count;
    drain(source, hz, buffer, count, false)
}

/// Check the same bounded guide through the actual render worker's adapter
/// with no device access and no material from after the punch range.
pub fn rehearse_punch(
    s: &crate::commands::Session,
    range: Punch,
    hz: u32,
    buffer: usize,
) -> Result<Vec<Stereo>> {
    let plan = range.prepare(s)?;
    if !(8000..=192000).contains(&hz) || plan.range.to > u64::from(RATE) * 180 {
        return Err("Use a supported rate inside the first three minutes of the rehearsal.".into());
    }
    let source = Window::punch(plan)
        .adapter(&s.p, hz, &Pipe::new(hz))?
        .ok_or("Guide stopped")?;
    let count = source.count;
    drain(source, hz, buffer, count, false)
}

fn produce(
    p: Project,
    hz: u32,
    window: Window,
    pipe: &Pipe,
    cue: Option<cue::Ticket>,
) -> Result<()> {
    let Some(mut source) = window.with_cue(&p, hz, pipe, cue)? else {
        return Ok(());
    };
    let mut snapshot = 0;
    while source.n < source.count && !pipe.stop.load(Acquire) {
        if pipe.queue.is_full() {
            thread::sleep(Duration::from_millis(2));
            continue;
        }
        source.pump(pipe)?;
        if source.n - snapshot >= hz as u64 / 30 || source.n == source.count {
            snapshot = source.n;
            let levels = Levels {
                tracks: source
                    .render
                    .meter_ids
                    .iter()
                    .copied()
                    .zip(source.render.meters.iter_mut())
                    .map(|(id, m)| (id, Level::read(m)))
                    .collect(),
                main: Level::read(&mut source.render.master_meter),
            };
            if let Ok(mut v) = pipe.levels.lock() {
                *v = levels
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    pub input: String,
    pub output: String,
    pub input_rate: u32,
    pub output_rate: u32,
    pub input_channels: usize,
    pub output_channels: usize,
    // Only a checked physical pair can arm an actual input stream.
    pub(crate) binding: Option<Arc<ports::Pair>>,
}
impl Endpoints {
    pub fn check_route(&self, current: &Self, route: InputRoute) -> Result<()> {
        if self != current || current.output_channels == 0 {
            return Err(
                "Audio devices or channel layouts changed. Check devices before recording.".into(),
            );
        }
        route.validate(current.input_channels)
    }
}
pub(crate) struct InputView {
    pub route: InputRoute,
    pub lanes: Vec<(InputLevel, Vec<f32>)>,
}
/// Check both Windows defaults without opening either stream.
pub fn endpoints() -> Result<Endpoints> {
    ports::Selection::default().check_devices()
}
fn input_buffer(
    rate: u32,
    count: usize,
    route: InputRoute,
    lead: u64,
    length: u64,
) -> Result<Capture> {
    if !(8000..=192000).contains(&rate) || length.saturating_add(lead) > 140 * u64::from(RATE) {
        return Err("Unsupported capture duration or rate".into());
    }
    let skip = input_frame(lead, rate);
    Capture::routed(
        rate,
        skip,
        input_frame(lead + length, rate) - skip,
        count,
        route,
    )
}
pub struct Device {
    output: Option<Stream>,
    input: Option<Stream>,
    pipe: Arc<Pipe>,
    capture: Option<Arc<Capture>>,
    pub(crate) passage: Option<Prepared>,
    pub start: u64,
    pub lead: u64,
    pub hz: u32,
}
impl Drop for Device {
    fn drop(&mut self) {
        self.finish_output()
    }
}
/// Every playback action in a window uses the same checked output.
pub(crate) struct OutputPath<'a> {
    cue: Option<cue::Ticket>,
    settings: Monitor,
    output: Option<&'a ports::Chosen>,
}
impl OutputPath<'_> {
    pub fn play(self, p: &Project, at: u64) -> Result<Device> {
        self.play_from_frame(p, p.frame(at), false, None)
    }
    pub(crate) fn play_from_frame(
        mut self,
        p: &Project,
        start: u64,
        repeat: bool,
        cue: Option<cue::Ticket>,
    ) -> Result<Device> {
        self.cue = cue;
        if p.tracks.iter().all(|t| t.clips.is_empty()) {
            return Err("Drop a block on the timeline before playing".into());
        }
        Device::start(self, p, Window::new(start, 0, None), None, repeat)
    }
    pub(crate) fn play_window(self, p: &Project, window: std::ops::Range<u64>) -> Result<Device> {
        if window.is_empty() || window.end > u64::from(RATE) * 86400 * 64 {
            return Err("Choose a nonempty preview within the song.".into());
        }
        Device::start(
            self,
            p,
            Window::new(window.start, 0, Some(window.end - window.start)),
            None,
            false,
        )
    }

    pub fn play_marked(self, p: &Project, span: Excerpt) -> Result<Device> {
        Device::start(self, p, Window::cycle(p, span)?, None, true)
    }
    pub fn play_excerpt(self, p: &Project, span: Excerpt, tail: u64) -> Result<Device> {
        Device::start(self, p, Window::excerpt(p, span, tail)?, None, false)
    }
    pub fn preview_passes(self, s: &crate::commands::Session, range: Punch) -> Result<Device> {
        let plan = range.prepare(s)?;
        Device::start(self, &s.p, Window::punch(plan), None, false)
    }
}
impl Monitor {
    pub(crate) fn on(self, output: Option<&ports::Chosen>) -> OutputPath<'_> {
        OutputPath {
            cue: None,
            settings: self,
            output,
        }
    }
    pub fn play(self, p: &Project, at: u64) -> Result<Device> {
        self.on(None).play(p, at)
    }
    pub fn play_marked(self, p: &Project, span: Excerpt) -> Result<Device> {
        self.on(None).play_marked(p, span)
    }
    pub fn play_excerpt(self, p: &Project, span: Excerpt, tail: u64) -> Result<Device> {
        self.on(None).play_excerpt(p, span, tail)
    }
    pub fn preview_passes(self, s: &crate::commands::Session, range: Punch) -> Result<Device> {
        self.on(None).preview_passes(s, range)
    }
    pub fn record(self, p: &Project, at: u64, bars: u64, verified: &Endpoints) -> Result<Device> {
        self.record_routed(p, at, bars, verified, InputRoute::Mix)
    }
    pub fn record_routed(
        self,
        p: &Project,
        at: u64,
        bars: u64,
        verified: &Endpoints,
        route: InputRoute,
    ) -> Result<Device> {
        let (lead, duration) = record_range(p, at, bars)?;
        route.validate(verified.input_channels)?;
        Device::start(
            self.on(None),
            p,
            Window::new(p.frame(at), lead, Some(duration)),
            Some((verified, route)),
            false,
        )
    }
    pub fn record_passes(
        self,
        s: &crate::commands::Session,
        range: Punch,
        verified: &Endpoints,
        route: InputRoute,
    ) -> Result<Device> {
        let plan = range.prepare(s)?;
        route.validate(verified.input_channels)?;
        Device::start(
            self.on(None),
            &s.p,
            Window::punch(plan),
            Some((verified, route)),
            false,
        )
    }
}
impl Device {
    pub fn play(p: &Project, at: u64) -> Result<Self> {
        Monitor::default().play(p, at)
    }
    pub fn play_marked(p: &Project, span: Excerpt) -> Result<Self> {
        Monitor::default().play_marked(p, span)
    }
    pub fn play_excerpt(p: &Project, span: Excerpt, tail: u64) -> Result<Self> {
        Monitor::default().play_excerpt(p, span, tail)
    }
    pub fn record(p: &Project, at: u64, bars: u64, verified: &Endpoints) -> Result<Self> {
        Monitor::default().record(p, at, bars, verified)
    }
    pub fn record_routed(
        p: &Project,
        at: u64,
        bars: u64,
        verified: &Endpoints,
        route: InputRoute,
    ) -> Result<Self> {
        Monitor::default().record_routed(p, at, bars, verified, route)
    }
    pub fn record_passes(
        s: &crate::commands::Session,
        range: Punch,
        verified: &Endpoints,
        route: InputRoute,
    ) -> Result<Self> {
        Monitor::default().record_passes(s, range, verified, route)
    }
    pub fn preview_passes(s: &crate::commands::Session, range: Punch) -> Result<Self> {
        Monitor::default().preview_passes(s, range)
    }
    fn start(
        path: OutputPath<'_>,
        p: &Project,
        window: Window,
        confirmed: Option<(&Endpoints, InputRoute)>,
        repeat: bool,
    ) -> Result<Self> {
        p.validate()?;
        let Window {
            start,
            lead,
            duration,
            passage,
            ..
        } = window;
        let devices = ports::prepare(path.output, confirmed)?;
        let (dev, cfg) = devices.output;
        let hz = cfg.sample_rate().0;
        let channels = cfg.channels() as usize;
        let pipe = Arc::new(Pipe::new(hz));
        pipe.monitor(path.settings);
        pipe.repeat.store(repeat, Release);
        let mut capture = None;
        let mut input = None;
        if let Some(((mic, conf), route)) = devices.input {
            let rate = conf.sample_rate().0;
            let count = conf.channels() as usize;
            let cap = Arc::new(input_buffer(
                rate,
                count,
                route,
                lead,
                duration.ok_or("Select a recording length")?,
            )?);
            macro_rules! listen {
                ($ty:ty) => {{
                    let c = cap.clone();
                    let failure = pipe.clone();
                    mic.build_input_stream(
                        &conf.config(),
                        move |samples: &[$ty], _| c.push(samples, count),
                        move |_| failure.failed.store(true, Release),
                        None,
                    )
                }};
            }
            let stream = match conf.sample_format() {
                SampleFormat::F32 => listen!(f32),
                SampleFormat::I16 => listen!(i16),
                SampleFormat::U16 => listen!(u16),
                SampleFormat::I32 => listen!(i32),
                other => return Err(format!("Unsupported microphone format {other}")),
            }
            .map_err(err)?;
            capture = Some(cap);
            input = Some(stream);
        }
        macro_rules! speakers {
            ($ty:ty) => {{
                let mut gate = Transfer {
                    arm: capture.clone(),
                    ..Default::default()
                };
                let sink = pipe.clone();
                let failure = pipe.clone();
                dev.build_output_stream(
                    &cfg.config(),
                    move |out: &mut [$ty], _| sink.output(out, channels, &mut gate),
                    move |_| failure.failed.store(true, Release),
                    None,
                )
            }};
        }
        let output = match cfg.sample_format() {
            SampleFormat::F32 => speakers!(f32),
            SampleFormat::I16 => speakers!(i16),
            SampleFormat::U16 => speakers!(u16),
            SampleFormat::I32 => speakers!(i32),
            other => return Err(format!("Unsupported playback format {other}")),
        }
        .map_err(err)?;
        let session = Self {
            output: Some(output),
            input,
            pipe: pipe.clone(),
            capture,
            passage,
            start,
            lead,
            hz,
        };
        let score = p.clone();
        thread::Builder::new()
            .name("Tracknest render".into())
            .spawn(move || {
                if let Err(e) = produce(score, hz, window, &pipe, path.cue) {
                    if let Ok(mut m) = pipe.error.lock() {
                        *m = Some(e)
                    }
                    pipe.failed.store(true, Release);
                }
            })
            .map_err(err)?;
        if let Some(i) = &session.input {
            i.play().map_err(err)?
        }
        session.output.as_ref().unwrap().play().map_err(err)?;
        Ok(session)
    }
    pub fn set(&self, change: Change) -> Result<()> {
        self.pipe
            .changes
            .push(change)
            .map_err(|_| "Audio queue is busy. Stop and play to refresh the mix.".to_owned())
    }
    pub fn levels(&self) -> Option<Levels> {
        self.pipe.levels.try_lock().ok().map(|v| v.clone())
    }
    pub fn elapsed(&self) -> u64 {
        self.pipe.elapsed.load(Acquire) * RATE as u64 / self.hz as u64
    }
    pub fn frame(&self) -> u64 {
        let elapsed = self.elapsed();
        if let Some(plan) = self.passage {
            if elapsed < self.lead && plan.range.lead == Lead::Backing {
                return self.start - self.lead + elapsed;
            }
            let time = elapsed.saturating_sub(self.lead);
            return if time >= plan.duration() {
                plan.range.to
            } else {
                self.start + time % plan.period()
            };
        }
        self.start + self.pipe.playhead(elapsed.saturating_sub(self.lead))
    }
    pub fn set_looping(&self, repeat: bool) {
        if !self.recorded() {
            self.pipe.repeat.store(repeat, Release)
        }
    }
    pub fn underruns(&self) -> u64 {
        self.pipe.starved.load(Acquire)
    }
    pub fn recorded(&self) -> bool {
        self.capture.is_some()
    }
    pub fn error(&self) -> Option<String> {
        self.pipe.failed.load(Acquire).then(|| {
            self.pipe
                .error
                .lock()
                .ok()
                .and_then(|e| e.clone())
                .unwrap_or_else(|| {
                    "Windows audio stream interrupted. Check the current devices.".to_owned()
                })
        })
    }
    pub fn done(&self) -> bool {
        self.pipe.failed.load(Acquire)
            || self.capture.as_ref().map_or_else(
                || self.pipe.eof.load(Acquire) && self.pipe.queue.is_empty(),
                |c| c.done(),
            )
    }
    #[cfg(test)]
    pub(crate) fn disconnect_fixture(&self) {
        assert!(self.input.is_none() && self.output.is_none());
        self.pipe.failed.store(true, Release);
    }
    /// A deterministic, partial mono input for the silent verification window.
    /// No host, endpoint, input stream or output stream is constructed here.
    pub(crate) fn fixture_take(lead: u64, duration: u64, samples: &[f32]) -> Result<Self> {
        Self::fixture_channels(0, lead, duration, RATE, 1, InputRoute::Mix, samples)
    }
    pub(crate) fn fixture_channels(
        start: u64,
        lead: u64,
        duration: u64,
        rate: u32,
        inputs: usize,
        route: InputRoute,
        samples: &[f32],
    ) -> Result<Self> {
        let capture = Arc::new(input_buffer(rate, inputs, route, lead, duration)?);
        if samples.is_empty()
            || !samples.len().is_multiple_of(inputs)
            || samples.len() / inputs > capture.level().capacity
        {
            return Err("Use whole frames within the rehearsal region.".into());
        }
        capture.arm();
        let cues = vec![0.8; 113 * inputs];
        let mut frames = capture.lead;
        while frames > 0 {
            let n = frames.min(113);
            capture.push(&cues[..n * inputs], inputs);
            frames -= n;
        }
        for chunk in samples.chunks(137 * inputs) {
            capture.push(chunk, inputs)
        }
        let pipe = Arc::new(Pipe::new(RATE));
        let time = (samples.len() / inputs) as u64 * u64::from(RATE) / u64::from(rate);
        pipe.elapsed.store(lead + time, Release);
        Ok(Self {
            output: None,
            input: None,
            pipe,
            capture: Some(capture),
            passage: None,
            start,
            lead,
            hz: RATE,
        })
    }
    pub(crate) fn input_snapshot(&self, columns: usize) -> Option<InputView> {
        let c = self.capture.as_ref()?;
        let route = c.route();
        let lanes = (0..route.width())
            .map(|i| {
                (
                    c.channel_level(i).unwrap(),
                    c.channel_envelope(i, columns).unwrap(),
                )
            })
            .collect();
        Some(InputView { route, lanes })
    }
    pub(crate) fn microphone_open(&self) -> bool {
        self.input.is_some()
    }
    pub(crate) fn finish_output(&mut self) {
        self.pipe.stop.store(true, Release);
        self.input.take();
        self.output.take();
    }
    pub fn stop(self) -> Result<Option<Asset>> {
        Ok(self.stop_measured()?.map(|(take, _)| take))
    }
    pub(crate) fn stop_measured(mut self) -> Result<Option<(Asset, crate::capture::InputLevel)>> {
        self.finish_output();
        self.capture
            .take()
            .map(|c| Ok((c.finish()?, c.level())))
            .transpose()
    }
}

#[cfg(test)]
impl Device {
    pub(crate) fn transfer_fixture(&self, samples: &[Stereo], out: &mut [f32]) {
        for &x in samples {
            self.pipe.queue.push(x).unwrap();
        }
        self.pipe.ready.store(true, Release);
        self.pipe.output(out, 2, &mut Transfer::default());
    }
    pub(crate) fn finish_playback_fixture(&self) {
        assert!(self.input.is_none() && self.output.is_none() && !self.recorded());
        self.pipe.eof.store(true, Release);
    }
    pub(crate) fn synthetic_playing() -> Self {
        Self {
            output: None,
            input: None,
            pipe: Arc::new(Pipe::new(RATE)),
            capture: None,
            passage: None,
            start: 0,
            lead: 0,
            hz: RATE,
        }
    }
    pub(crate) fn synthetic_recording() -> Self {
        Self::fixture_take(10, 48000, &[0.375f32; 4800]).unwrap()
    }
}
#[cfg(test)]
#[path = "loop_tests.rs"]
mod loop_tests;
#[cfg(test)]
mod playback_checks {
    use super::*;
    fn pulse() -> (Project, Id) {
        let mut p = Project::new();
        let sound = p
            .add_audio("Level", Asset::mono(vec![0.4; 8001], RATE).unwrap())
            .unwrap();
        let t = p.add_track(0, "Line").unwrap();
        p.place(t, sound, 0).unwrap();
        (p, t)
    }

    #[test]
    fn pending_wrap_only_affects_consumed_frames_and_stop_loop_finishes_one_tail() {
        let (p, t) = pulse();
        let pipe = Pipe::new(RATE);
        let mut adapter = Adapter::song(Renderer::new(&p, PLAY_TAIL).unwrap(), RATE).unwrap();
        let mut pcm = Vec::new();
        let mut block = [0.; 502];
        let mut muted = false;
        let mut unmuted = false;
        loop {
            while !pipe.eof.load(Acquire) && pipe.queue.len() < 2250 {
                adapter.pump(&pipe).unwrap();
            }
            let n = 251.min(pipe.queue.len());
            if n == 0 {
                break;
            }
            pipe.output::<f32>(&mut block[..n * 2], 2, &mut Transfer::default());
            pcm.extend_from_slice(block[..n * 2].as_chunks::<2>().0);
            let elapsed = pipe.elapsed.load(Acquire);
            assert_eq!(elapsed, pcm.len() as u64);
            let position = if elapsed < 16002 {
                elapsed % 8001
            } else {
                elapsed - 16002
            };
            assert_eq!(
                pipe.playhead(elapsed),
                position,
                "playhead at elapsed {elapsed}"
            );
            if elapsed > 2000 && !muted {
                pipe.repeat.store(true, Release);
                let mut changes = p.track(t).unwrap().mix;
                changes.mute = true;
                assert!(pipe.changes.push(Change::Strip(t, changes)).is_ok());
                muted = true;
            }
            if elapsed > 10500 && !unmuted {
                assert!(pipe
                    .changes
                    .push(Change::Strip(t, p.track(t).unwrap().mix))
                    .is_ok());
                unmuted = true;
            }
            if elapsed > 16500 {
                pipe.repeat.store(false, Release)
            }
            assert!(elapsed < 73000);
        }
        assert_eq!(pipe.starved.load(Acquire), 0);
        assert_eq!(pcm.len(), 24003 + PLAY_TAIL as usize);
        assert!(pcm[0][0] > 0.1 && pcm[10000][0].abs() < 1e-6 && pcm[18000][0] > 0.1);
        assert_eq!(pcm[24003], [0.; 2]);
    }

    #[test]
    fn an_invalid_frame_must_never_reach_the_output_or_poison_the_next_frame() {
        let pipe = Pipe::new(RATE);
        for sample in [
            [0.125, 0.5],
            [f32::NAN, 0.75],
            [-0.25, f32::INFINITY],
            [-1.5, 1.],
            [-0.2, 0.3],
        ] {
            pipe.queue.push(sample).unwrap();
        }
        pipe.ready.store(true, Release);
        let mut chunk = [-0.7_f32; 10];
        pipe.output(&mut chunk, 2, &mut Transfer::default());
        assert_eq!(chunk, [0.125, 0.5, 0., 0., 0., 0., -1., 1., -0.2, 0.3]);
        assert_eq!(pipe.elapsed.load(Acquire), 5);
    }
    #[test]
    fn malformed_trailing_channels_are_silent_and_never_consume_a_partial_frame() {
        let pipe = Pipe::new(RATE);
        pipe.queue.push([0.4, -0.5]).unwrap();
        pipe.queue.push([0.25, 0.125]).unwrap();
        pipe.ready.store(true, Release);
        let mut out = [0.68_f32; 7];
        pipe.output(&mut out, 4, &mut Transfer::default());
        assert_eq!(out, [0.4, -0.5, 0., 0., 0., 0., 0.]);
        assert_eq!(pipe.elapsed.load(Acquire), 1);
        assert_eq!(pipe.queue.len(), 1);
    }
    #[test]
    fn empty_channels_produce_digital_silence_and_never_consume_audio() {
        let p = Pipe::new(44100);
        p.ready.store(true, Release);
        p.queue.push([1.; 2]).unwrap();
        let mut b = [0u16; 5];
        p.output(&mut b, 0, &mut Transfer::default());
        assert_eq!(b, [32768; 5]);
        assert_eq!(p.queue.len(), 1);
    }
    #[test]
    fn queue_exhaustion_is_reported_only_between_first_sound_and_eof() {
        let pipe = Pipe::new(RATE);
        let mut chunk = [0.5; 32];
        pipe.output(&mut chunk, 2, &mut Transfer::default());
        assert_eq!(chunk, [0.; 32]);
        assert_eq!(pipe.starved.load(Acquire), 0);
        pipe.ready.store(true, Release);
        pipe.queue.push([0.5, -0.5]).unwrap();
        pipe.output(&mut chunk, 2, &mut Transfer::default());
        assert_eq!(chunk[0..2], [0.5, -0.5]);
        assert_eq!(pipe.starved.load(Acquire), 1);
        assert_eq!(pipe.elapsed.load(Acquire), 1);
        pipe.eof.store(true, Release);
        pipe.output(&mut chunk, 2, &mut Transfer::default());
        assert_eq!(pipe.starved.load(Acquire), 1);
        pipe.stop.store(true, Release);
        pipe.queue.push([0.5, 0.5]).unwrap();
        pipe.output(&mut chunk, 2, &mut Transfer::default());
        assert_eq!(chunk, [0.; 32]);
        assert_eq!(pipe.elapsed.load(Acquire), 1);
    }
}

#[cfg(test)]
#[path = "punch_device_tests.rs"]
mod punch_checks;
