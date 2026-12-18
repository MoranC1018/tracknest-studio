//! Local pitch and timing live on each editable input. The original PCM,
//! placement clock and the length of the recording do not change.
use crate::{
    channels::Route,
    commands::{Command, Session},
    elastic,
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

pub const CENTS: i16 = 200;
pub const MAX_RANGES: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Constant offset, leaving the performed pitch contour in place.
    pub cents: i16,
    /// Offset in native source frames. Positive is later.
    pub frames: i32,
}

impl Settings {
    fn check(self, rate: u32, length: u64) -> Result<()> {
        if !(-CENTS..=CENTS).contains(&self.cents) || self.frames.unsigned_abs() > rate / 4 {
            return Err("Keep local pitch within 200 cents and timing within 250 ms.".into());
        }
        if self != Self::default()
            && length < u64::from(rate) * 60 / 1000 + u64::from(self.frames.unsigned_abs())
        {
            return Err("Select at least 60 ms plus space for the timing change.".into());
        }
        Ok(())
    }
}

pub(crate) type LocalMap<'a> = (&'a Arc<elastic::Map>, Range<u64>);
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    from: u64,
    to: u64,
    frames: i32,
    map: Option<Arc<elastic::Map>>,
}
impl Change {
    pub fn range(&self) -> Range<u64> {
        self.from..self.to
    }
    pub fn settings(&self) -> Settings {
        Settings {
            cents: self.map.as_ref().map_or(0, |m| m.settings().cents),
            frames: self.frames,
        }
    }
    /// Shift each interior sample exactly once. Only the two checked quiet
    /// margins change length. The first and last sample never move.
    fn position(&self, frame: u64, rate: u32) -> u64 {
        if self.frames == 0 {
            return frame;
        }
        let d = u64::from(self.frames.unsigned_abs());
        let last = self.to - self.from - 1;
        let guard = u64::from(rate / 200);
        let reflect = |i| if self.frames < 0 { last - i } else { i };
        let i = reflect(frame - self.from);
        let source = if i < d + guard {
            i * guard / (d + guard)
        } else if last - i < guard {
            last - (last - i) * (d + guard) / guard
        } else {
            i - d
        };
        self.from + reflect(source)
    }
}

