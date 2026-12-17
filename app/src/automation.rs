//! Track-level automation lives in musical time relative to its arrangement.
//! The fader remains an independent trim. Zero is silence, one is unity.
use crate::project::END;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const LIMIT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub at: u64,
    pub gain: f32,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Volume {
    pub points: Arc<Vec<Point>>,
    #[serde(default)]
    pub bypass: bool,
}
impl Volume {
    pub fn empty(&self) -> bool {
        self.points.is_empty() && !self.bypass
    }
    pub fn active(&self) -> bool {
        !self.points.is_empty() && !self.bypass
    }
    pub(crate) fn valid(&self) -> bool {
        !(self.points.is_empty() && self.bypass)
            && self.points.len() <= LIMIT
            && self
                .points
                .iter()
                .all(|p| p.at <= END && (0.0..=4.0).contains(&p.gain))
            && self.points.windows(2).all(|w| w[0].at < w[1].at)
    }
    /// Value of the drawn curve, even while bypassed.
    pub fn gain_at(&self, at: u64) -> f32 {
        let i = self.points.partition_point(|p| p.at <= at);
        let a = i
            .checked_sub(1)
            .map(|n| self.points[n])
            .unwrap_or(Point { at: 0, gain: 1. });
        if a.at == at {
            return a.gain;
        }
        let Some(b) = self.points.get(i) else {
            return a.gain;
        };
        let u = (at - a.at) as f64 / (b.at - a.at) as f64;
        ((1. - u) * a.gain as f64 + u * b.gain as f64) as f32
    }
}

impl Volume {
    /// Preserve the interpolated boundary gains when moving selected clips
    /// into a new group. The unselected track keeps its original lane.
    pub(crate) fn region(&self, from: u64, to: u64) -> Self {
        if self.empty() {
            return Self::default();
        }
        let mut points = Vec::new();
        let head = self.gain_at(from);
        if head != 1. || self.points.iter().any(|p| p.at == from) {
            points.push(Point { at: 0, gain: head });
        }
        points.extend(
            self.points
                .iter()
                .filter(|p| from < p.at && p.at < to)
                .map(|p| Point {
                    at: p.at - from,
                    gain: p.gain,
                }),
        );
        let end = self.gain_at(to);
        if points.last().map_or(1., |p| p.gain) != end || self.points.iter().any(|p| p.at == to) {
            points.push(Point {
                at: to - from,
                gain: end,
            });
        }
        if points.is_empty() {
            return Self::default();
        }
        Self {
            points: Arc::new(points),
            bypass: self.bypass,
        }
    }
}

use crate::project::{Project, PPQ, RATE};

// Use the same arithmetic and rounding as Project::frame. One table per
// renderer suffices, even with many repetitions of the same arrangement.
struct Section {
    at: u64,
    epoch: f64,
    divisor: f64,
}
impl Section {
    fn exact(&self, tick: u64) -> f64 {
        self.epoch + (tick - self.at) as f64 * (RATE as f64 * 60_000.) / self.divisor
    }
    fn frame(&self, tick: u64) -> u64 {
        self.exact(tick).round() as u64
    }
}
pub(crate) struct Clock(Vec<Section>);
impl Clock {
    pub(crate) fn new(p: &Project) -> Self {
        let mut map: Vec<Section> = Vec::with_capacity(p.tempos.len());
        for point in &p.tempos {
            let epoch = map.last().map_or(0., |s| s.exact(point.at));
            map.push(Section {
                at: point.at,
                epoch,
                divisor: point.bpm as f64 * PPQ as f64,
            });
        }
        Self(map)
    }
}

/// One cached linear section per active lane, sharing the immutable points.
/// Jumping, looping and waking after silence all use the song frame.
pub(crate) struct Reader {
    curve: Volume,
    origin: u64,
    first: u64,
    next: u64,
    initial: f64,
    slope: f64,
}
impl Reader {
    pub(crate) fn new(curve: &Volume, origin: u64) -> Option<Box<Self>> {
        curve.active().then(|| {
            Box::new(Self {
                curve: curve.clone(),
                origin,
                first: 0,
                next: 0,
                initial: 1.,
                slope: 0.,
            })
        })
    }
    fn locate(&mut self, frame: u64, clock: &Clock) {
        let pos = clock.0.partition_point(|s| s.epoch.round() as u64 <= frame) - 1;
        let s = &clock.0[pos];
        let mut end = clock.0.get(pos + 1).map_or(u64::MAX, |t| t.at);
        let mut start = s.at;
        if self.origin > s.at && (self.origin >= end || s.frame(self.origin) > frame) {
            // A pinned vocal can start before its containing musical group.
            end = end.min(self.origin);
        } else {
            let k = self.curve.points.partition_point(|p| {
                let at = self.origin + p.at;
                at <= s.at || (at < end && s.frame(at) <= frame)
            });
            start = start.max(self.origin);
            if k > 0 {
                start = start.max(self.origin + self.curve.points[k - 1].at)
            }
            if let Some(p) = self.curve.points.get(k) {
                end = end.min(self.origin + p.at)
            }
        }
        self.first = s.frame(start);
        self.initial = self.curve.gain_at(start.saturating_sub(self.origin)) as f64;
        if end == u64::MAX {
            self.next = u64::MAX;
            self.slope = 0.;
        } else {
            self.next = s.frame(end);
            let target = self.curve.gain_at(end.saturating_sub(self.origin));
            self.slope = (target as f64 - self.initial) / (self.next - self.first) as f64;
        }
        debug_assert!(self.first <= frame && frame < self.next);
    }
    pub(crate) fn gain(&mut self, frame: u64, clock: &Clock) -> f32 {
        if frame < self.first || frame >= self.next {
            self.locate(frame, clock)
        }
        (self.initial + self.slope * (frame - self.first) as f64) as f32
    }
}
