//! Bounded, two-channel waveform similarity analysis. A single alignment
//! decision serves both sides, including material that cancels in mono.
use super::*;
use crate::media::Reader;

struct Region {
    source_start: u64,
    lanes: [bool; 2],
    data: Vec<[f32; 2]>,
    first: u64,
    end: u64,
    quiet: u64,
    attacks: Vec<u64>,
}
impl Region {
    fn advance(
        &mut self,
        reader: &mut Reader,
        range: std::ops::Range<u64>,
        rate: u64,
    ) -> Result<()> {
        let skip = (range.start - self.first) as usize;
        self.data.copy_within(skip.., 0);
        self.data.truncate(self.data.len() - skip);
        self.first = range.start;
        while self.end < range.end {
            let mut x = reader.get(self.source_start + self.end)?;
            for (sample, enabled) in x.iter_mut().zip(self.lanes) {
                if !enabled {
                    *sample = 0.;
                }
            }
            let level = x[0].abs().max(x[1].abs());
            if level > 0.0001 {
                if level > 0.004
                    && self.quiet >= rate / 200
                    && self
                        .attacks
                        .last()
                        .is_none_or(|i| self.end - i >= rate / 100)
                {
                    self.attacks.push(self.end);
                }
                self.quiet = 0;
            } else {
                self.quiet += 1;
            }
            self.data.push(x);
            self.end += 1;
        }
        Ok(())
    }
    fn align(&self, start: f64, span: f64, predicted: f64, rate: u32) -> i16 {
        const CHECKS: usize = 96;
        let radius = radius(rate);
        let reference: [i64; CHECKS] = std::array::from_fn(|i| {
            (start + span * (i as f64 + 0.5) / CHECKS as f64).round() as i64 - self.first as i64
        });
        let limit = self.data.len() as i64;
        let at = |i: i64| {
            if (0..limit).contains(&i) {
                self.data[i as usize]
            } else {
                [0.; 2]
            }
        };
        let left = reference.map(at);
        let power: f64 = left.iter().flatten().map(|&x| f64::from(x).powi(2)).sum();
        if power < 1e-12 {
            return 0;
        }
        let low = (-f64::from(radius) - predicted).ceil() as i32;
        let high = (f64::from(radius) - predicted).floor() as i32;
        let score = |lag: i32| {
            let mut sum = 0.;
            let mut dev = 0.;
            for (base, a) in reference.iter().zip(&left) {
                let b = at(*base + i64::from(lag));
                for k in 0..2 {
                    let y = f64::from(b[k]);
                    sum += y * y;
                    dev += (f64::from(a[k]) - y).powi(2);
                }
            }
            // Favor small offsets when silence or periodic sound gives ties.
            dev / (sum + power)
                + 0.0005 * ((predicted + f64::from(lag)) / f64::from(radius)).powi(2)
        };
        let step = (rate / 12000).max(1) as i32;
        let mut best = (-predicted.round() as i32).clamp(low, high);
        let mut least = score(best);
        for lag in (low..=high)
            .step_by(step as usize)
            .chain(std::iter::once(0i32.clamp(low, high)))
        {
            let error = score(lag);
            if error < least {
                least = error;
                best = lag;
            }
        }
        if step > 1 {
            for lag in low.max(best - step)..=high.min(best + step) {
                let error = score(lag);
                if error < least {
                    least = error;
                    best = lag;
                }
            }
        }
        ((predicted + f64::from(best)) * SUB).round() as i16
    }
}

pub(super) fn analyse(
    a: &Asset,
    settings: Settings,
    cancel: &AtomicBool,
) -> Result<(Vec<i16>, Vec<u64>)> {
    analyse_region(a, settings, cancel, 0..a.frames, [true; 2])
}

pub(super) fn analyse_region(
    a: &Asset,
    settings: Settings,
    cancel: &AtomicBool,
    range: std::ops::Range<u64>,
    lanes: [bool; 2],
) -> Result<(Vec<i16>, Vec<u64>)> {
    let frames = range.end - range.start;
    let (hop, slope) = (settings.hop(a.rate), settings.slope());
    let count = settings.count(a.rate, frames);
    let width = hop as f64 * slope;
    let mut shifts = Vec::with_capacity(count);
    shifts.push(0);
    let mut reader = a.reader()?;
    let mut region = Region {
        source_start: range.start,
        lanes,
        data: Vec::new(),
        first: 0,
        end: 0,
        quiet: 0,
        attacks: vec![],
    };
    // Stream once in source order. The largest possible lag and the
    // interpolation neighborhood fit on either side of the overlap.
    let margin = width.ceil() as u64 + 3 * hop + u64::from(a.rate) / 40 + 8;
    for i in 1..count {
        check(cancel)?;
        let origin = i as u64 * hop;
        region.advance(
            &mut reader,
            origin.saturating_sub(margin)..frames.min(origin + margin),
            u64::from(a.rate),
        )?;
        let last = f64::from(shifts[i - 1]) / SUB;
        let predicted = last + width - hop as f64;
        let offset = region.align((origin - hop) as f64 + last, width, predicted, a.rate);
        shifts.push(offset);
    }
    Ok((shifts, region.attacks))
}
