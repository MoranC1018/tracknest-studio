//! A single analysis map drives both input channels. Source trims are hard
//! boundaries for every filter tap, including when a placement starts mid-grain.
use super::*;
use crate::{
    channels::{Processor, Route},
    media::Reader,
};
use std::{f64::consts::PI, ops::Range, sync::OnceLock};

type Pair = [f32; 2];
const PHASES: usize = 256;
const TAPS: usize = 32;
const BANKS: usize = 64;
type Filter = [f32; TAPS];
struct Bank(Vec<Filter>);
static BANK: [OnceLock<Bank>; BANKS + 1] = [const { OnceLock::new() }; BANKS + 1];
fn bank(step: f64) -> &'static Bank {
    let bin = ((BANKS as f64 / step.max(1.)).floor() as usize).clamp(1, BANKS);
    BANK[bin].get_or_init(|| {
        let cutoff = bin as f64 / BANKS as f64;
        let phases = (0..=PHASES)
            .map(|phase| {
                let frac = phase as f64 / PHASES as f64;
                let coeffs: [f64; TAPS] = std::array::from_fn(|n| {
                    let d = n as f64 + 1. - (TAPS / 2) as f64 - frac;
                    let x = d * PI;
                    let t = x * 2. / TAPS as f64;
                    let window = 0.42 + 0.5 * t.cos() + 0.08 * (2. * t).cos();
                    let sinc = if x == 0. {
                        cutoff
                    } else {
                        (x * cutoff).sin() / x
                    };
                    window * sinc
                });
                let sum = coeffs.iter().sum::<f64>();
                coeffs.map(|c| (c / sum) as f32)
            })
            .collect();
        Bank(phases)
    })
}

