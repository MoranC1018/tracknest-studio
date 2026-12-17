//! Tracks use local beats and buses use song beats. The fader remains
//! an independent trim. Pan and delay take over their mixer controls.
use crate::project::END;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const LIMIT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub at: u64,
    /// Scalar key value. Retain the original Rust field for volume callers.
    pub gain: f32,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    pub points: Arc<Vec<Point>>,
    #[serde(default)]
    pub bypass: bool,
}
/// Current .nest volume fields and existing Rust callers use this name.
/// All three controls share the same immutable keys and playback clock.
pub type Volume = Curve;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Parameter {
    #[default]
    Volume,
    Pan,
    Delay,
}

impl Parameter {
    pub fn valid(self, lane: &Curve) -> bool {
        let range = match self {
            Self::Volume => 0.0..=4.0,
            Self::Pan => -1.0..=1.0,
            Self::Delay => 0.0..=1.0,
        };
        !(lane.points.is_empty() && lane.bypass)
            && lane.points.len() <= LIMIT
            && lane
                .points
                .iter()
                .all(|p| p.at <= END && range.contains(&p.gain))
            && lane.points.windows(2).all(|w| w[0].at < w[1].at)
    }
    /// The volume lane trims the fader, starting at unity. Pan and send
    /// take over the corresponding static setting while the lane is read.
    /// A single key therefore fixes one value over the whole song or group.
    fn initial(self, lane: &Curve, fixed: f32) -> f32 {
        match self {
            Self::Volume => 1.,
            _ => lane.points.first().map_or(fixed, |p| p.gain),
        }
    }
    pub fn fixed(self, mix: crate::project::Mix) -> f32 {
        match self {
            Self::Volume => 1.,
            Self::Pan => mix.pan,
            Self::Delay => mix.send,
        }
    }
    pub fn sample(self, lane: &Curve, tick: u64, mix: crate::project::Mix) -> f32 {
        lane.interpolate(tick, self.initial(lane, self.fixed(mix)))
    }
    pub fn lane<'a>(self, volume: &'a Curve, motion: &'a Motion) -> &'a Curve {
        match self {
            Self::Volume => volume,
            Self::Pan => &motion.pan,
            Self::Delay => &motion.delay,
        }
    }
    pub(crate) fn set(self, volume: &mut Curve, motion: &mut Motion, value: Curve) {
        *match self {
            Self::Volume => volume,
            Self::Pan => &mut motion.pan,
            Self::Delay => &mut motion.delay,
        } = value;
    }
}

