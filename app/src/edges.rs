//! Change only the bounds and linear fades of an existing placement.
//! Audio boundaries refer to the block's 48 kHz output after rate and time
//! changes. Instrument boundaries refer to the written notes in project ticks.
use crate::project::*;
use serde::{Deserialize, Serialize};

pub const MAX_FADE: u32 = 30 * RATE;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Change {
    AudioIn(u64),
    AudioOut(u64),
    PatternIn(u64),
    PatternOut(u64),
    FadeIn(u32),
    FadeOut(u32),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub clip: Id,
    /// Occurrence path of the parent arrangement. Empty on the song timeline
    /// or when editing a detached definition directly in Blocks.
    pub path: Vec<Id>,
    pub change: Change,
}

fn shift(value: u64, from: u64, to: u64) -> Result<u64> {
    let result = if to >= from {
        value.checked_add(to - from)
    } else {
        value.checked_sub(from - to)
    };
    result.ok_or_else(|| "This edge would move an occurrence before the song starts.".into())
}

impl Edit {
    fn origin(&self, p: &Project, parent: Id) -> Result<u64> {
        if self.path.is_empty() {
            return Ok(0);
        }
        if self.path.len() > 12 {
            return Err("Choose a shallower group.".into());
        }
        let mut scope = 0;
        let mut at = 0;
        for &id in &self.path {
            let item = p
                .tracks_in(scope)
                .and_then(|rows| {
                    rows.iter()
                        .flat_map(|row| &row.clips)
                        .find(|item| item.id == id)
                })
                .ok_or("Reopen the group before editing this occurrence.")?;
            scope = item.block;
            at += item.at;
        }
        if parent != scope {
            return Err("The selected clip is in a different group.".into());
        }
        Ok(at)
    }

    // Compute the new values without changing the project. A caller can use
    // this for a drag preview and hand the same edit to the session on release.
    pub(crate) fn preview(&self, p: &Project) -> Result<Placement> {
        use Change::*;
        let row = p.owner(self.clip).ok_or("Select a clip first.")?;
        let scope = p.scope_of(row.id).ok_or("Missing parent group.")?;
        let base = self.origin(p, scope)?;
        let old = row
            .clips
            .iter()
            .find(|c| c.id == self.clip)
            .ok_or("Missing clip.")?;
        let b = &p.blocks[&old.block];
        let mut edit = old.clone();
        match self.change {
            FadeIn(length) | FadeOut(length) => {
                if length > MAX_FADE {
                    return Err("Choose a fade of up to 30 seconds.".into());
                }
                if matches!(self.change, FadeIn(_)) {
                    edit.fade_in = length
                } else {
                    edit.fade_out = length
                }
            }
            edge => {
                if matches!(b.kind, Kind::Group { .. }) {
                    return Err(
                        "Open the group to trim its parts. You can fade the whole group here."
                            .into(),
                    );
                }
                if b.is_audio() != matches!(edge, AudioIn(_) | AudioOut(_)) {
                    return Err("Use frames for audio or ticks for a pattern.".into());
                }
                let limit = b.audio_frames(p).unwrap_or(b.length);
                let start = old.offset;
                let end = old.span.map_or(limit, |n| start + n);
                let (left, right) = match edge {
                    AudioIn(x) | PatternIn(x) => (x, end),
                    AudioOut(x) | PatternOut(x) => (start, x),
                    _ => unreachable!(),
                };
                if left >= right || right > limit {
                    return Err("Keep at least one frame or tick within the original block.".into());
                }
                if (left, right) == (start, end) {
                    return Err("This edge is already there.".into());
                }
                if left != start {
                    if b.is_audio() {
                        let instance = p.resolve(old, base, &self.path);
                        let frame = shift(p.start(&instance), start, left)?;
                        if scope == 0 {
                            edit.locks.insert(String::new(), frame);
                        }
                        edit.at = p.tick(frame).saturating_sub(base);
                    } else {
                        edit.at = shift(old.at, start, left)?;
                    }
                    if edit.at > END {
                        return Err("Keep the start inside the arrangement.".into());
                    }
                }
                edit.offset = left;
                edit.span = (right != limit).then_some(right - left);
            }
        }
        if edit == *old {
            return Err("This edge is already there.".into());
        }
        Ok(edit)
    }

    pub(crate) fn apply(&self, p: &mut Project) -> Result<Id> {
        let edit = self.preview(p)?;
        let owner = p.owner(self.clip).ok_or("Missing track.")?.id;
        if matches!(self.change, Change::AudioIn(_)) && p.scope_of(owner) != Some(0) {
            // Each linked occurrence has its own origin. Shift each absolute
            // frame by the same number of source frames, even at another BPM.
            let old = p.clip(self.clip).ok_or("Missing take.")?.offset;
            let suffix = format!("/{}", self.clip);
            for root in p.tracks.iter_mut().flat_map(|r| &mut r.clips) {
                for (path, frame) in &mut root.locks {
                    if path.ends_with(&suffix) {
                        *frame = shift(*frame, old, edit.offset)?;
                    }
                }
            }
        }
        let clip = p
            .track_mut(owner)?
            .clips
            .iter_mut()
            .find(|c| c.id == self.clip)
            .ok_or("Missing clip.")?;
        *clip = edit;
        Ok(self.clip)
    }
}
