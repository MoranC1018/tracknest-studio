//! The input callback and the offline rehearsal feed exactly the same preallocated buffer.
use crate::project::*;
use cpal::{FromSample, Sample};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
/// Zero-based indices from the exact device layout that the user checked.
/// Only the selected channels are retained or included in warnings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputRoute {
    #[default]
    Mix,
    Mono(usize),
    Stereo(usize, usize),
}
impl InputRoute {
    pub fn validate(self, channels: usize) -> Result<()> {
        let valid = match self {
            Self::Mix => true,
            Self::Mono(n) => n < channels,
            Self::Stereo(l, r) => l < channels && r < channels && l != r,
        };
        if channels == 0 || channels > u16::MAX as usize || !valid {
            return Err(
                "Select available inputs. A stereo take needs two different channels.".into(),
            );
        }
        Ok(())
    }
    pub fn width(self) -> usize {
        if matches!(self, Self::Stereo(..)) {
            2
        } else {
            1
        }
    }
    pub fn title(self) -> String {
        match self {
            Self::Mix => "Mono mix".into(),
            Self::Mono(n) => format!("Mono · Input {}", n + 1),
            Self::Stereo(l, r) => format!("Stereo · L {}   R {}", l + 1, r + 1),
        }
    }
    #[inline]
    fn pick<T: Sample>(self, frame: &[T]) -> [SampleValue; 2]
    where
        f32: FromSample<T>,
    {
        let one = |i: usize| SampleValue::read(f32::from_sample(frame[i]));
        match self {
            Self::Mono(i) => [one(i), SampleValue::default()],
            Self::Stereo(l, r) => [one(l), one(r)],
            Self::Mix if frame.len() == 1 => [one(0), SampleValue::default()],
            Self::Mix => {
                // Inspect each contributor before mixing. Cancellation can hide overloads.
                let mut sum = -0.0f32;
                let mut mix = SampleValue::default();
                for &v in frame {
                    let x = SampleValue::read(f32::from_sample(v));
                    sum += x.dry;
                    mix.invalid |= x.invalid;
                    mix.clipped |= x.clipped;
                }
                mix.dry = if mix.invalid {
                    0.
                } else {
                    sum / frame.len() as f32
                };
                [mix, SampleValue::default()]
            }
        }
    }
}
#[derive(Clone, Copy, Default)]
struct SampleValue {
    dry: f32,
    clipped: bool,
    invalid: bool,
}
impl SampleValue {
    #[inline]
    fn read(x: f32) -> Self {
        // Keep float headroom through rescue and sample editing. The same
        // finite magnitude limit applies to every portable PCM source.
        let invalid = !x.is_finite() || x.abs() > 64.;
        Self {
            dry: if invalid { 0. } else { x },
            clipped: x.is_finite() && x.abs() >= 1.,
            invalid,
        }
    }
}
#[derive(Default)]
struct Held {
    peak: AtomicU32,
    clipped: AtomicBool,
    invalid: AtomicBool,
}
pub struct Capture {
    pub rate: u32,
    pub lead: usize,
    expected: Option<usize>,
    route: InputRoute,
    frames: usize,
    data: Box<[AtomicU32]>,
    cursor: AtomicUsize,
    on: AtomicBool,
    stride: usize,
    envelope: Box<[[AtomicU32; 2]]>,
    held: [Held; 2],
    layout_fault: AtomicBool,
}
impl Capture {
    /// The legacy mono fixture can feed successive buffers of different widths.
    /// A real input always uses routed() with a verified channel count.
    pub fn new(rate: u32, lead: usize, frames: usize) -> Result<Self> {
        Self::allocate(rate, lead, frames, None, InputRoute::Mix)
    }
    pub fn routed(
        rate: u32,
        lead: usize,
        frames: usize,
        inputs: usize,
        route: InputRoute,
    ) -> Result<Self> {
        route.validate(inputs)?;
        Self::allocate(rate, lead, frames, Some(inputs), route)
    }
    fn allocate(
        rate: u32,
        lead: usize,
        frames: usize,
        expected: Option<usize>,
        route: InputRoute,
    ) -> Result<Self> {
        if !(8000..=192000).contains(&rate)
            || frames == 0
            || frames.saturating_add(lead) > rate as usize * 140
        {
            return Err("Unsupported capture duration or rate".into());
        }
        let stride = (rate as usize / 100).max(1);
        let count = (frames + lead) * route.width();
        let mut data = Vec::new();
        data.try_reserve_exact(count)
            .map_err(|_| "Not enough memory for this take. Choose fewer bars.")?;
        data.resize_with(count, AtomicU32::default);
        Ok(Self {
            rate,
            lead,
            expected,
            route,
            frames,
            stride,
            data: data.into_boxed_slice(),
            envelope: (0..frames.div_ceil(stride))
                .map(|_| Default::default())
                .collect(),
            held: Default::default(),
            layout_fault: AtomicBool::new(false),
            cursor: AtomicUsize::new(0),
            on: AtomicBool::new(false),
        })
    }
    pub fn route(&self) -> InputRoute {
        self.route
    }
    pub fn arm(&self) {
        self.on.store(true, Release)
    }
    pub fn position(&self) -> usize {
        self.cursor.load(Acquire)
    }
    pub fn done(&self) -> bool {
        self.position() >= self.lead + self.frames || self.layout_fault.load(Acquire)
    }
    pub fn push<T: Sample>(&self, samples: &[T], channels: usize)
    where
        f32: FromSample<T>,
    {
        if !self.on.load(Acquire) || self.done() {
            return;
        }
        if channels == 0
            || self
                .expected
                .is_some_and(|n| n != channels || !samples.len().is_multiple_of(n))
        {
            self.layout_fault.store(true, Release);
            return;
        }
        let width = self.route.width();
        let mut at = self.cursor.load(Relaxed);
        let mut column = at.saturating_sub(self.lead) / self.stride;
        let mut edge = self.lead + (column + 1) * self.stride;
        let mut peaks = [0f32; 2];
        let mut held = [SampleValue::default(); 2];
        // One producer, no allocation, one cursor publication per callback.
        // The count-in may end anywhere within an interleaved input buffer.
        for frame in samples.chunks_exact(channels) {
            if at == self.lead + self.frames {
                break;
            }
            let current = self.route.pick(frame);
            for i in 0..width {
                let x = current[i];
                self.data[at * width + i].store(x.dry.to_bits(), Relaxed);
                if at >= self.lead {
                    let abs = x.dry.abs();
                    peaks[i] = peaks[i].max(abs);
                    held[i].dry = held[i].dry.max(abs);
                    held[i].clipped |= x.clipped;
                    held[i].invalid |= x.invalid;
                }
            }
            at += 1;
            if at == edge {
                for (i, x) in peaks.iter_mut().take(width).enumerate() {
                    self.envelope[column][i].fetch_max(x.to_bits(), Relaxed);
                    *x = 0.;
                }
                column += 1;
                edge += self.stride;
            }
        }
        for (i, x) in held.iter().take(width).enumerate() {
            if peaks[i] > 0. {
                self.envelope[column][i].fetch_max(peaks[i].to_bits(), Relaxed);
            }
            if x.clipped {
                self.held[i].clipped.store(true, Relaxed);
            }
            if x.invalid {
                self.held[i].invalid.store(true, Relaxed);
            }
            self.held[i].peak.fetch_max(x.dry.to_bits(), Relaxed);
        }
        self.cursor.store(at, Release)
    }
    pub fn finish(&self) -> Result<Asset> {
        self.on.store(false, Release);
        let end = self.position();
        if end <= self.lead {
            return Err(if self.layout_fault.load(Acquire) {
                "Input layout changed. Check devices before recording again."
            } else {
                "No recorded audio after count-in"
            }
            .into());
        }
        let width = self.route.width();
        let samples = self.data[self.lead * width..end * width]
            .chunks_exact(width)
            .map(|v| {
                [
                    f32::from_bits(v[0].load(Relaxed)),
                    f32::from_bits(v[width - 1].load(Relaxed)),
                ]
            })
            .collect();
        Asset::pcm(samples, self.rate, width as u16)
    }
}

