//! Pure six-second wired return measurement. No input or output streams.
use crate::project::*;
pub const FRAMES: u64 = 6 * RATE as u64;
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    pub offset: i64,
    pub spread: i64,
    pub drift: i64,
    pub minimum: f32,
    pub inverted: [bool; 2],
}
// One short tapered sweep in the centre of each 1.2 second window.
// Alternating sweeps avoid treating an adjacent pulse as the same event.
const CUES: usize = 5;
const SWEEP: f64 = 0.032;
fn reference(n: usize, t: f64) -> f32 {
    if !(0.0..SWEEP).contains(&t) {
        return 0.;
    }
    let (from, to) = [
        (340., 2720.),
        (2540., 400.),
        (600., 2890.),
        (2860., 640.),
        (420., 2480.),
    ][n];
    let ramp = (t.min(SWEEP - t) / 0.003).min(1.);
    let cycles = t * (from + (to - from) * t / (2. * SWEEP));
    (ramp * ramp * (std::f64::consts::TAU * cycles).sin()) as f32
}
fn centre(n: usize, rate: u32) -> usize {
    ((6 * n + 3) * rate as usize + 2) / 5
}
/// A temporary arrangement. Both outputs carry the same signal below -30 dBFS.
/// No content, count-in or processing from the musician's project is included.
pub fn score() -> Result<Project> {
    let mut data = vec![[0.; 2]; FRAMES as usize];
    for i in 0..CUES {
        let start = centre(i, RATE);
        for (n, pair) in data[start..start + (SWEEP * f64::from(RATE)) as usize]
            .iter_mut()
            .enumerate()
        {
            *pair = [0.025 * reference(i, n as f64 / f64::from(RATE)); 2];
        }
    }
    let mut p = Project::new();
    p.master_db = 0.;
    let block = p.add_audio("Wired check", Asset::pcm(data, RATE, 2)?)?;
    let mut track = Track::new(p.alloc(), "Timing");
    track.clips.push(Placement::new(p.alloc(), block, 0));
    p.tracks.push(track);
    p.validate()?;
    Ok(p)
}

struct Template {
    samples: Vec<f32>,
    norm: f64,
}
impl Template {
    fn new(v: impl Iterator<Item = f32>) -> Self {
        let mut samples: Vec<_> = v.collect();
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        for x in &mut samples {
            *x -= mean;
        }
        let norm = samples.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
        Self { samples, norm }
    }
    // Signed, DC-independent normalized cross-correlation. Avoid treating
    // a near-silent window as a valid match after normalization.
    fn score(&self, x: &[f32]) -> f32 {
        let n = self.samples.len() as f64;
        let mut sum = 0.;
        let mut sum2 = 0.;
        let mut dot = 0.;
        for (&s, &v) in self.samples.iter().zip(x) {
            let a = f64::from(v);
            sum += a;
            sum2 += a * a;
            dot += a * f64::from(s);
        }
        let energy = sum2 - sum * sum / n;
        if energy < n * 1e-8 {
            return 0.;
        }
        (dot / (self.norm * energy).sqrt()).clamp(-1., 1.) as f32
    }
}
const WEAK: &str = "No clear wired return. Check the cable, selected input and level.";
const ECHO: &str = "More than one return. Turn off direct monitoring and check the wiring.";
fn locate(samples: &[[f32; 2]], rate: u32, channel: usize, n: usize) -> Result<(i64, f32)> {
    let k = centre(n, rate);
    let radius = rate as usize * 450 / 1000;
    let size = (SWEEP * f64::from(rate)).round() as usize;
    let raw: Vec<_> = samples[k - radius..k + radius + size]
        .iter()
        .map(|p| p[channel])
        .collect();
    let sweep: Vec<_> = (0..size)
        .map(|i| reference(n, i as f64 / f64::from(rate)))
        .collect();
    // Search on a grid above twice the highest sweep frequency. Keep the
    // original samples for refinement. Never round the input to milliseconds.
    let step = (rate as usize).div_ceil(12500);
    let coarse = Template::new(sweep.iter().step_by(step).copied());
    let part: Vec<_> = raw.iter().step_by(step).copied().collect();
    let hits: Vec<_> = part
        .windows(coarse.samples.len())
        .map(|x| coarse.score(x).abs())
        .collect();
    let (i, &best) = hits
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .ok_or(WEAK)?;
    if best < 0.55 {
        return Err(WEAK.into());
    }
    if hits
        .iter()
        .enumerate()
        .any(|(j, x)| i.abs_diff(j) * step > rate as usize / 500 && *x > 0.70 * best)
    {
        return Err(ECHO.into());
    }
    let full = Template::new(sweep.into_iter());
    let lower = (i * step).saturating_sub(step * 2);
    let upper = (i * step + step * 2).min(radius * 2);
    let corr = |j: usize| full.score(&raw[j..j + size]);
    let (index, quality) = (lower..=upper)
        .map(|j| (j, corr(j)))
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .ok_or(WEAK)?;
    if quality.abs() < 0.75 || index == 0 || index >= radius * 2 {
        return Err(WEAK.into());
    }
    let (a, b, c) = (corr(index - 1).abs(), quality.abs(), corr(index + 1).abs());
    let delta = if 2. * b > a + c {
        ((c - a) * 0.5 / (2. * b - a - c)).clamp(-0.5, 0.5)
    } else {
        0.
    };
    let frames =
        (index as f64 - radius as f64 + f64::from(delta)) * f64::from(RATE) / f64::from(rate);
    Ok((frames.round() as i64, quality))
}

/// Project frames. A positive number means the input came back late.
/// Only a complete, dry, finite, in-memory test capture is admissible.
pub fn measure(raw: &Asset) -> Result<Measurement> {
    let Content::Pcm(samples) = &raw.data else {
        return Err("Missing temporary return.".into());
    };
    if !(8000..=192000).contains(&raw.rate)
        || !(1..=2).contains(&raw.channels)
        || raw.frames != 6 * u64::from(raw.rate)
        || samples.len() as u64 != raw.frames
    {
        return Err("Timing test incomplete. Run the full six seconds.".into());
    }
    let width = raw.channels as usize;
    if samples
        .iter()
        .any(|p| p[..width].iter().any(|x| !x.is_finite() || x.abs() >= 1.))
    {
        return Err("Invalid or clipped return. Reduce the level before trying again.".into());
    }
    let mut offsets = [0i64; CUES];
    let mut inverted = [false; 2];
    let mut minimum = 1f32;
    for (n, offset) in offsets.iter_mut().enumerate() {
        for (ch, sign) in inverted.iter_mut().take(width).enumerate() {
            let (shift, quality) = locate(samples, raw.rate, ch, n)?;
            if n > 0 && *sign != (quality < 0.) {
                return Err("Return polarity changed during the check.".into());
            }
            *sign = quality < 0.;
            minimum = minimum.min(quality.abs());
            if ch == 0 {
                *offset = shift;
            } else if (shift - *offset).abs() > 4 {
                return Err("The input channels disagree. Check each channel separately.".into());
            } else {
                *offset = ((*offset + shift) as f64 * 0.5).round() as i64;
            }
        }
    }
    let drift = offsets[CUES - 1] - offsets[0];
    offsets.sort_unstable();
    let spread = offsets[CUES - 1] - offsets[0];
    if drift.abs() > 24 || spread > 48 {
        return Err("Too much drift or variation across the five returns. Check both devices' clock settings.".into());
    }
    Ok(Measurement {
        offset: offsets[CUES / 2],
        spread,
        drift,
        minimum,
        inverted,
    })
}
#[cfg(test)]
#[path = "timing_tests.rs"]
mod tests;