/// The command and new non-volume fields use a neutral "value" key.
/// Keep the existing "gain" spelling for level data in formats 6 and later.
/// Conversion takes place only at serialization boundaries.
pub(crate) mod values {
    use super::*;
    use serde::{Deserializer, Serializer};
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Key {
        at: u64,
        value: f32,
    }
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Data {
        points: Vec<Key>,
        #[serde(default)]
        bypass: bool,
    }
    pub fn serialize<S: Serializer>(lane: &Curve, serializer: S) -> Result<S::Ok, S::Error> {
        Data {
            bypass: lane.bypass,
            points: lane
                .points
                .iter()
                .map(|p| Key {
                    at: p.at,
                    value: p.gain,
                })
                .collect(),
        }
        .serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Curve, D::Error> {
        let data = Data::deserialize(d)?;
        Ok(Curve {
            bypass: data.bypass,
            points: Arc::new(
                data.points
                    .into_iter()
                    .map(|k| Point {
                        at: k.at,
                        gain: k.value,
                    })
                    .collect(),
            ),
        })
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    #[serde(default, skip_serializing_if = "Curve::empty", with = "values")]
    pub pan: Curve,
    #[serde(default, skip_serializing_if = "Curve::empty", with = "values")]
    pub delay: Curve,
}
impl Motion {
    pub fn empty(&self) -> bool {
        self.pan.empty() && self.delay.empty()
    }
    pub fn active(&self) -> bool {
        self.pan.active() || self.delay.active()
    }
    pub(crate) fn check(&self) -> crate::project::Result<()> {
        if !Parameter::Pan.valid(&self.pan) {
            return Err("Pan needs up to 4096 ordered points from full left to full right.".into());
        }
        if !Parameter::Delay.valid(&self.delay) {
            return Err("Delay send needs up to 4096 ordered points between zero and 100%.".into());
        }
        Ok(())
    }
    /// Rebase each active or bypassed shape at both audible boundaries.
    /// Even a constant center or zero send must mask a nonzero mixer setting.
    pub(crate) fn region(&self, from: u64, to: u64) -> Self {
        Self {
            pan: self.pan.slice_for(Parameter::Pan, from, to),
            delay: self.delay.slice_for(Parameter::Delay, from, to),
        }
    }
}

impl Curve {
    pub fn empty(&self) -> bool {
        self.points.is_empty() && !self.bypass
    }
    pub fn active(&self) -> bool {
        !self.points.is_empty() && !self.bypass
    }
    pub(crate) fn valid(&self) -> bool {
        Parameter::Volume.valid(self)
    }
    /// Value of the drawn curve, even while bypassed.
    pub fn gain_at(&self, at: u64) -> f32 {
        self.interpolate(at, 1.)
    }
    fn interpolate(&self, at: u64, initial: f32) -> f32 {
        let i = self.points.partition_point(|p| p.at <= at);
        let a = i.checked_sub(1).map(|n| self.points[n]).unwrap_or(Point {
            at: 0,
            gain: initial,
        });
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

impl Curve {
    /// Preserve the interpolated boundary gains when moving selected clips
    /// into a new group. The unselected track keeps its original lane.
    pub(crate) fn region(&self, from: u64, to: u64) -> Self {
        self.slice_for(Parameter::Volume, from, to)
    }
    fn slice_for(&self, parameter: Parameter, from: u64, to: u64) -> Self {
        let Some(first) = self.points.first() else {
            return Self::default();
        };
        let initial = parameter.initial(self, 0.);
        let head = self.interpolate(from, initial);
        let mut points = Vec::new();
        // Preserve the old implicit unity start on volume lanes. Absolute
        // controls already hold their first value. Do not invent a key at
        // zero when the entire curve fits inside the selected span.
        let need_head = match parameter {
            Parameter::Volume => head != 1.,
            _ => first.at < from || first.at > to,
        };
        let a = self.points.partition_point(|p| p.at < from);
        let b = self.points.partition_point(|p| p.at <= to);
        let keys = &self.points[a..b];
        if need_head && keys.first().is_none_or(|p| p.at != from) {
            points.push(Point { at: 0, gain: head });
        }
        points.extend(keys.iter().map(|p| Point {
            at: p.at - from,
            gain: p.gain,
        }));
        let end = self.interpolate(to, initial);
        if points.last().map_or(initial, |p| p.gain) != end {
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
    /// Fractional tick conversion for the arrangement display. Round only
    /// once at a sample boundary, as the playback clock does.
    pub(crate) fn frame_at(&self, tick: f64) -> f64 {
        let i = self
            .0
            .partition_point(|s| s.at as f64 <= tick)
            .saturating_sub(1);
        let s = &self.0[i];
        s.epoch + (tick - s.at as f64) * (RATE as f64 * 60000.) / s.divisor
    }
    pub(crate) fn tick_at(&self, frame: u64) -> f64 {
        let i = self
            .0
            .partition_point(|s| s.epoch <= frame as f64)
            .saturating_sub(1);
        let s = &self.0[i];
        s.at as f64 + (frame as f64 - s.epoch) * s.divisor / (RATE as f64 * 60000.)
    }
}

/// One cached linear section per active lane, sharing the immutable points.
/// Jumping, looping and waking after silence all use the song frame.
pub(crate) struct Reader {
    curve: Curve,
    before_first: f32,
    origin: u64,
    first: u64,
    next: u64,
    initial: f64,
    slope: f64,
}
impl Reader {
    pub(crate) fn new(curve: &Curve, parameter: Parameter, origin: u64) -> Option<Box<Self>> {
        curve.active().then(|| {
            Box::new(Self {
                curve: curve.clone(),
                before_first: parameter.initial(curve, 0.),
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
        self.initial = self
            .curve
            .interpolate(start.saturating_sub(self.origin), self.before_first)
            as f64;
        if end == u64::MAX {
            self.next = u64::MAX;
            self.slope = 0.;
        } else {
            self.next = s.frame(end);
            let target = self
                .curve
                .interpolate(end.saturating_sub(self.origin), self.before_first);
            self.slope = (target as f64 - self.initial) / (self.next - self.first) as f64;
        }
        debug_assert!(self.first <= frame && frame < self.next);
    }
    pub(crate) fn sample(&mut self, frame: u64, clock: &Clock) -> f32 {
        if frame < self.first || frame >= self.next {
            self.locate(frame, clock)
        }
        (self.initial + self.slope * (frame - self.first) as f64) as f32
    }
}