/// Analysis stores the source seconds and periodicity, even when snapping for a pattern.
pub fn analyse(
    p: &Project,
    source: &str,
    from: u64,
    to: u64,
    at: u64,
    preset: &str,
    grid: u64,
) -> Result<Block> {
    let asset = p.media.get(source).ok_or("Missing source recording")?;
    let data = asset.mono_region(from, to)?;
    transcribe(p, source, &data, at, preset, grid)
}

/// Take the line from the selected block's actual inputs. Preserve source time
/// for the singer, unaffected by a playback speed adjustment or track effects.
pub fn analyse_block(
    p: &Project,
    id: Id,
    at: u64,
    preset: &str,
    grid: u64,
    cancel: &AtomicBool,
) -> Result<Block> {
    let Some(Block {
        kind:
            Kind::Audio {
                source,
                from,
                to,
                channels,
                ..
            },
        ..
    }) = p.blocks.get(&id)
    else {
        return Err("Choose an audio block".into());
    };
    let input = p.blocks[&id].input_source().unwrap_or(source);
    let asset = p.media.get(input).ok_or("Missing source recording")?;
    if to <= from || *to > asset.frames || to - from > 57_600_000 {
        return Err(format!(
            "Choose a trimmed part up to {} seconds at this rate. The original stays in Blocks.",
            57_600_000 / asset.rate
        ));
    }
    let stage = channels.processor(asset)?;
    let mut reader = asset.reader()?;
    let mut data = Vec::with_capacity((to - from) as usize);
    for frame in *from..*to {
        if frame.is_multiple_of(4096) && cancel.load(Acquire) {
            return Err("Analysis cancelled. Original audio kept.".into());
        }
        let [l, r] = stage.native(&mut reader, frame)?;
        data.push((l + r) * 0.5);
    }
    if cancel.load(Acquire) {
        return Err("Analysis cancelled. Original audio kept.".into());
    }
    transcribe(p, source, &data, at, preset, grid)
}
fn transcribe(
    p: &Project,
    source: &str,
    data: &[f32],
    at: u64,
    preset: &str,
    grid: u64,
) -> Result<Block> {
    let asset = &p.media[source];
    let detected = looproom_core::transcribe(data, asset.rate);
    if detected.is_empty() {
        return Err("No steady pitch. Keep the vocal or try a clearer single line.".into());
    }
    let map = |seconds: f32| {
        let tick = p
            .tick(p.frame(at) + (seconds as f64 * RATE as f64).round() as u64)
            .saturating_sub(at);
        if grid > 1 {
            (tick + grid / 2) / grid * grid
        } else {
            tick
        }
    };
    let mut length = map(data.len() as f32 / asset.rate as f32).max(1);
    let mut notes = Vec::with_capacity(detected.len());
    for n in detected {
        let start = map(n.start);
        let end = map(n.end).max(start + grid.max(1));
        let mut note = Note::new(n.midi, start, end - start);
        note.performance = Some([n.start, n.end, n.confidence]);
        let a = ((n.start * asset.rate as f32) as usize).min(data.len());
        let b = ((n.end * asset.rate as f32) as usize).clamp(a, data.len());
        let peak = data[a..b].iter().fold(0f32, |v, s| v.max(s.abs()));
        note.velocity = (0.45 + 0.55 * peak.sqrt()).clamp(0.35, 1.);
        notes.push(note);
        length = length.max(end);
    }
    Ok(Block {
        id: 0,
        name: "New melody".into(),
        length,
        kind: Kind::Notes {
            preset: preset.into(),
            strum_ms: 0,
            playing: Playing::default(),
            notes,
            source: Some(source.to_owned()),
        },
    })
}
pub fn audition_block(id: &str) -> Result<Block> {
    let preset = looproom_instruments::preset(id).ok_or("Unknown sound")?;
    let phrase = if preset.id == "picked-bass" {
        &[
            (0., 1.5, 33),
            (1.5, 0.5, 38),
            (2.5, 0.36, 36),
            (3., 0.9, 31),
        ][..]
    } else if preset.legato() {
        &[(0., 1., 62), (1., 1.5, 69), (2.5, 0.5, 67), (3., 0.65, 65)][..]
    } else {
        looproom_instruments::audition(preset.family)
    };
    let notes: Vec<Note> = phrase
        .iter()
        .map(|&(at, len, k)| {
            Note::new(
                k,
                (at * PPQ as f32).round() as u64,
                ((len * PPQ as f32).round() as u64).max(1),
            )
        })
        .collect();
    let end = notes.iter().map(|n| n.at + n.len).max().unwrap_or(BAR);
    Ok(Block::notes(preset.name, id, end, notes))
}