// Two independent page cursors prevent a page-boundary reread on every
// crossfade. A tiny direct-mapped cache shares native processing across taps.
#[derive(Clone)]
struct Head {
    reader: Reader,
    ring: Option<Box<[(u64, Pair); 64]>>,
}
impl Head {
    fn new(a: &Asset) -> Result<Self> {
        Ok(Self {
            reader: a.reader()?,
            ring: None,
        })
    }
    fn sample(
        &mut self,
        processor: &Processor,
        filter: &Bank,
        range: &Range<u64>,
        pos: f64,
    ) -> Result<Pair> {
        let pos = pos.clamp(range.start as f64, (range.end - 1) as f64);
        let start = pos as i64 + 1 - (TAPS / 2) as i64;
        let phase = (pos.fract() * PHASES as f64).round() as usize;
        let mut out = [0.; 2];
        let cache = self
            .ring
            .get_or_insert_with(|| Box::new([(u64::MAX, [0.; 2]); 64]));
        for (i, k) in filter.0[phase].iter().enumerate() {
            let n = (start + i as i64).clamp(range.start as i64, (range.end - 1) as i64) as u64;
            let v = &mut cache[n as usize & 63];
            if v.0 != n {
                *v = (n, processor.native(&mut self.reader, n)?);
            }
            out[0] += k * v.1[0];
            out[1] += k * v.1[1];
        }
        Ok(out)
    }
}
/// A single pitch-shifting head for key-mapped attacks. Reuse the same
/// bounded polyphase filter as time edits, without granular time warping.
#[derive(Clone)]
pub(crate) struct SampleReader {
    head: Head,
    transpose: Option<(Processor, &'static Bank)>,
    range: Range<u64>,
    step: f64,
}
impl SampleReader {
    pub(crate) fn new(a: &Asset, step: f64) -> Result<Self> {
        // At the recorded rate and pitch, every read is already on an
        // integer sample. Avoid the taps (and their round-off in silence).
        let transpose = if step == 1. {
            None
        } else {
            Some((Arc::new(Route::default()).processor(a)?, bank(step)))
        };
        Ok(Self {
            head: Head::new(a)?,
            transpose,
            range: 0..a.frames,
            step,
        })
    }
    pub(crate) fn read(&mut self, frame: u64) -> Result<Pair> {
        let Some((processor, filter)) = &self.transpose else {
            return self.head.reader.get(frame.min(self.range.end - 1));
        };
        self.head
            .sample(processor, filter, &self.range, frame as f64 * self.step)
    }
}
fn smooth(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone)]
pub(crate) struct Playback {
    map: Arc<Map>,
    processor: Processor,
    heads: [Head; 2],
    filter: &'static Bank,
    direct_filter: &'static Bank,
    trim: Range<u64>,
    origin: u64,
    offset: u64,
    step: f64,
    hop: f64,
    slope: f64,
    guard: f64,
}
impl Playback {
    pub fn new(
        a: &Asset,
        route: &Arc<Route>,
        map: Arc<Map>,
        trim: Range<u64>,
        speed: f32,
        offset: u64,
    ) -> Result<Self> {
        let step = f64::from(a.rate) / f64::from(RATE) * f64::from(speed) / map.settings().length;
        Self::build(a, route, map, trim, offset, step, 0)
    }
    pub(crate) fn matches_region(&self, map: &Arc<Map>, range: &Range<u64>) -> bool {
        Arc::ptr_eq(&self.map, map) && &self.trim == range
    }
    pub(crate) fn native_region(a: &Asset, map: Arc<Map>, trim: Range<u64>) -> Result<Self> {
        let origin = trim.start;
        Self::build(a, &Arc::new(Route::default()), map, trim, 0, 1., origin)
    }
    fn build(
        a: &Asset,
        route: &Arc<Route>,
        map: Arc<Map>,
        trim: Range<u64>,
        offset: u64,
        step: f64,
        origin: u64,
    ) -> Result<Self> {
        let settings = map.settings();
        let slope = settings.slope();
        let filter = bank(step * slope);
        Ok(Self {
            map,
            processor: route.processor(a)?,
            heads: [Head::new(a)?, Head::new(a)?],
            filter,
            direct_filter: bank(step),
            trim,
            origin,
            step,
            offset,
            slope,
            hop: settings.hop(a.rate) as f64,
            guard: f64::from(a.rate) * 0.002,
        })
    }
    fn read(&mut self, k: usize, where_: f64) -> Result<Pair> {
        self.heads[k & 1].sample(&self.processor, self.filter, &self.trim, where_)
    }
    /// Distance to the closest preserved attack. Search is bounded and
    /// independent of the direction of playback or the previous seek.
    fn distance(&self, p: f64) -> f64 {
        let starts = &self.map.attacks;
        let i = starts.partition_point(|x| (*x as f64) < p);
        let mut d = f64::INFINITY;
        if i > 0 {
            d = p - starts[i - 1] as f64;
        }
        if let Some(x) = starts.get(i) {
            d = d.min(*x as f64 - p);
        }
        d
    }
    fn protect(&self, x: f64) -> f64 {
        let edge = (x - self.trim.start as f64).min(self.trim.end as f64 - x);
        smooth(edge / self.guard).min(smooth(
            self.distance(x - self.origin as f64) / self.guard - 1.,
        ))
    }
    pub fn frame(&mut self, age: u64) -> Result<Pair> {
        let position = self.offset + age;
        let point = self.trim.start as f64 + position as f64 * self.step;
        let relative = point - self.origin as f64;
        let k = (relative / self.hop) as usize;
        let within = relative - k as f64 * self.hop;
        let left = point + f64::from(self.map.shifts[k]) / SUB + within * (self.slope - 1.);
        let right = point
            + f64::from(self.map.shifts[k + 1]) / SUB
            + (within - self.hop) * (self.slope - 1.);
        let blend = smooth(within / self.hop);
        let common = self.protect(point);
        let a = (1. - blend) * common * self.protect(left);
        let b = blend * common * self.protect(right);
        let direct = (1. - a - b).max(0.);
        let mut out = [0.; 2];
        for (j, x, w) in [(k, left, a as f32), (k + 1, right, b as f32)] {
            if w > 0. {
                let v = self.read(j, x)?;
                out[0] += w * v[0];
                out[1] += w * v[1];
            }
        }
        if direct > 1e-9 {
            let v =
                self.heads[k & 1].sample(&self.processor, self.direct_filter, &self.trim, point)?;
            out[0] += direct as f32 * v[0];
            out[1] += direct as f32 * v[1];
        }
        Ok(out)
    }
}
