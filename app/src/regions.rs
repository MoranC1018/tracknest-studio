//! Named song passages. These are inert until a musician recalls one.
//! A temporary loop is view state and never upgrades a project file.
use crate::{project::*, render::Excerpt};
use serde::{Deserialize, Serialize};

pub const MAX_REGIONS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Span {
    /// Global song ticks, from inclusive In to exclusive Out.
    Beats { start: u64, end: u64 },
    /// Global song frames at the project rate, with the same half-open rule.
    Time { start: u64, end: u64 },
}
impl Span {
    pub(crate) fn check(self) -> Result<()> {
        let (a, b, max) = match self {
            Self::Beats { start, end } => (start, end, END),
            Self::Time { start, end } => (start, end, u64::from(RATE) * 86400 * 64),
        };
        if a >= b || b > max {
            return Err("Set In before Out and stay within the timeline.".into());
        }
        Ok(())
    }
    /// Resolving an old name is possible even when edits have shortened the
    /// song. Never extend a mix or silently clamp a recalled passage.
    pub fn frames(self, p: &Project) -> Result<Excerpt> {
        self.check()?;
        let span = match self {
            Self::Beats { start, end } => Excerpt {
                start: p.frame(start),
                end: p.frame(end),
            },
            Self::Time { start, end } => Excerpt { start, end },
        };
        Ok(span)
    }
    pub fn playable(self, p: &Project) -> Result<Excerpt> {
        let span = self.frames(p)?;
        span.length(p.song_frames(), 0)
            .map_err(|_| "This range extends past the song. Adjust its ends before using it.")?;
        Ok(span)
    }
}
impl From<Excerpt> for Span {
    fn from(w: Excerpt) -> Self {
        Self::Time {
            start: w.start,
            end: w.end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub id: Id,
    pub name: String,
    pub span: Span,
}

impl Region {
    pub(crate) fn check(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.name.len() > 512
            || self.name.chars().any(char::is_control)
        {
            return Err("Give the range a short name on one line.".into());
        }
        self.span.check()
    }
}

impl Project {
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
    pub fn region(&self, id: Id) -> Option<&Region> {
        self.regions.iter().find(|r| r.id == id)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Edit {
    Add { name: String, span: Span },
    Update { id: Id, name: String, span: Span },
    Remove(Id),
}
impl Edit {
    pub(crate) fn apply(self, p: &mut Project) -> Result<Id> {
        let locate = |p: &Project, id: Id| {
            p.regions
                .iter()
                .position(|r| r.id == id)
                .ok_or("Choose a saved range in this song.")
        };
        match self {
            Self::Add { name, span } => {
                if p.regions.len() >= MAX_REGIONS {
                    return Err("This project already has 1,024 saved ranges.".into());
                }
                span.playable(p)?;
                let id = p.alloc();
                p.regions.push(Region { id, name, span });
                Ok(id)
            }
            Self::Update { id, name, span } => {
                let i = locate(p, id)?;
                let old = &p.regions[i];
                if span != old.span {
                    span.playable(p)?;
                } else if old.name == name {
                    return Err("The saved range is unchanged.".into());
                }
                p.regions[i] = Region { id, name, span };
                Ok(id)
            }
            Self::Remove(id) => {
                let i = locate(p, id)?;
                p.regions.remove(i);
                Ok(id)
            }
        }
    }
}
