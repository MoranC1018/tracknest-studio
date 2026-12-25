//! Profile-based, off-line spectral attenuation. Each bin can only lose
//! gain. A short finite release gives identical samples for a cropped
//! preview and the corresponding part of a full-length render.
use super::*;
use std::f64::consts::{PI, TAU};

type Pair = [f64; 2];

struct Analysis {
    n: usize,
    hop: usize,
    bit_reversed: Vec<usize>,
    roots: Vec<Pair>,
    window: Vec<f64>,
}

impl Analysis {
    fn new(rate: u32) -> Self {
        let n = (rate as usize / 50).next_power_of_two();
        let hop = n / 4;
        let bit_reversed = (0..n)
            .map(|j| j.reverse_bits() >> (usize::BITS - n.ilog2()))
            .collect();
        let roots = (0..n / 2)
            .map(|j| {
                let (s, c) = (-TAU * j as f64 / n as f64).sin_cos();
                [c, s]
            })
            .collect();
        let window = (0..n)
            .map(|j| (PI * (j as f64 + 0.5) / n as f64).sin())
            .collect();
        Self {
            n,
            hop,
            bit_reversed,
            roots,
            window,
        }
    }

    /// Unscaled radix-2 transform. Synthesis combines the reciprocal
    /// length with the gain of the two overlapping square-root windows.
    fn fft(&self, bins: &mut [Pair], inverse: bool) {
        for (i, &j) in self.bit_reversed.iter().enumerate() {
            if i < j {
                bins.swap(i, j);
            }
        }
        let mut block = 2;
        while block <= self.n {
            let half = block / 2;
            let stride = self.n / block;
            for group in bins.chunks_exact_mut(block) {
                let (left, right) = group.split_at_mut(half);
                for (k, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let [u, v] = self.roots[k * stride];
                    let v = if inverse { -v } else { v };
                    let real = b[0] * u - b[1] * v;
                    let imag = b[0] * v + b[1] * u;
                    *b = [a[0] - real, a[1] - imag];
                    a[0] += real;
                    a[1] += imag;
                }
            }
            block *= 2;
        }
    }
    fn analyse(&self, bins: &mut [Pair], input: impl Iterator<Item = f32>) {
        for ((z, x), &w) in bins.iter_mut().zip(input).zip(&self.window) {
            *z = [w * f64::from(x), 0.];
        }
        self.fft(bins, false);
    }
}
fn squared([a, b]: Pair) -> f64 {
    a * a + b * b
}
fn power(x: &[f64], i: usize) -> f64 {
    x[i.saturating_sub(1)] + 2. * x[i] + x[(i + 1).min(x.len() - 1)]
}