/// Live readings describe the last 50 ms. Held readings exclude the count-in.
#[derive(Debug, Default, Clone, Copy)]
pub struct InputLevel {
    pub frames: usize,
    pub capacity: usize,
    pub rate: u32,
    pub live: f32,
    pub rms: f32,
    pub peak: f32,
    pub clipped: bool,
    pub invalid: bool,
}
impl Capture {
    /// The cursor publishes completed sample writes. Read on the display thread.
    pub fn channel_level(&self, i: usize) -> Option<InputLevel> {
        let width = self.route.width();
        if i >= width {
            return None;
        }
        let end = self.position();
        let start = end
            .saturating_sub(self.rate as usize / 20)
            .max(if end > self.lead { self.lead } else { 0 });
        let mut live = 0f32;
        let mut sum = 0f64;
        for frame in self.data[start * width..end * width].chunks_exact(width) {
            let x = f32::from_bits(frame[i].load(Relaxed));
            live = live.max(x.abs());
            sum += f64::from(x) * f64::from(x)
        }
        Some(InputLevel {
            frames: end.saturating_sub(self.lead),
            capacity: self.frames,
            rate: self.rate,
            live,
            rms: (sum / (end - start).max(1) as f64).sqrt() as f32,
            peak: f32::from_bits(self.held[i].peak.load(Relaxed)),
            clipped: self.held[i].clipped.load(Relaxed),
            invalid: self.held[i].invalid.load(Relaxed) || self.layout_fault.load(Acquire),
        })
    }
    pub fn level(&self) -> InputLevel {
        let mut all = self.channel_level(0).unwrap();
        if let Some(r) = self.channel_level(1) {
            all.peak = all.peak.max(r.peak);
            all.live = all.live.max(r.live);
            all.rms = ((all.rms * all.rms + r.rms * r.rms) * 0.5).sqrt();
            all.invalid |= r.invalid;
            all.clipped |= r.clipped;
        }
        all
    }
    pub fn channel_envelope(&self, i: usize, columns: usize) -> Option<Vec<f32>> {
        if i >= self.route.width() {
            return None;
        }
        let count = self
            .position()
            .saturating_sub(self.lead)
            .div_ceil(self.stride);
        let width = columns.clamp(1, 2048).min(self.envelope.len());
        let mut peaks = vec![0f32; width];
        for (j, row) in self.envelope[..count].iter().enumerate() {
            let slot = j * width / self.envelope.len();
            peaks[slot] = peaks[slot].max(f32::from_bits(row[i].load(Relaxed)));
        }
        Some(peaks)
    }
    pub fn envelope(&self, columns: usize) -> Vec<f32> {
        let mut peaks = self.channel_envelope(0, columns).unwrap();
        if let Some(right) = self.channel_envelope(1, columns) {
            for (a, b) in peaks.iter_mut().zip(right) {
                *a = a.max(b)
            }
        }
        peaks
    }
}
#[cfg(test)]
mod input_meter_tests {
    use super::*;
    #[test]
    fn count_in_and_unarmed_samples_do_not_pollute_the_take_or_hold_a_clip_light() {
        let c = Capture::new(8000, 4, 8000).unwrap();
        c.push(&[1.0f32; 80], 1);
        assert_eq!(c.position(), 0);
        c.arm();
        c.push(&[1.1f32, f32::NAN, -1., 0.75], 1);
        let first = c.level();
        assert_eq!(first.frames, 0);
        assert_eq!(first.peak, 0.);
        assert!(!first.clipped && !first.invalid);
        assert!(c.envelope(240).iter().all(|&v| v == 0.));
        c.push(&[0.25f32; 400], 1);
        let good = c.level();
        assert_eq!((good.frames, good.capacity, good.rate), (400, 8000, 8000));
        assert_eq!((good.live, good.rms, good.peak), (0.25, 0.25, 0.25));
        c.push(&[0.0f32; 800], 1);
        let trailing = c.level();
        assert_eq!((trailing.live, trailing.rms, trailing.peak), (0., 0., 0.25));
        assert!(!trailing.invalid && !trailing.clipped);
        assert_eq!(c.finish().unwrap().frames, 1200);
    }

