//! A beat is an ordinary multitrack group. Every row, note, mix and ID uses
//! the same project representation as an edit in the nested arrangement.
use crate::project::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const STEP: u64 = PPQ / 4;
pub const STEPS: u16 = 16;
pub const MAX_BARS: u8 = 8;
pub const SOUNDS: [Sound; 9] = [
    Sound("tight-kick", 36),
    Sound("deep-kick", 35),
    Sound("room-snare", 38),
    Sound("hand-clap", 39),
    Sound("metal-hat", 42),
    Sound("dry-shaker", 82),
    Sound("low-tom", 45),
    Sound("brush-snare", 40),
    Sound("frame-drum", 64),
];
// An alternate occupies its existing row and uses the same MIDI kit key.
const ALTERNATES: [(usize, Sound); 8] = [
    (1, Sound("punch-kick", SOUNDS[1].1)),
    (2, Sound("wire-snare", SOUNDS[2].1)),
    (3, Sound("air-clap", SOUNDS[3].1)),
    (4, Sound("pedal-hat", SOUNDS[4].1)),
    (2, Sound("live-snare", SOUNDS[2].1)),
    (4, Sound("loose-hat", SOUNDS[4].1)),
    (1, Sound("stage-kick", SOUNDS[1].1)),
    (7, Sound("rim-click", SOUNDS[7].1)),
];
#[derive(Clone, Copy, Debug)]
pub struct Sound(pub &'static str, pub u8);
impl Sound {
    pub fn name(self) -> &'static str {
        looproom_instruments::preset(self.0).map_or(self.0, |p| p.name)
    }
    pub fn lookup(id: &str) -> Result<(usize, Self)> {
        SOUNDS
            .into_iter()
            .enumerate()
            .chain(ALTERNATES)
            .find(|(_, s)| s.0 == id)
            .ok_or_else(|| "Choose a drum sound in the beat grid.".into())
    }
    pub fn index(id: &str) -> Result<usize> {
        Self::lookup(id).map(|(i, _)| i)
    }
    /// Other sounds assigned to this lane, preserving the MIDI drum key.
    pub fn alternates(self) -> impl Iterator<Item = Self> {
        let row = Self::index(self.0).ok();
        SOUNDS
            .into_iter()
            .enumerate()
            .chain(ALTERNATES)
            .filter_map(move |(i, s)| (Some(i) == row && s.0 != self.0).then_some(s))
    }

    pub fn alternate(self) -> Option<Self> {
        self.alternates().next()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub sound: String,
    /// Zero-based sixteenth from the start of the group.
    pub step: u16,
    /// MIDI velocity 1 through 127. Zero removes the hit.
    pub velocity: u8,
    /// Ticks after the start of this step. Omit to leave existing timing alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u16>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Edit {
    New {
        name: String,
    },
    Paint {
        group: Id,
        cells: Vec<Cell>,
    },
    /// Change the instrument on one grid row, keeping the written notes.
    Replace {
        group: Id,
        from: String,
        to: String,
    },
    /// Adjust timing without quantizing a performed velocity to seven bits.
    Timing {
        group: Id,
        sound: String,
        step: u16,
        offset: u16,
    },
    Swing {
        group: Id,
        percent: u8,
    },
    /// Copy a chosen zero-based bar to the end or append an empty bar.
    Append {
        group: Id,
        repeat: Option<u8>,
    },
    Trim {
        group: Id,
    },
}

#[derive(Debug)]
pub struct Row {
    pub sound: Sound,
    pub block: Id,
    pub track: Id,
    pub muted: bool,
    pub hits: BTreeMap<u16, Note>,
}
#[derive(Debug)]
pub struct Grid {
    pub group: Id,
    pub bars: u8,
    pub rows: [Option<Row>; SOUNDS.len()],
}

const ARRANGE:&str="Open the group tracks to edit this arrangement. The beat grid needs one full drum pattern per row and one hit per sixteenth.";
fn delay(percent: u8) -> u64 {
    (2 * STEP * u64::from(percent.saturating_sub(50)) + 50) / 100
}
pub fn late(step: u16, percent: u8) -> u16 {
    if step.is_multiple_of(2) {
        0
    } else {
        delay(percent) as u16
    }
}

impl Grid {
    pub fn read(p: &Project, group: Id) -> Result<Self> {
        let b = p.blocks.get(&group).ok_or("Choose a beat group.")?;
        let Kind::Group { tracks } = &b.kind else {
            return Err("Choose a beat group.".into());
        };
        if b.length == 0
            || b.length > u64::from(MAX_BARS) * BAR
            || b.length % BAR != 0
            || tracks.len() > SOUNDS.len()
        {
            return Err(ARRANGE.into());
        }
        let mut rows: [Option<Row>; SOUNDS.len()] = Default::default();
        for t in tracks {
            let [c] = t.clips.as_slice() else {
                return Err(ARRANGE.into());
            };
            let block = p.blocks.get(&c.block).ok_or("Missing drum pattern.")?;
            let Kind::Notes { preset, notes, .. } = &block.kind else {
                return Err(ARRANGE.into());
            };
            let (i, sound) = Sound::lookup(preset).map_err(|_| ARRANGE)?;
            if rows[i].is_some()
                || c.at != 0
                || c.offset != 0
                || c.span.is_some()
                || block.length != b.length
                || notes.len() > usize::from(MAX_BARS) * usize::from(STEPS)
            {
                return Err(ARRANGE.into());
            }
            let mut hits = BTreeMap::new();
            for n in notes {
                if n.at >= b.length || hits.insert((n.at / STEP) as u16, n.clone()).is_some() {
                    return Err(ARRANGE.into());
                }
            }
            rows[i] = Some(Row {
                sound,
                block: c.block,
                track: t.id,
                muted: t.mix.mute || c.mute,
                hits,
            });
        }
        Ok(Self {
            group,
            bars: (b.length / BAR) as u8,
            rows,
        })
    }
    pub fn sound(&self, index: usize) -> Sound {
        self.rows[index]
            .as_ref()
            .map_or(SOUNDS[index], |row| row.sound)
    }
    pub fn note(&self, index: usize, step: u16) -> Option<&Note> {
        self.rows.get(index)?.as_ref()?.hits.get(&step)
    }
    pub fn hits(&self) -> usize {
        self.rows.iter().flatten().map(|r| r.hits.len()).sum()
    }
    /// None describes mixed timing or an empty set of offbeats.
    pub fn swing(&self) -> Option<u8> {
        let mut times = self
            .rows
            .iter()
            .flatten()
            .flat_map(|r| r.hits.iter())
            .filter(|(step, _)| **step % 2 == 1)
            .map(|(_, n)| n.at % STEP);
        let first = times.next()?;
        if times.any(|n| n != first) {
            return None;
        }
        (50..=75).find(|v| delay(*v) == first)
    }
    fn add_row(&mut self, p: &mut Project, i: usize, sound: Sound) -> Result<()> {
        let name = sound.name();
        let block = p.add(Block::notes(
            name,
            sound.0,
            BAR * u64::from(self.bars),
            vec![],
        ));
        let track = p.add_track(self.group, name)?;
        p.track_mut(track)?.mix.db = -9.;
        p.place(track, block, 0)?;
        self.rows[i] = Some(Row {
            sound,
            block,
            track,
            muted: false,
            hits: BTreeMap::new(),
        });
        Ok(())
    }
    fn replace(&mut self, p: &mut Project, from: &str, to: &str) -> Result<()> {
        let index = Sound::index(from)?;
        let current = self.sound(index);
        let Some(next) = current
            .alternates()
            .find(|s| s.0 == to && current.0 == from)
        else {
            return Err("Select the current drum and its alternate sound.".into());
        };
        let Some(row) = self.rows[index].as_ref() else {
            return self.add_row(p, index, next);
        };
        let block = p.blocks.get_mut(&row.block).ok_or(ARRANGE)?;
        let Kind::Notes { preset, .. } = &mut block.kind else {
            return Err(ARRANGE.into());
        };
        *preset = next.0.into();
        if block.name == current.name() {
            block.name = next.name().into();
        }
        let track = p.track_mut(row.track)?;
        if track.name == current.name() {
            track.name = next.name().into();
        }
        Ok(())
    }
    fn paint(&mut self, p: &mut Project, cells: Vec<Cell>) -> Result<()> {
        let length = BAR * u64::from(self.bars);
        if cells.is_empty()
            || cells.len() > usize::from(self.bars) * usize::from(STEPS) * SOUNDS.len()
        {
            return Err("Choose at least one step within this beat.".into());
        }
        let mut seen = BTreeSet::new();
        let mut changed = BTreeSet::new();
        for c in cells {
            let (i, sound) = Sound::lookup(&c.sound)?;
            if self.rows[i].as_ref().is_some_and(|r| r.sound.0 != c.sound) {
                return Err(
                    "The drum has changed. Select the current sound before editing.".into(),
                );
            }
            if c.step >= u16::from(self.bars) * STEPS
                || c.velocity > 127
                || c.offset.is_some_and(|v| u64::from(v) >= STEP)
                || !seen.insert((i, c.step))
            {
                return Err(
                    "Each drum step needs one position, velocity and timing inside the beat."
                        .into(),
                );
            }
            if c.velocity == 0 {
                if let Some(row) = &mut self.rows[i] {
                    if row.hits.remove(&c.step).is_some() {
                        changed.insert(i);
                    }
                }
                continue;
            }
            if self.rows[i].is_none() {
                self.add_row(p, i, sound)?;
            }
            let row = self.rows[i].as_mut().ok_or(ARRANGE)?;
            let start = u64::from(c.step) * STEP;
            let mut note = row
                .hits
                .get(&c.step)
                .cloned()
                .unwrap_or_else(|| Note::new(sound.1, start, STEP / 2));
            if let Some(v) = c.offset {
                note.at = start + u64::from(v);
            }
            if note.at + note.len > length {
                return Err("Move this hit earlier or shorten it in the piano roll.".into());
            }
            note.velocity = f32::from(c.velocity) / 127.;
            if row.hits.get(&c.step) == Some(&note) {
                continue;
            }
            if note.id == 0 {
                note.id = p.alloc();
            }
            row.hits.insert(c.step, note);
            changed.insert(i);
        }
        if changed.is_empty() {
            return Err("These steps are already set.".into());
        }
        for i in changed {
            let row = self.rows[i].as_ref().ok_or(ARRANGE)?;
            *p.blocks
                .get_mut(&row.block)
                .and_then(Block::notes_mut)
                .ok_or(ARRANGE)? = row.hits.values().cloned().collect();
        }
        Ok(())
    }

    fn set_swing(&self, p: &mut Project, percent: u8) -> Result<()> {
        if !(50..=75).contains(&percent) {
            return Err("Choose a swing between 50% and 75%.".into());
        }
        let mut changed = false;
        for row in self.rows.iter().flatten() {
            let b = p.blocks.get_mut(&row.block).ok_or(ARRANGE)?;
            let end = b.length;
            for n in b.notes_mut().ok_or(ARRANGE)? {
                let step = n.at / STEP;
                if step.is_multiple_of(2) {
                    continue;
                }
                let at = step * STEP + delay(percent);
                if at + n.len > end {
                    return Err(
                        "Swing would cut the last hit. Shorten it in the piano roll first.".into(),
                    );
                }
                changed |= n.at != at;
                n.at = at;
            }
        }
        if !changed {
            return Err("No offbeats to change. Draw on steps 2, 4, 6 or 8.".into());
        }
        Ok(())
    }

    fn resize(&self, p: &mut Project, append: bool, repeat: Option<u8>) -> Result<()> {
        if append && (self.bars >= MAX_BARS || repeat.is_some_and(|i| i >= self.bars)) {
            return Err("Choose an existing bar. The grid holds up to eight bars.".into());
        }
        if !append && self.bars <= 1 {
            return Err("Keep at least one bar.".into());
        }
        let end = BAR * u64::from(self.bars);
        let length = if append { end + BAR } else { end - BAR };
        let ids = self
            .rows
            .iter()
            .flatten()
            .map(|r| r.block)
            .collect::<BTreeSet<_>>();
        // Only count actual references, not the number of times this beat plays.
        if p.all_tracks()
            .flat_map(|t| &t.clips)
            .filter(|c| ids.contains(&c.block))
            .count()
            != ids.len()
        {
            return Err("A drum part is also used outside this beat. Make a Deep Copy before changing its length.".into());
        }
        for row in self.rows.iter().flatten() {
            if !append {
                let t = p.track(row.track).ok_or(ARRANGE)?;
                if row.hits.values().any(|n| n.at + n.len > length)
                    || [&t.volume, &t.motion.pan, &t.motion.delay]
                        .iter()
                        .any(|curve| curve.points.last().is_some_and(|pt| pt.at > length))
                {
                    return Err("The last bar still contains hits or automation. Keep it or clear them first.".into());
                }
            }
            let mut copies = vec![];
            if let Some(bar) = repeat {
                let start = u64::from(bar) * BAR;
                for n in row
                    .hits
                    .values()
                    .filter(|n| (start..start + BAR).contains(&n.at))
                {
                    if n.at + n.len > start + BAR {
                        return Err("A hit continues into the next bar. Use the piano roll to adjust it before repeating.".into());
                    }
                    let mut m = n.clone();
                    m.id = p.alloc();
                    m.at += end - start;
                    copies.push(m);
                }
            }
            let b = p.blocks.get_mut(&row.block).ok_or(ARRANGE)?;
            b.length = length;
            b.notes_mut().ok_or(ARRANGE)?.extend(copies);
        }
        p.blocks.get_mut(&self.group).ok_or(ARRANGE)?.length = length;
        Ok(())
    }
}

impl Edit {
    pub(crate) fn apply(self, p: &mut Project) -> Result<Id> {
        let id = match self {
            Self::New { name } => {
                if name.trim().is_empty() {
                    return Err("Name the new beat.".into());
                }
                p.add(Block {
                    id: 0,
                    name,
                    length: BAR,
                    kind: Kind::Group { tracks: vec![] },
                })
            }
            Self::Paint { group, cells } => {
                Grid::read(p, group)?.paint(p, cells)?;
                group
            }
            Self::Replace { group, from, to } => {
                Grid::read(p, group)?.replace(p, &from, &to)?;
                group
            }
            Self::Timing {
                group,
                sound,
                step,
                offset,
            } => {
                let kit = Grid::read(p, group)?;
                let row = kit.rows[Sound::index(&sound)?]
                    .as_ref()
                    .filter(|r| r.sound.0 == sound)
                    .ok_or("Select a hit first.")?;
                let old = row.hits.get(&step).ok_or("Select a hit first.")?;
                let at = u64::from(step) * STEP + u64::from(offset);
                if u64::from(offset) >= STEP || at + old.len > p.blocks[&row.block].length {
                    return Err(
                        "Keep this hit inside its step and its end inside the pattern.".into(),
                    );
                }
                let n = p
                    .blocks
                    .get_mut(&row.block)
                    .and_then(Block::notes_mut)
                    .and_then(|v| v.iter_mut().find(|n| n.id == old.id))
                    .ok_or(ARRANGE)?;
                n.at = at;
                group
            }
            Self::Swing { group, percent } => {
                Grid::read(p, group)?.set_swing(p, percent)?;
                group
            }
            Self::Append { group, repeat } => {
                Grid::read(p, group)?.resize(p, true, repeat)?;
                group
            }
            Self::Trim { group } => {
                Grid::read(p, group)?.resize(p, false, None)?;
                group
            }
        };
        Ok(id)
    }
}
