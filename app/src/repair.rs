//! Native source repairs. Each interval reads immutable media at unit speed,
//! in either direction. A constant scale and bias compose without another
//! copy of the recording or a stack of operations on the render worker.
use crate::{
    channels::Route,
    commands::{Command, Session},
    media::Reader,
    project::*,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::{
    ops::Range,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[path = "heal.rs"]
mod heal;
pub use heal::limit as click_limit;
#[path = "click_search.rs"]
mod click_search;
pub use click_search::{Candidate, ClickSearch};

const MAX_PARTS: usize = 16384;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Part {
    from: u64,
    to: u64,
    first: u64,
    backwards: bool,
    gain: f32,
    bias: f32,
}

impl Part {
    fn identity(from: u64, to: u64) -> Self {
        Self {
            from,
            to,
            first: from,
            backwards: false,
            gain: 1.,
            bias: 0.,
        }
    }
    fn source(self, frame: u64) -> u64 {
        if self.backwards {
            self.first - (frame - self.from)
        } else {
            self.first + (frame - self.from)
        }
    }
    fn section(self, from: u64, to: u64) -> Self {
        Self {
            from,
            to,
            first: self.source(from),
            ..self
        }
    }
    fn at(self, v: f32) -> f32 {
        self.gain * v + self.bias
    }
    fn reversed(self, range: &Range<u64>) -> Self {
        Self {
            from: range.start + (range.end - self.to),
            to: range.start + (range.end - self.from),
            first: self.source(self.to - 1),
            backwards: !self.backwards,
            ..self
        }
    }
    fn is_original(self) -> bool {
        self.first == self.from
            && (!self.backwards || self.to == self.from + 1)
            && self.gain == 1.
            && self.bias == 0.
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Data {
    parts: Vec<Part>,
    key: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map(Option<Arc<Data>>);
impl Serialize for Map {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.parts().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Map {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Self::checked(Vec::<Part>::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl Map {
    pub fn empty(&self) -> bool {
        self.0.is_none()
    }
    pub(crate) fn maximum_bytes(&self) -> usize {
        self.parts().len() * 256
    }
    fn parts(&self) -> &[Part] {
        self.0.as_ref().map_or(&[], |m| m.parts.as_slice())
    }
    pub(crate) fn valid(&self, total: u64) -> bool {
        self.parts().last().is_none_or(|p| p.to <= total)
    }
    fn checked(parts: Vec<Part>) -> Result<Self> {
        if parts.is_empty() {
            return Ok(Self::default());
        }
        if parts.len() > MAX_PARTS {
            return Err("Too many repair regions on this input. Undo or reset the input.".into());
        }
        // The map must be a permutation of source frames. Include untouched
        // gaps in the check so a file cannot repeat, invent or lose samples.
        let invalid = "Invalid source repair. Open an intact backup.";
        let mut covered = Vec::with_capacity(2 * parts.len());
        let mut end = 0;
        let mut hash = Sha256::new();
        for p in &parts {
            if p.from < end
                || p.to <= p.from
                || p.to > 192000 * 86400_u64
                || p.is_original()
                || !(1e-12..=1e6).contains(&p.gain)
                || !(-64e6..=64e6).contains(&p.bias)
            {
                return Err(invalid.into());
            }
            if end < p.from {
                covered.push((end, p.from))
            }
            let width = p.to - p.from;
            let a = if p.backwards {
                p.first.checked_sub(width - 1).ok_or(invalid)?
            } else {
                p.first
            };
            let b = a.checked_add(width).ok_or(invalid)?;
            covered.push((a, b));
            end = p.to;
            for v in [p.from, p.to, p.first] {
                hash.update(v.to_le_bytes())
            }
            hash.update([u8::from(p.backwards)]);
            hash.update(p.gain.to_le_bytes());
            hash.update(p.bias.to_le_bytes());
        }
        covered.sort_unstable();
        let mut at = 0;
        for (a, b) in covered {
            if a != at {
                return Err(invalid.into());
            }
            at = b;
        }
        if at != end {
            return Err(invalid.into());
        }
        Ok(Self(Some(Arc::new(Data {
            parts,
            key: format!("{:x}", hash.finalize()),
        }))))
    }
    pub(crate) fn moves(&self, range: &Range<u64>) -> bool {
        let parts = self.parts();
        let start = parts.partition_point(|part| part.to <= range.start);
        parts[start..]
            .iter()
            .take_while(|part| part.from < range.end)
            .any(|part| part.backwards || part.from != part.first)
    }
    fn piece(&self, index: u64) -> Part {
        let parts = self.parts();
        let i = parts.partition_point(|p| p.to <= index);
        parts
            .get(i)
            .filter(|p| p.from <= index)
            .copied()
            .unwrap_or_else(|| Part::identity(index, index.saturating_add(1)))
    }
    fn pieces(&self, range: Range<u64>) -> Vec<Part> {
        let mut cursor = range.start;
        let mut out = Vec::new();
        for p in self
            .parts()
            .iter()
            .filter(|p| p.from < range.end && p.to > range.start)
        {
            let from = p.from.max(range.start);
            let to = p.to.min(range.end);
            if cursor < from {
                out.push(Part::identity(cursor, from));
            }
            out.push(p.section(from, to));
            cursor = to;
        }
        if cursor < range.end {
            out.push(Part::identity(cursor, range.end));
        }
        out
    }
    fn change(
        &self,
        range: Range<u64>,
        total: u64,
        what: Action,
        mul: f32,
        mean: f32,
    ) -> Result<Self> {
        if matches!(what, Action::ResetInput) {
            return Ok(Self::default());
        }
        let mut next = self.pieces(0..range.start);
        let inside = self.pieces(range.clone());
        if matches!(what, Action::Reverse) {
            next.extend(inside.into_iter().rev().map(|p| p.reversed(&range)));
        } else {
            next.extend(inside.into_iter().map(|mut p| {
                p.gain *= mul;
                p.bias = (p.bias - mean) * mul;
                p
            }))
        }
        next.extend(self.pieces(range.end..total));
        Self::compact(next)
    }
    fn compact(next: Vec<Part>) -> Result<Self> {
        let mut parts: Vec<Part> = vec![];
        for p in next {
            if p.is_original() {
                continue;
            }
            if !p.gain.is_finite() || p.gain > 1e6 || p.gain < 1e-12 || p.bias.abs() > 64e6 {
                return Err("That correction needs an extreme signal boost. Choose a louder region or reset the input.".into());
            }
            if let Some(last) = parts.last_mut() {
                let follows = if last.backwards {
                    p.first.checked_add(last.to - last.from) == Some(last.first)
                } else {
                    last.first + (last.to - last.from) == p.first
                };
                if last.to == p.from
                    && last.gain == p.gain
                    && last.bias == p.bias
                    && last.backwards == p.backwards
                    && follows
                {
                    last.to = p.to;
                    continue;
                }
            }
            parts.push(p);
        }
        Self::checked(parts)
    }
}

impl Route {
    pub fn repaired(&self) -> bool {
        self.inputs.iter().any(|m| !m.repairs.empty())
    }
    pub(crate) fn waveform_key(&self, hash: &str) -> String {
        if !self.repaired() && !self.corrected() {
            return hash.to_owned();
        }
        let [a, b] = self
            .inputs
            .each_ref()
            .map(|v| v.repairs.0.as_ref().map_or("", |m| m.key.as_str()));
        let [x, y] = self.inputs.each_ref().map(|v| v.corrections.key());
        format!("{hash}:{a}:{b}:{x}:{y}")
    }
    /// Input repair stage, before the range envelope, fader and routing.
    pub fn repaired_sample(&self, reader: &mut Reader, index: u64) -> Result<[f32; 2]> {
        if !self.repaired() && !self.corrected() {
            return reader.get(index);
        }
        let [a, b] = self.inputs.each_ref().map(|lane| lane.repairs.piece(index));
        let left = (a.source(index), a.backwards);
        let right = (b.source(index), b.backwards);
        let [x, y] = if self.corrected() {
            reader.corrected(left, right, self)?
        } else {
            reader.pair(left, right)?
        };
        Ok([a.at(x), b.at(y)])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Reverse,
    /// One common peak multiplier across the active inputs, in dBFS.
    Normalize(f32),
    RemoveDc,
    /// Estimate at most three milliseconds from both neighboring regions.
    HealClick,
    /// Undo every source repair on the chosen inputs. Keep range and gain edits.
    ResetInput,
}

pub struct Plan {
    project: Id,
    rev: u64,
    block: Block,
    asset: Asset,
    lanes: [bool; 2],
    range: Range<u64>,
    action: Action,
}
pub struct Prepared {
    project: Id,
    rev: u64,
    edit: Block,
    pub message: String,
}
impl Prepared {
    pub(crate) fn new(project: Id, rev: u64, edit: Block, message: String) -> Self {
        Self {
            project,
            rev,
            edit,
            message,
        }
    }
    pub fn command(self, s: &Session) -> Result<Command> {
        if self.project != s.p.id || self.rev != s.rev {
            return Err("The session changed during processing. Select the region again.".into());
        }
        Ok(Command::Edit(self.edit))
    }
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err("Repair cancelled. No changes applied.".into())
    } else {
        Ok(())
    }
}
impl Plan {
    pub fn new(
        session: &Session,
        id: Id,
        side: Option<usize>,
        range: Range<u64>,
        action: Action,
    ) -> Result<Self> {
        let v = Self::selection(session, id, side, range, action)?;
        if action == Action::HealClick {
            heal::check(&v.asset, &v.range)?;
        }
        Ok(v)
    }
    fn selection(
        session: &Session,
        id: Id,
        side: Option<usize>,
        range: Range<u64>,
        action: Action,
    ) -> Result<Self> {
        let b = session.p.blocks.get(&id).ok_or("Choose an audio block")?;
        let Kind::Audio {
            source, channels, ..
        } = &b.kind
        else {
            return Err("Repairs require an audio block".into());
        };
        let input = b.input_source().unwrap_or(source);
        let a = session.p.media.get(input).ok_or("Missing recording")?;
        if matches!(a.data, Content::Offline) {
            return Err("Restore the source before editing".into());
        }
        channels.validate(a)?;
        let lanes = [0, 1].map(|i| {
            i < a.channels as usize
                && channels.layout.input().is_none_or(|only| only == i)
                && side.is_none_or(|s| s == i)
        });
        if !lanes.contains(&true) {
            return Err("Choose an available input".into());
        }
        if range.start >= range.end || range.end > a.frames {
            return Err("Select a valid source range".into());
        }
        if matches!(action, Action::Reverse | Action::RemoveDc) && range.end - range.start < 2 {
            return Err("Select at least two samples".into());
        }
        if matches!(action,Action::Normalize(t) if !(-60.0..=0.).contains(&t)) {
            return Err("Choose a target peak from −60 to 0 dBFS".into());
        }
        Ok(Self {
            project: session.p.id,
            rev: session.rev,
            block: b.clone(),
            asset: a.clone(),
            lanes,
            range,
            action,
        })
    }
    pub fn run(self, cancel: &AtomicBool) -> Result<Prepared> {
        check_cancel(cancel)?;
        let range = self.range;
        let n = range.end - range.start;
        let mut edit = self.block;
        let before = edit.route().ok_or("Choose an audio block")?.clone();
        let mut sum = [0.0_f64; 2];
        let mut peak = 0f32;
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        if matches!(self.action, Action::Normalize(_) | Action::RemoveDc) {
            let mut reader = self.asset.reader()?;
            for f in range.clone() {
                if f.is_multiple_of(4096) {
                    check_cancel(cancel)?
                }
                let v = before.repaired_sample(&mut reader, f)?;
                for i in 0..2 {
                    if !self.lanes[i] {
                        continue;
                    }
                    if !v[i].is_finite() {
                        return Err("A source sample cannot be read safely".into());
                    }
                    peak = peak.max(v[i].abs());
                    low[i] = low[i].min(v[i]);
                    high[i] = high[i].max(v[i]);
                    sum[i] += f64::from(v[i]);
                }
            }
        }
        let label = match (self.asset.channels, self.lanes) {
            (1, _) => "mono",
            (_, [true, true]) => "both inputs",
            (_, [true, false]) => "left",
            _ => "right",
        };
        let mut scale = 1.;
        let mut dc = [0f32; 2];
        let message = match self.action {
            Action::HealClick => {
                let unit = if n == 1 { "frame" } else { "frames" };
                format!("Healed {n} {unit} on {label}. Undo to restore the previous sound.")
            }
            Action::Reverse => {
                format!("Reversed {n} frames on {label}. Fades and points stay in place.")
            }
            Action::ResetInput => {
                format!("Cleared source repairs on {label}. Range gain and curves kept.")
            }
            Action::Normalize(db) => {
                if peak <= 1e-8 {
                    return Err("This range is silent or too quiet to normalize.".into());
                }
                scale = 10f32.powf(db / 20.) / peak;
                format!(
                    "Normalized {label} to {db:.1} dBFS before gain and mixing. Applied {:+.2} dB.",
                    20. * scale.log10()
                )
            }
            Action::RemoveDc => {
                dc = sum.map(|s| (s / n as f64) as f32);
                let mut after = 0f32;
                for i in 0..2 {
                    if self.lanes[i] {
                        after = after
                            .max((high[i] - dc[i]).abs())
                            .max((low[i] - dc[i]).abs());
                    }
                }
                let warning = if after > 1. {
                    " Peak exceeds 0 dBFS. Normalize or reduce gain."
                } else {
                    ""
                };
                format!("Removed DC offset on {label} across {n} frames.{warning}")
            }
        };
        check_cancel(cancel)?;
        let route = edit.route_mut().ok_or("Choose an audio block")?;
        if self.action == Action::HealClick {
            heal::bridge(&self.asset, route, &range, self.lanes, cancel)?;
        } else {
            for (i, input) in route.inputs.iter_mut().enumerate() {
                if self.lanes[i] {
                    input.repairs = input.repairs.change(
                        range.clone(),
                        self.asset.frames,
                        self.action,
                        scale,
                        dc[i],
                    )?;
                }
            }
        }
        if route == before.as_ref() {
            return Err("This input already has the requested setting.".into());
        }
        route.validate(&self.asset)?;
        check_cancel(cancel)?;
        Ok(Prepared::new(self.project, self.rev, edit, message))
    }
}

/// Build a temporary audition definition. Bypass affects only the native
/// repair layer. Selection, curves, channel gains and matrix stay the same.
pub(crate) fn preview(
    original: &Block,
    total_channels: u16,
    side: Option<usize>,
    range: Range<u64>,
    before: bool,
) -> Block {
    let mut cut = original.clone();
    // A temporary ID avoids replacing a shared block used by other groups.
    cut.id = 0;
    if let Kind::Audio {
        from, to, channels, ..
    } = &mut cut.kind
    {
        *from = range.start;
        *to = range.end;
        if before {
            for input in &mut Arc::make_mut(channels).inputs {
                input.repairs = Map::default();
            }
        }
        if let Some(i) = side.filter(|_| total_channels == 2 && channels.layout.input().is_none()) {
            let route = Arc::make_mut(channels);
            route.inputs[1 - i].mute = true;
            route.inputs[1 - i].solo = false;
        }
    }
    cut
}

#[cfg(test)]
mod comparison {
    use super::*;
    use crate::{channels::Point, render::Renderer};
    #[test]
    fn comparison_bypasses_only_repairs_and_never_replaces_the_shared_block() {
        let mut s = Session::new();
        s.p.master_db = 0.;
        let mut data = vec![[0., 0.25]; 960];
        data[200][0] = 0.8;
        data[759][0] = -0.2;
        let id =
            s.p.add_audio("Before", Asset::pcm(data, RATE, 2).unwrap())
                .unwrap();
        let c = Plan::new(&s, id, Some(0), 0..960, Action::Reverse)
            .unwrap()
            .run(&AtomicBool::new(false))
            .unwrap()
            .command(&s)
            .unwrap();
        s.apply(c).unwrap();
        s.p.blocks.get_mut(&id).unwrap().route_mut().unwrap().inputs[0]
            .curve
            .push(Point {
                frame: 200,
                gain: 0.5,
            });
        let saved = s.p.blocks[&id].clone();
        for (before, expected) in [(true, 0.4), (false, -0.1)] {
            let mut tmp = s.p.clone();
            let cut = preview(&tmp.blocks[&id], 2, Some(0), 180..260, before);
            assert_eq!(cut.id, 0);
            let target = tmp.add(cut);
            let t = tmp.add_track(0, "Preview").unwrap();
            tmp.place(t, target, 0).unwrap();
            let mut r = Renderer::new(&tmp, 0).unwrap();
            assert_eq!(r.end, 80);
            r.seek_forward(20).unwrap();
            assert_eq!(r.next_frame().unwrap(), [expected, 0.]);
            assert_eq!(tmp.blocks[&id], saved);
        }
    }
}
