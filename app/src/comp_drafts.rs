//! A named vocal draft remembers lane choices. It has no audio output.
//! Keep the IDs and time base even if a user subsequently deletes a take.
//! Reusing it always requires the actual song placements to match again.
use crate::{
    comp::{self, Comp},
    project::*,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ops::Range, sync::Arc};

pub const MAX_DRAFTS: usize = 64;
const CHANGED: &str =
    "A take was moved, trimmed, replaced or removed. Restore the original takes to resume.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    clip: Id,
    track: Id,
    block: Id,
    source: String,
    rate: u32,
    from: u64,
    to: u64,
    // Store the exact factors independent of decimal serialization.
    speed: u32,
    stretch: u64,
    frame: u64,
    offset: u64,
    length: u64,
}
impl Anchor {
    fn read(p: &Project, id: Id) -> Result<Self> {
        let (track, c) = comp::song_take(p, id).map_err(|_| CHANGED)?;
        let block = p.blocks.get(&c.block).ok_or(CHANGED)?;
        let Kind::Audio {
            source,
            from,
            to,
            speed,
            ..
        } = &block.kind
        else {
            return Err(CHANGED.into());
        };
        let media = p.media.get(source).ok_or(CHANGED)?;
        if matches!(media.data, Content::Offline) {
            return Err("A take is offline. Restore its source before resuming.".into());
        }
        let span = comp::bounds(p, c).map_err(|_| CHANGED)?;
        Ok(Self {
            clip: id,
            track: track.id,
            block: c.block,
            source: source.clone(),
            rate: media.rate,
            from: *from,
            to: *to,
            speed: speed.to_bits(),
            stretch: block.time_pitch().length.to_bits(),
            frame: span.start,
            offset: c.offset,
            length: span.end - span.start,
        })
    }

    fn check(&self, p: &Project, clip: Id) -> Result<Range<u64>> {
        let speed = f32::from_bits(self.speed);
        let stretch = f64::from_bits(self.stretch);
        if self.clip != clip
            || [self.clip, self.track, self.block]
                .iter()
                .any(|&id| id == 0 || id >= p.next || p.comp_draft(id).is_some())
            || self.clip == self.block
            || self.clip == self.track
            || self.track == self.block
            || self.source.len() != 64
            || !self.source.bytes().all(|c| c.is_ascii_hexdigit())
            || !(8000..=192000).contains(&self.rate)
            || self.to > u64::from(self.rate) * 86400
            || self.from >= self.to
            || !(0.25..=4.).contains(&speed)
            || !(0.5..=2.).contains(&stretch)
            || self.frame > u64::from(RATE) * 86400 * 64
            || self.length == 0
            || self.length
                > playback_frames(self.from, self.to, self.rate, speed, stretch)
                    .saturating_sub(self.offset)
        {
            return Err("Invalid source identity or timing in a vocal draft.".into());
        }
        Ok(self.frame..self.frame + self.length)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub id: Id,
    pub name: String,
    pub action: Comp,
    anchors: Vec<Anchor>,
}
impl Saved {
    pub(crate) fn maximum_bytes(&self) -> usize {
        512 + 6 * self.name.len() + self.anchors.len() * 640 + self.action.picks.len() * 128
    }
    /// Move the stored choices and checks together. Rebuilding from the
    /// current clips could silently revive an invalid draft.
    pub(crate) fn shift(&mut self, frames: u64) {
        for a in &mut self.anchors {
            a.frame += frames;
        }
        for pick in &mut self.action.picks {
            pick.from += frames;
            pick.to += frames;
        }
    }
    fn capture(p: &Project, id: Id, name: String, action: Comp) -> Result<Self> {
        action.check(p)?;
        let anchors = action
            .takes
            .iter()
            .map(|&id| Anchor::read(p, id))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            id,
            name,
            action,
            anchors,
        })
    }
    fn check(&self, p: &Project) -> Result<()> {
        if self.name.is_empty()
            || self.name.len() > 256
            || self.name != self.name.trim()
            || self
                .name
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err("Give the draft a short name on one line.".into());
        }
        if self.anchors.len() != self.action.takes.len() {
            return Err("The saved lanes and take positions differ.".into());
        }
        let mut anchors = self.anchors.iter();
        self.action
            .check_saved(|id| anchors.next().ok_or("Missing take position.")?.check(p, id))
    }
    pub fn available(&self, p: &Project) -> Result<()> {
        for old in &self.anchors {
            if Anchor::read(p, old.clip)? != *old {
                return Err(CHANGED.into());
            }
        }
        self.action.check(p)
    }
}

impl Project {
    pub fn comp_drafts(&self) -> &[Arc<Saved>] {
        &self.comp_drafts
    }
    pub fn comp_draft(&self, id: Id) -> Option<&Saved> {
        self.comp_drafts
            .iter()
            .find(|d| d.id == id)
            .map(AsRef::as_ref)
    }
    pub fn resume_comp(&self, id: Id) -> Result<Comp> {
        let d = self
            .comp_draft(id)
            .ok_or("Choose a vocal draft in this song.")?;
        d.available(self)?;
        Ok(d.action.clone())
    }
    pub(crate) fn check_comp_drafts(&self, check: &mut impl FnMut(Id) -> Result<()>) -> Result<()> {
        if self.comp_drafts.len() > MAX_DRAFTS {
            return Err("Keep up to 64 vocal drafts in one song.".into());
        }
        let mut names = HashSet::new();
        for d in &self.comp_drafts {
            check(d.id)?;
            d.check(self)?;
            if !names.insert(d.name.to_lowercase()) {
                return Err("That draft name is taken. Choose another name.".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Edit {
    Add { name: String, action: Comp },
    Update { id: Id, name: String, action: Comp },
    Remove(Id),
}
impl Edit {
    pub(crate) fn apply(self, p: &mut Project) -> Result<Id> {
        let index = |p: &Project, id: Id| {
            p.comp_drafts
                .iter()
                .position(|d| d.id == id)
                .ok_or("Choose a saved vocal draft.")
        };
        match self {
            Self::Add { name, action } => {
                if p.comp_drafts.len() >= MAX_DRAFTS {
                    return Err("This song already has 64 vocal drafts.".into());
                }
                let id = p.alloc();
                let saved = Saved::capture(p, id, name, action)?;
                p.comp_drafts.push(Arc::new(saved));
                Ok(id)
            }
            Self::Update { id, name, action } => {
                let i = index(p, id)?;
                let old = &p.comp_drafts[i];
                old.available(p)?;
                let saved = Saved::capture(p, id, name, action)?;
                if **old == saved {
                    return Err("The saved choices are unchanged.".into());
                }
                p.comp_drafts[i] = Arc::new(saved);
                Ok(id)
            }
            Self::Remove(id) => {
                let i = index(p, id)?;
                p.comp_drafts.remove(i);
                Ok(id)
            }
        }
    }
}

#[cfg(test)]
#[path = "comp_draft_tests.rs"]
mod tests;