    #[test]
    fn warning_latches_even_if_the_mono_fold_hides_a_channel_peak() {
        let c = Capture::new(44100, 0, 44100).unwrap();
        c.arm();
        c.push(&[1.25f32, -1.25, 0.25, 0.5], 2);
        assert_eq!(c.level().peak, 0.375);
        assert!(c.level().clipped);
        c.push(&[f32::NAN, 0.5], 2);
        c.push(&[0.0f32; 22050], 1);
        let s = c.level();
        assert!(s.invalid && s.clipped);
        assert_eq!(s.live, 0.);
        let a = c.finish().unwrap();
        assert_eq!(a.mono_region(0, 3).unwrap(), vec![0., 0.375, 0.]);
    }

    #[test]
    fn atomic_preview_covers_first_last_and_partial_callback_buckets() {
        let c = Capture::new(48000, 13, 48001).unwrap();
        c.arm();
        let mut v = vec![0.0f32; 48014];
        v[13] = 0.1;
        v[13 + 479] = 0.8;
        v[13 + 480] = -0.375;
        v[48013] = -0.9;
        for chunk in v.chunks(137) {
            c.push(chunk, 1);
        }
        let a = c.envelope(999999);
        assert!(a.len() <= 2048);
        assert_eq!(a[0], 0.8);
        assert_eq!(a[1], 0.375);
        assert_eq!(a.last(), Some(&0.9));
        assert_eq!(c.envelope(1), vec![0.9]);
        assert_eq!(c.level().peak, 0.9);
        assert!(c.done());
    }
}

#[cfg(test)]
mod input_bits {
    use super::*;
    #[test]
    fn a_finite_mono_input_keeps_its_dry_bits_including_signed_silence() {
        let source = [-0.0f32, 0.0, 0.02, -0.04, -0.0];
        let input = Capture::new(48000, 3, source.len()).unwrap();
        input.arm();
        input.push(&[0.91f32, 0.9, 0.8], 1);
        input.push(&source, 1);
        let captured = input.finish().unwrap();
        let mut reader = captured.reader().unwrap();
        for (i, v) in source.iter().enumerate() {
            let y = reader.get(i as u64).unwrap()[0];
            assert_eq!(y.to_bits(), v.to_bits(), "Input frame {i}");
        }
    }
}