#[derive(Debug, PartialEq)]
struct Edits {
    changes: Vec<Change>,
    key: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane(Option<Arc<Edits>>);
impl Serialize for Lane {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.changes().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Lane {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Self::new(Vec::<Change>::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
impl Lane {
    fn new(changes: Vec<Change>) -> Result<Self> {
        if changes.is_empty() {
            return Ok(Self::default());
        }
        if changes.len() > MAX_RANGES
            || changes
                .iter()
                .any(|c| c.from >= c.to || c.settings() == Settings::default())
            || changes.windows(2).any(|pair| pair[0].to > pair[1].from)
        {
            return Err("Invalid or overlapping local corrections.".into());
        }
        let mut digest = Sha256::new();
        serde_json::to_writer(&mut digest, &changes).map_err(err)?;
        Ok(Self(Some(Arc::new(Edits {
            changes,
            key: format!("{:x}", digest.finalize()),
        }))))
    }
    pub fn empty(&self) -> bool {
        self.0.is_none()
    }
    pub fn changes(&self) -> &[Change] {
        self.0.as_ref().map_or(&[], |v| &v.changes)
    }
    pub(crate) fn key(&self) -> &str {
        self.0.as_ref().map_or("", |v| &v.key)
    }
    pub(crate) fn maximum_bytes(&self) -> usize {
        self.changes()
            .iter()
            .map(|c| 128 + c.map.as_ref().map_or(0, |m| m.maximum_bytes()))
            .sum()
    }
    pub(crate) fn validate(&self, asset: &Asset, hash: Option<&str>) -> Result<()> {
        for c in self.changes() {
            if c.to > asset.frames {
                return Err("A local correction exceeds the recording.".into());
            }
            let frames = c.to - c.from;
            c.settings().check(asset.rate, frames)?;
            if let Some(map) = &c.map {
                if map.settings().length != 1. || map.settings().cents == 0 {
                    return Err("Invalid local pitch settings.".into());
                }
                map.validate_input(hash, asset, frames)?;
            }
        }
        Ok(())
    }
    fn replacing(&self, range: &Range<u64>) -> Result<usize> {
        let all = self.changes();
        let i = all.partition_point(|c| c.to <= range.start);
        if let Some(c) = all.get(i).filter(|c| c.from < range.end) {
            if c.range() != *range {
                return Err("This selection overlaps a correction. Select the saved range to replace or reset it.".into());
            }
        } else if all.len() >= MAX_RANGES {
            return Err("This input has reached its correction limit.".into());
        }
        Ok(i)
    }
    fn replace(&mut self, c: &Change) -> Result<()> {
        let i = self.replacing(&c.range())?;
        let mut all = self.changes().to_vec();
        if all.get(i).is_some_and(|v| v.range() == c.range()) {
            all.remove(i);
        }
        if c.settings() != Settings::default() {
            all.insert(i, c.clone());
        }
        *self = Self::new(all)?;
        Ok(())
    }
    pub(crate) fn read(&self, index: u64, rate: u32) -> (u64, Option<LocalMap<'_>>) {
        let all = self.changes();
        let i = all.partition_point(|c| c.to <= index);
        match all.get(i).filter(|c| c.from <= index) {
            Some(c) => (
                c.position(index, rate),
                c.map.as_ref().map(|m| (m, c.range())),
            ),
            None => (index, None),
        }
    }
}

impl Route {
    pub fn corrected(&self) -> bool {
        self.inputs.iter().any(|i| !i.corrections.empty())
    }
}
pub struct Plan {
    project: Id,
    rev: u64,
    block: Block,
    asset: Asset,
    range: Range<u64>,
    lanes: [bool; 2],
    settings: Settings,
}
pub struct Prepared {
    project: Id,
    rev: u64,
    block: Block,
}
impl Prepared {
    pub fn command(self, s: &Session) -> Result<Command> {
        if (self.project, self.rev) != (s.p.id, s.rev) {
            return Err("The song changed. Select the note or phrase again.".into());
        }
        Ok(Command::Edit(self.block))
    }
}
fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        Err("Local correction cancelled. The recording is unchanged.".into())
    } else {
        Ok(())
    }
}
impl Plan {
    pub fn new(
        s: &Session,
        id: Id,
        side: Option<usize>,
        range: Range<u64>,
        settings: Settings,
    ) -> Result<Self> {
        let block = s.p.blocks.get(&id).ok_or("Choose a recording.")?;
        let route = block.route().ok_or("Choose an audio block.")?;
        let asset = block
            .input_source()
            .and_then(|h| s.p.media.get(h))
            .ok_or("Missing recording.")?;
        if matches!(asset.data, Content::Offline) {
            return Err("Restore the recording before correcting it.".into());
        }
        route.validate(asset)?;
        let lanes = [0, 1].map(|i| {
            i < usize::from(asset.channels)
                && side.is_none_or(|j| j == i)
                && route.layout.input().is_none_or(|j| j == i)
        });
        if !lanes.contains(&true) || range.start >= range.end || range.end > asset.frames {
            return Err("Choose an available input and a range inside the recording.".into());
        }
        settings.check(asset.rate, range.end - range.start)?;
        for (input, enabled) in route.inputs.iter().zip(lanes) {
            if enabled {
                input.corrections.replacing(&range)?;
                if settings != Settings::default() && input.repairs.moves(&range) {
                    return Err("Undo the reversal in this range before correcting a note.".into());
                }
            }
        }
        Ok(Self {
            project: s.p.id,
            rev: s.rev,
            block: block.clone(),
            asset: asset.clone(),
            range,
            lanes,
            settings,
        })
    }
    fn margins(&self, stop: &AtomicBool) -> Result<()> {
        // Test both inputs separately. A loud companion must never make a
        // consonant on a quieter side look like room tone.
        let mut reader = self.asset.reader()?;
        let guard = u64::from(self.asset.rate / 200);
        let left = self.range.start + guard + u64::from(self.settings.frames.min(0).unsigned_abs());
        let right = self.range.end - guard - u64::from(self.settings.frames.max(0).unsigned_abs());
        let mut peaks = [0f32; 2];
        let mut edges = [0f32; 2];
        for i in self.range.clone() {
            if i.is_multiple_of(4096) {
                check(stop)?;
            }
            let v = reader.get(i)?;
            for (j, enabled) in self.lanes.iter().enumerate() {
                if !enabled {
                    continue;
                }
                peaks[j] = peaks[j].max(v[j].abs());
                if i < left || i >= right {
                    edges[j] = edges[j].max(v[j].abs())
                }
            }
        }
        if peaks.iter().all(|p| *p < 1e-5) {
            return Err("The selected phrase is silent.".into());
        }
        if edges
            .into_iter()
            .zip(peaks)
            .any(|(edge, peak)| edge > 0.0001 + peak * 0.035)
        {
            return Err("Include quiet space at both ends and room to move the phrase. Try a smaller nudge.".into());
        }
        Ok(())
    }
    pub fn run(self, stop: &AtomicBool) -> Result<Prepared> {
        check(stop)?;
        if self.settings.frames != 0 {
            self.margins(stop)?
        }
        let map = if self.settings.cents == 0 {
            None
        } else {
            Some(elastic::Map::for_region(
                &self.asset,
                self.block.source().unwrap(),
                self.range.clone(),
                self.lanes,
                self.settings.cents,
                stop,
            )?)
        };
        let edit = Change {
            from: self.range.start,
            to: self.range.end,
            frames: self.settings.frames,
            map,
        };
        let mut block = self.block;
        let route = block.route_mut().ok_or("Choose a recording.")?;
        for (v, enabled) in route.inputs.iter_mut().zip(self.lanes) {
            if enabled {
                v.corrections.replace(&edit)?;
            }
        }
        route.validate(&self.asset)?;
        check(stop)?;
        Ok(Prepared {
            project: self.project,
            rev: self.rev,
            block,
        })
    }
}
