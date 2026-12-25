//! Non-destructive source controls. Matrix rows are destination L/R and columns
//! are source L/R. The device callback never edits or allocates these objects.
use crate::{media::Reader, project::*};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const DIRECT: [[f32; 2]; 2] = [[1., 0.], [0., 1.]];
pub const SWAPPED: [[f32; 2]; 2] = [[0., 1.], [1., 0.]];

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Stereo,
    LeftPart,
    RightPart,
    LeftMono,
    RightMono,
    Downmix,
}
impl Layout {
    pub fn input(self) -> Option<usize> {
        match self {
            Self::LeftPart | Self::LeftMono => Some(0),
            Self::RightPart | Self::RightMono => Some(1),
            _ => None,
        }
    }
    pub fn mono(self) -> bool {
        matches!(self, Self::LeftMono | Self::RightMono | Self::Downmix)
    }
    pub fn part(self) -> bool {
        matches!(self, Self::LeftPart | Self::RightPart)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Stereo => "Stereo",
            Self::LeftPart => "Left part",
            Self::RightPart => "Right part",
            Self::LeftMono => "Mono from left",
            Self::RightMono => "Mono from right",
            Self::Downmix => "Mono mix",
        }
    }
}

/// Native source frames, half-open. Values are linear gain at the first and
/// last included samples. A one-frame interval uses its first value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub from: u64,
    pub to: u64,
    pub gain: [f32; 2],
}
impl Span {
    pub fn value(self, frame: u64) -> f32 {
        if self.to <= self.from + 1 || self.gain[0] == self.gain[1] {
            return self.gain[0];
        }
        let x = (frame - self.from) as f64 / (self.to - self.from - 1) as f64;
        ((1. - x) * self.gain[0] as f64 + x * self.gain[1] as f64) as f32
    }
    fn sub(self, from: u64, to: u64) -> Self {
        Self {
            from,
            to,
            gain: [self.value(from), self.value(to - 1)],
        }
    }
}
/// One control point in source coordinates. Gain is an amplitude multiplier.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub frame: u64,
    pub gain: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub db: f32,
    pub mute: bool,
    pub solo: bool,
    pub invert: bool,
    pub envelope: Vec<Span>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<Point>,
    #[serde(skip_serializing_if = "crate::repair::Map::empty")]
    pub repairs: crate::repair::Map,
    #[serde(skip_serializing_if = "crate::correction::Lane::empty")]
    pub corrections: crate::correction::Lane,
}
impl Input {
    /// Piecewise linear amplitude. The first and last source samples are
    /// implicitly at unity unless an explicit point occupies that frame.
    pub fn curve_gain(&self, frame: u64, total: u64) -> f32 {
        let points = &self.curve;
        if points.is_empty() || frame >= total {
            return 1.;
        }
        let i = points.partition_point(|p| p.frame < frame);
        let right = points.get(i).copied().unwrap_or(Point {
            frame: total - 1,
            gain: 1.,
        });
        if frame == right.frame {
            return right.gain;
        }
        let left = if i == 0 {
            Point { frame: 0, gain: 1. }
        } else {
            points[i - 1]
        };
        let t = (frame - left.frame) as f64 / (right.frame - left.frame) as f64;
        ((1. - t) * f64::from(left.gain) + t * f64::from(right.gain)) as f32
    }
    pub fn source_gain(&self, frame: u64, total: u64) -> f32 {
        self.level(frame) * self.curve_gain(frame, total)
    }
    pub fn level(&self, frame: u64) -> f32 {
        let i = self.envelope.partition_point(|s| s.to <= frame);
        match self.envelope.get(i) {
            Some(span) if span.from <= frame => span.value(frame),
            _ => 1.,
        }
    }
    /// Replace this range only. Leave both sides of any earlier ramp intact.
    pub fn set(&mut self, span: Span) {
        if span.from >= span.to {
            return;
        }
        let mut result = Vec::with_capacity(self.envelope.len() + 2);
        for old in &self.envelope {
            if old.to <= span.from || old.from >= span.to {
                result.push(*old)
            } else {
                if old.from < span.from {
                    result.push(old.sub(old.from, span.from))
                }
                if old.to > span.to {
                    result.push(old.sub(span.to, old.to))
                }
            }
        }
        if span.gain != [1.; 2] {
            result.push(span)
        }
        result.sort_by_key(|s| s.from);
        self.envelope = result;
    }
    fn valid(&self, frames: u64) -> bool {
        let mut last = 0;
        self.repairs.valid(frames)
            && (-90.0..=24.).contains(&self.db)
            && self.curve.len() <= 4096
            && self.curve.windows(2).all(|v| v[0].frame < v[1].frame)
            && self
                .curve
                .iter()
                .all(|p| p.frame < frames && (0.0..=4.).contains(&p.gain))
            && self.envelope.len() <= 16384
            && self.envelope.iter().all(|s| {
                let ok = s.from >= last
                    && s.from < s.to
                    && s.to <= frames
                    && s.gain.iter().all(|g| (0.0..=64.).contains(g));
                last = s.to;
                ok
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Route {
    pub layout: Layout,
    pub inputs: [Input; 2],
    pub matrix: [[f32; 2]; 2],
}
impl Default for Route {
    fn default() -> Self {
        Self {
            layout: Layout::Stereo,
            inputs: Default::default(),
            matrix: DIRECT,
        }
    }
}
impl Route {
    pub fn neutral(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self, a: &Asset) -> Result<()> {
        self.validate_source(a, None)
    }
    pub(crate) fn validate_source(&self, a: &Asset, source: Option<&str>) -> Result<()> {
        for input in &self.inputs {
            input.corrections.validate(a, source)?;
            if input
                .corrections
                .changes()
                .iter()
                .any(|c| input.repairs.moves(&c.range()))
            {
                return Err("Reverse and local correction overlap. Reset the affected correction before reversing these samples.".into());
            }
        }
        if !self.inputs.iter().all(|x| x.valid(a.frames))
            || !self
                .matrix
                .iter()
                .flatten()
                .all(|k| (-2.0..=2.).contains(k))
        {
            return Err("Invalid channel gain, routing or range".into());
        }
        if a.channels == 1
            && (self.layout != Layout::Stereo
                || self.matrix != DIRECT
                || self.inputs[1] != Input::default()
                || self.inputs[0].solo)
        {
            return Err("Use one input on a mono source".into());
        }
        if let Some(i) = self.layout.input() {
            if self.inputs[1 - i] != Input::default()
                || self.inputs[i].solo
                || (self.layout.mono() && self.matrix != DIRECT)
                || (0..2).any(|out| self.matrix[out][1 - i] != DIRECT[out][1 - i])
            {
                return Err("A separated channel cannot change the other input".into());
            }
        }
        Ok(())
    }
    pub fn width(amount: f32) -> [[f32; 2]; 2] {
        let direct = (1. + amount) * 0.5;
        let other = (1. - amount) * 0.5;
        [[direct, other], [other, direct]]
    }
    pub fn output_mono(&self, source_channels: u16) -> bool {
        source_channels == 1 || self.layout.mono()
    }
    fn audible(&self, i: usize) -> bool {
        let solo = self.inputs.iter().any(|a| a.solo);
        !self.inputs[i].mute
            && (!solo || self.inputs[i].solo)
            && self.layout.input().is_none_or(|k| k == i)
    }
    pub fn processor(self: &Arc<Self>, a: &Asset) -> Result<Processor> {
        self.validate(a)?;
        let mut m = self.matrix;
        let mono = a.channels == 1;
        match self.layout {
            Layout::LeftMono => m = [[1., 0.]; 2],
            Layout::RightMono => m = [[0., 1.]; 2],
            Layout::Downmix => m = [[(m[0][0] + m[1][0]) * 0.5, (m[0][1] + m[1][1]) * 0.5]; 2],
            _ if mono => m = [[1., 0.]; 2],
            _ => {}
        }
        for i in 0..2 {
            let input = &self.inputs[i];
            let amp = if self.audible(i) {
                crate::render::amp(input.db) * if input.invert { -1. } else { 1. }
            } else {
                0.
            };
            for out in &mut m {
                out[i] *= amp
            }
        }
        Ok(Processor {
            route: self.clone(),
            matrix: m,
            neutral: self.neutral(),
            frames: a.frames,
            shapes: self
                .inputs
                .iter()
                .any(|v| !v.envelope.is_empty() || !v.curve.is_empty()),
        })
    }
}

#[derive(Clone)]
pub struct Processor {
    route: Arc<Route>,
    matrix: [[f32; 2]; 2],
    neutral: bool,
    shapes: bool,
    frames: u64,
}
impl Processor {
    /// Process one source frame with its repair coordinates.
    pub fn native(&self, reader: &mut Reader, i: u64) -> Result<[f32; 2]> {
        Ok(self.frame(self.route.repaired_sample(reader, i)?, i))
    }
    /// Values here have already passed source repair. Use native when
    /// reading media at an absolute sample index.
    pub fn frame(&self, mut v: [f32; 2], i: u64) -> [f32; 2] {
        if self.neutral {
            return v;
        }
        if self.shapes {
            for (x, lane) in v.iter_mut().zip(&self.route.inputs) {
                *x *= lane.source_gain(i, self.frames)
            }
        }
        self.matrix.map(|row| row[0] * v[0] + row[1] * v[1])
    }
    /// Apply the envelope at native sample positions before rate conversion.
    pub fn read(&self, reader: &mut Reader, pos: f64, until: u64) -> Result<[f32; 2]> {
        if self.neutral {
            return reader.interpolated(pos, until);
        }
        if pos < 0. || pos >= until as f64 {
            return Ok([0.; 2]);
        }
        let a = pos as u64;
        let x = self.native(reader, a)?;
        let t = pos.fract() as f32;
        if t == 0. {
            return Ok(x);
        }
        let b = (a + 1).min(until - 1);
        let y = self.native(reader, b)?;
        Ok([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t])
    }
}

impl Block {
    pub fn route(&self) -> Option<&Arc<Route>> {
        if let Kind::Audio { channels, .. } = &self.kind {
            Some(channels)
        } else {
            None
        }
    }
    pub fn route_mut(&mut self) -> Option<&mut Route> {
        if let Kind::Audio { channels, .. } = &mut self.kind {
            Some(Arc::make_mut(channels))
        } else {
            None
        }
    }
}

/// Create new reusable definitions. No active placement or source is replaced.
/// The first returned ID for a Split is the left part. A single undo drops both.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Action {
    Split,
    Join(Id),
    ExtractLeft,
    ExtractRight,
    Downmix,
}

impl Block {
    pub fn can_join(&self, other: &Block) -> bool {
        let Kind::Audio {
            source,
            from,
            to,
            speed,
            elastic,
            reduction,
            channels,
        } = &self.kind
        else {
            return false;
        };
        let Kind::Audio {
            source: s,
            from: f,
            to: t,
            speed: k,
            elastic: other_map,
            reduction: other_reduction,
            channels: c,
        } = &other.kind
        else {
            return false;
        };
        matches!(
            (channels.layout, c.layout),
            (Layout::LeftPart, Layout::RightPart) | (Layout::RightPart, Layout::LeftPart)
        ) && (source, from, to, speed, elastic, reduction)
            == (s, f, t, k, other_map, other_reduction)
    }
    fn derived(&self, label: &str, route: Route) -> Self {
        let mut copy = self.clone();
        let name = copy.name.trim();
        let mut end = name.len().min(500);
        while !name.is_char_boundary(end) {
            end -= 1
        }
        copy.name = format!("{} {label}", &name[..end]);
        *copy.route_mut().expect("audio definition") = route;
        copy
    }
}

impl Route {
    fn separated(&self, layout: Layout) -> Self {
        let i = layout.input().expect("single channel");
        let mut next = Self {
            layout,
            ..Default::default()
        };
        next.inputs[i] = self.inputs[i].clone();
        // Preserve any existing solo cut as an explicit mute on a separated
        // part. With only one input it no longer has a solo relationship.
        next.inputs[i].mute = !self.audible(i);
        next.inputs[i].solo = false;
        if layout.part() {
            for out in 0..2 {
                next.matrix[out][i] = self.matrix[out][i]
            }
        }
        next
    }
    fn joined(&self, sibling: &Route) -> Self {
        let mut next = Self::default();
        for side in [self, sibling] {
            let i = side.layout.input().expect("separated channels");
            next.inputs[i] = side.inputs[i].clone();
            for out in 0..2 {
                next.matrix[out][i] = side.matrix[out][i]
            }
        }
        next
    }
}

pub(crate) fn derive(p: &mut Project, id: Id, action: Action) -> Result<Id> {
    let b = p.blocks.get(&id).ok_or("Choose an audio block")?.clone();
    let Kind::Audio {
        source,
        channels: r,
        ..
    } = &b.kind
    else {
        return Err("Choose an audio block".into());
    };
    if p.media.get(source).is_none_or(|a| a.channels != 2) {
        return Err("This action requires a stereo source".into());
    }
    if let Action::Join(id) = action {
        let other = p.blocks.get(&id).ok_or("Choose a second channel")?;
        if !b.can_join(other) {
            return Err("Join opposite parts of the same source with matching trim, speed, noise, time and pitch settings. Both blocks have been kept.".into());
        }
        let joined = r.joined(other.route().unwrap());
        return Ok(p.add(b.derived("joined", joined)));
    }
    if r.layout != Layout::Stereo {
        return Err("Choose the full stereo block".into());
    }
    match action {
        Action::Split => {
            let left = p.add(b.derived("L", r.separated(Layout::LeftPart)));
            p.add(b.derived("R", r.separated(Layout::RightPart)));
            Ok(left)
        }
        Action::ExtractLeft => Ok(p.add(b.derived("L mono", r.separated(Layout::LeftMono)))),
        Action::ExtractRight => Ok(p.add(b.derived("R mono", r.separated(Layout::RightMono)))),
        Action::Downmix => {
            let next = Route {
                layout: Layout::Downmix,
                ..r.as_ref().clone()
            };
            Ok(p.add(b.derived("mono", next)))
        }
        Action::Join(_) => unreachable!(),
    }
}