struct Input {
    bins: Vec<Pair>,
    floor: f64,
    noise: Vec<f64>,
    power: Vec<f64>,
    previous: Vec<Pair>,
    result: Vec<f64>,
}
impl Input {
    fn measure(
        a: &Asset,
        fft: &Analysis,
        lane: usize,
        p: Profile,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        let n = fft.n;
        let mut reader = a.reader()?;
        let mut next = p.from;
        let mut samples = vec![0.; n];
        let mut bins = vec![[0.; 2]; n];
        let count = n / 2 + 1;
        let mut noise = vec![0.; count];
        let mut windows = 0;
        let mut square = 0.;
        let mut copied = 0;
        while next + (n - copied) as u64 <= p.to {
            check_cancel(cancel)?;
            for v in &mut samples[copied..] {
                *v = reader.get(next)?[lane];
                let y = f64::from(*v);
                square += y * y;
                next += 1;
            }
            fft.analyse(&mut bins, samples.iter().copied());
            for (b, s) in bins.iter().zip(&mut noise) {
                *s += squared(*b);
            }
            windows += 1;
            samples.copy_within(fft.hop.., 0);
            copied = n - fft.hop;
        }
        if windows == 0 || !square.is_finite() || square < (next - p.from) as f64 * 1e-12 {
            let side = if a.channels == 1 {
                "recording"
            } else if lane == 0 {
                "left input"
            } else {
                "right input"
            };
            return Err(format!("The {side} has no measurable noise here. Try a different sample or choose one side."));
        }
        let energy = (0..count)
            .map(|k| power(&noise, k) / f64::from(windows))
            .collect();
        Ok(Self {
            bins,
            noise: energy,
            floor: 10_f64.powf(-f64::from(p.db) / 20.),
            power: vec![0.; count],
            previous: vec![[0.; 2]; count],
            result: vec![0.; n],
        })
    }
    fn run(&mut self, fft: &Analysis, lane: usize, samples: &[[f32; 2]]) {
        let n = fft.n;
        fft.analyse(&mut self.bins, samples.iter().map(|v| v[lane]));
        for (p, b) in self.power.iter_mut().zip(&self.bins) {
            *p = squared(*b);
        }
        for (k, prev) in self.previous.iter_mut().enumerate() {
            // Use the same three-bin neighborhood in the local and
            // learned powers. Open quickly on a strong partial or attack.
            let voice = power(&self.power, k);
            let room = 3.7 * self.noise[k];
            let estimated = voice * voice / (voice * voice + room * room + 1e-40);
            let gain = self.floor + (1. - self.floor) * estimated;
            let smooth = gain
                .max(0.70 * prev[0] + 0.30 * gain)
                .max(0.4 * prev[1] + 0.6 * gain);
            *prev = [gain, prev[0]];
            self.bins[k] = self.bins[k].map(|v| v * smooth);
            if k != 0 && k != n / 2 {
                let [x, y] = self.bins[k];
                self.bins[n - k] = [x, -y];
            }
        }
        fft.fft(&mut self.bins, true);
        // At a quarter-window stride the sum of the four squared
        // windows is exactly 2. Account for the inverse FFT scale too.
        for ((y, b), &w) in self.result.iter_mut().zip(&self.bins).zip(&fft.window) {
            *y += b[0] * w / (2. * n as f64);
        }
    }
    fn advance(&mut self, fft: &Analysis) {
        self.result.copy_within(fft.hop.., 0);
        self.result[fft.n - fft.hop..].fill(0.);
    }
}
/// Prepare a paged native-rate signal off the audio thread. Render preserves
/// untouched inputs. Each preview isolates only the profiled input(s).
pub fn process(
    a: &Asset,
    profiles: [Option<Profile>; 2],
    range: Range<u64>,
    mode: Signal,
    cancel: &AtomicBool,
) -> Result<Asset> {
    check_cancel(cancel)?;
    if !(8000..=192000).contains(&a.rate)
        || !(1..=2).contains(&a.channels)
        || a.frames > u64::from(a.rate) * 86400
        || range.start >= range.end
        || range.end > a.frames
        || profiles.iter().all(Option::is_none)
        || (a.channels == 1 && profiles[1].is_some())
    {
        return Err("Choose an audible input and a valid preview range.".into());
    }
    let fft = Analysis::new(a.rate);
    let mut sides = [None, None];
    for (i, p) in profiles.into_iter().enumerate() {
        if let Some(p) = p {
            p.validate(a)?;
            if mode != Signal::Original {
                sides[i] = Some(Input::measure(a, &fft, i, p, cancel)?);
            }
        }
    }
    let hop = fft.hop as i64;
    let start = range.start as i64;
    let end = range.end as i64;
    // Three windows contribute before this hop, and two earlier
    // estimates drive the release. Never restart at the cursor.
    let mut now = (start / hop - 5).max(-3) * hop;
    let mut source = a.reader()?;
    let mut buffer = vec![[0.; 2]; fft.n];
    let mut written = crate::decode::PcmCache::new()?;
    let mut offset = 0;
    while now < end {
        check_cancel(cancel)?;
        for (i, sample) in buffer.iter_mut().enumerate().skip(offset) {
            let frame = now + i as i64;
            *sample = if (0..a.frames as i64).contains(&frame) {
                source.get(frame as u64)?
            } else {
                [0.; 2]
            };
        }
        for (i, ch) in sides.iter_mut().enumerate() {
            if let Some(ch) = ch {
                ch.run(&fft, i, &buffer);
            }
        }
        for t in now.max(start)..(now + hop).min(end) {
            let j = (t - now) as usize;
            for (i, ch) in sides.iter().enumerate().take(a.channels as usize) {
                let dry = buffer[j][i];
                let x = match ch {
                    Some(s) if mode == Signal::Removed => dry - s.result[j] as f32,
                    Some(s) => s.result[j] as f32,
                    None if mode == Signal::Render
                        || (mode == Signal::Original && profiles[i].is_some()) =>
                    {
                        dry
                    }
                    None => 0.,
                };
                written.push(x)?;
            }
        }
        for ch in sides.iter_mut().flatten() {
            ch.advance(&fft);
        }
        buffer.copy_within(fft.hop.., 0);
        offset = fft.n - fft.hop;
        now += hop;
    }
    check_cancel(cancel)?;
    let frames = range.end - range.start;
    written.finish(a.rate, a.channels, frames, 0..frames)
}
