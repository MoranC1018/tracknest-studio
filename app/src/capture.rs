//! The input callback and the offline rehearsal feed exactly the same preallocated buffer.
use crate::project::*;
use cpal::{FromSample, Sample};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
pub struct Capture {
    pub rate: u32,
    pub lead: usize,
    data: Box<[AtomicU32]>,
    cursor: AtomicUsize,
    on: AtomicBool,
    stride: usize,
    envelope: Box<[AtomicU32]>,
    peak: AtomicU32,
    clipped: AtomicBool,
    invalid: AtomicBool,
}
impl Capture {
    pub fn new(rate: u32, lead: usize, frames: usize) -> Result<Self> {
        if !(8000..=192000).contains(&rate)
            || frames == 0
            || frames.saturating_add(lead) > rate as usize * 140
        {
            return Err("Unsupported capture duration or rate".into());
        }
        let stride = (rate as usize / 100).max(1);
        Ok(Self {
            rate,
            lead,
            stride,
            envelope: (0..frames.div_ceil(stride))
                .map(|_| AtomicU32::new(0))
                .collect(),
            peak: AtomicU32::new(0),
            clipped: AtomicBool::new(false),
            invalid: AtomicBool::new(false),
            data: (0..frames + lead).map(|_| AtomicU32::new(0)).collect(),
            cursor: AtomicUsize::new(0),
            on: AtomicBool::new(false),
        })
    }
    pub fn arm(&self) {
        self.on.store(true, Release)
    }
    pub fn position(&self) -> usize {
        self.cursor.load(Acquire)
    }
    pub fn done(&self) -> bool {
        self.position() >= self.data.len()
    }
    pub fn push<T: Sample>(&self, samples: &[T], channels: usize)
    where
        f32: FromSample<T>,
    {
        if !self.on.load(Acquire) || channels == 0 {
            return;
        }
        let mut at = self.cursor.load(Relaxed);
        // One producer, bounded work and no allocation. A callback can split
        // a waveform column or straddle the count-in, including at 44.1 kHz.
        let mut column = at.saturating_sub(self.lead) / self.stride;
        let mut edge = self.lead + (column + 1) * self.stride;
        let mut local_peak = 0.0f32;
        let mut take_peak = 0.0f32;
        let mut clipped = false;
        let mut invalid = false;
        for f in samples.chunks_exact(channels) {
            if at == self.data.len() {
                break;
            }
            // IEEE addition preserves both signs of a mono zero when the
            // accumulator starts at negative zero. The take hash covers bits.
            let mut sum = -0.0_f32;
            for &v in f {
                let sample = f32::from_sample(v);
                if at >= self.lead {
                    invalid |= !sample.is_finite();
                    clipped |= sample.is_finite() && sample.abs() >= 1.;
                }
                sum += sample;
            }
            let dry = if sum.is_finite() {
                (sum / channels as f32).clamp(-1., 1.)
            } else {
                0.
            };
            self.data[at].store(dry.to_bits(), Relaxed);
            if at >= self.lead {
                local_peak = local_peak.max(dry.abs());
                take_peak = take_peak.max(dry.abs());
                if at + 1 == edge {
                    self.envelope[column].fetch_max(local_peak.to_bits(), Relaxed);
                    local_peak = 0.;
                    column += 1;
                    edge += self.stride;
                }
            }
            at += 1;
        }
        if local_peak > 0. {
            self.envelope[column].fetch_max(local_peak.to_bits(), Relaxed);
        }
        if clipped {
            self.clipped.store(true, Relaxed);
        }
        if invalid {
            self.invalid.store(true, Relaxed);
        }
        self.peak.fetch_max(take_peak.to_bits(), Relaxed);
        self.cursor.store(at, Release)
    }
    pub fn finish(&self) -> Result<Asset> {
        self.on.store(false, Release);
        let at = self.position();
        if at <= self.lead {
            return Err("No recorded audio after count-in".into());
        }
        Asset::mono(
            self.data[self.lead..at]
                .iter()
                .map(|x| f32::from_bits(x.load(Relaxed)))
                .collect(),
            self.rate,
        )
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
    let asset = p.media.get(source).ok_or("Missing source recording")?;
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
            notes,
            source: Some(source.to_owned()),
        },
    })
}
pub fn audition_block(id: &str) -> Result<Block> {
    let preset = looproom_instruments::preset(id).ok_or("Unknown sound")?;
    let notes: Vec<Note> = looproom_instruments::audition(preset.family)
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
    /// Read on the GUI thread. The cursor publishes completed sample writes.
    pub fn level(&self) -> InputLevel {
        let end = self.position();
        let start = end
            .saturating_sub(self.rate as usize / 20)
            .max(if end > self.lead { self.lead } else { 0 });
        let mut live = 0f32;
        let mut sum = 0f64;
        for v in &self.data[start..end] {
            let x = f32::from_bits(v.load(Relaxed));
            live = live.max(x.abs());
            sum += f64::from(x) * f64::from(x);
        }
        InputLevel {
            frames: end.saturating_sub(self.lead),
            capacity: self.data.len() - self.lead,
            rate: self.rate,
            live,
            rms: (sum / (end - start).max(1) as f64).sqrt() as f32,
            peak: f32::from_bits(self.peak.load(Relaxed)),
            clipped: self.clipped.load(Relaxed),
            invalid: self.invalid.load(Relaxed),
        }
    }
    pub fn envelope(&self, columns: usize) -> Vec<f32> {
        let count = self
            .position()
            .saturating_sub(self.lead)
            .div_ceil(self.stride);
        let width = columns.clamp(1, 2048).min(self.envelope.len());
        let mut peaks = vec![0f32; width];
        for (i, v) in self.envelope[..count].iter().enumerate() {
            let slot = i * width / self.envelope.len();
            peaks[slot] = peaks[slot].max(f32::from_bits(v.load(Relaxed)));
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
