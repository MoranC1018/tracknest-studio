//! Non-destructive phrase comping. Store the result as ordinary placements.
//! All positions and fade lengths in this module use 48 kHz project frames.
use crate::project::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

pub const MAX_TAKES: usize = 32;
pub const MAX_CHOICES: usize = 1024;
pub const MAX_FADE: u32 = RATE / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub clip: Id,
    pub from: u64,
    pub to: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comp {
    /// First is the main performance. All must be distinct song placements.
    pub takes: Vec<Id>,
    /// Sorted, non-overlapping intervals from the other takes.
    pub picks: Vec<Choice>,
    pub fade: u32,
    pub mute_originals: bool,
    pub deep: bool,
}

pub fn bounds(p: &Project, c: &Placement) -> Result<Range<u64>> {
    let natural = p
        .blocks
        .get(&c.block)
        .and_then(|b| b.audio_frames(p))
        .ok_or("Choose audio clips in the song.")?;
    let remaining = natural.saturating_sub(c.offset);
    let len = c.span.unwrap_or(remaining);
    let start = p.start(c);
    if len == 0 || len > remaining {
        return Err("The clip trim no longer fits its recording.".into());
    }
    let end = start.checked_add(len).ok_or("Invalid take length.")?;
    Ok(start..end)
}

pub(crate) fn song_take(p: &Project, id: Id) -> Result<(&Track, &Placement)> {
    p.tracks
        .iter()
        .find_map(|t| t.clips.iter().find(|c| c.id == id).map(|c| (t, c)))
        .ok_or_else(|| "Choose audio clips in the song, outside a group.".to_owned())
}

#[derive(Clone, Copy, Debug)]
struct Slice {
    choice: Choice,
    fade_in: u32,
    fade_out: u32,
}

fn unique_name(base: String, used: &BTreeSet<String>) -> String {
    if !used.contains(&base) {
        return base;
    }
    let mut index = 2;
    loop {
        let option = format!("{base} {index}");
        if !used.contains(&option) {
            return option;
        }
        index += 1;
    }
}
impl Comp {
    pub fn new(takes: Vec<Id>) -> Self {
        Self {
            takes,
            picks: vec![],
            fade: RATE / 200,
            mute_originals: true,
            deep: true,
        }
    }
    /// Painting the main performance erases choices in just this interval.
    /// Damage to a different part of a previous choice is never implied.
    pub fn choose(&mut self, clip: Id, from: u64, to: u64) -> Result<()> {
        if from >= to || !self.takes.contains(&clip) || self.picks.len() > MAX_CHOICES {
            return Err("Choose part of an available take.".into());
        }
        let mut picks = Vec::with_capacity(self.picks.len() + 2);
        for each in &self.picks {
            if each.to <= from || each.from >= to {
                picks.push(*each);
                continue;
            }
            if each.from < from {
                picks.push(Choice { to: from, ..*each });
            }
            if each.to > to {
                picks.push(Choice { from: to, ..*each });
            }
        }
        if clip != self.takes[0] {
            picks.push(Choice { clip, from, to });
        }
        picks.sort_unstable_by_key(|v| v.from);
        let mut combined: Vec<Choice> = Vec::with_capacity(picks.len());
        for pick in picks {
            if let Some(prev) = combined.last_mut() {
                if prev.to == pick.from && prev.clip == pick.clip {
                    prev.to = pick.to;
                    continue;
                }
            }
            combined.push(pick);
        }
        if combined.len() > MAX_CHOICES {
            return Err("Use at most 1024 phrases for one comp.".into());
        }
        self.picks = combined;
        Ok(())
    }

    fn plan(&self, p: &Project) -> Result<Vec<Slice>> {
        self.plan_from(|id| {
            let (_, c) = song_take(p, id)?;
            Ok((bounds(p, c)?, c.fade_in, c.fade_out))
        })
    }

    // Validate an inert draft against its saved intervals even when the
    // corresponding takes are gone. Current clip fades apply only on resume.
    pub(crate) fn check_saved(&self, mut read: impl FnMut(Id) -> Result<Range<u64>>) -> Result<()> {
        self.plan_from(|id| Ok((read(id)?, 0, 0))).map(|_| ())
    }

    fn plan_from(
        &self,
        mut read: impl FnMut(Id) -> Result<(Range<u64>, u32, u32)>,
    ) -> Result<Vec<Slice>> {
        if !(2..=MAX_TAKES).contains(&self.takes.len()) {
            return Err("Choose a main take and up to 31 overlapping alternatives.".into());
        }
        if self.picks.is_empty() || self.picks.len() > MAX_CHOICES {
            return Err("Choose a phrase from another take first.".into());
        }
        if self.fade > MAX_FADE {
            return Err("Set crossfade to 500 ms or less.".into());
        }
        let main = self.takes[0];
        let (bound, fade_in, fade_out) = read(main)?;
        let mut spans = BTreeMap::from([(main, bound.clone())]);
        for &id in &self.takes[1..] {
            let (span, _, _) = read(id)?;
            if span.end <= bound.start
                || span.start >= bound.end
                || spans.insert(id, span).is_some()
            {
                return Err("Choose different audio clips that overlap the main take.".into());
            }
        }
        let mut parts = Vec::with_capacity(self.picks.len() * 2 + 1);
        let mut at = bound.start;
        for &pick in &self.picks {
            let Some(source) = spans.get(&pick.clip) else {
                return Err("That take is no longer selected.".into());
            };
            if pick.clip == main
                || pick.from < at
                || pick.from >= pick.to
                || pick.from < source.start
                || pick.to > source.end
                || pick.to > bound.end
            {
                return Err("Choose non-overlapping phrases inside both recordings.".into());
            }
            if at < pick.from {
                parts.push(Choice {
                    clip: main,
                    from: at,
                    to: pick.from,
                });
            }
            parts.push(pick);
            at = pick.to;
        }
        if at < bound.end {
            parts.push(Choice {
                clip: main,
                from: at,
                to: bound.end,
            });
        }
        let mut slices: Vec<_> = parts
            .iter()
            .map(|&choice| Slice {
                choice,
                fade_in: 0,
                fade_out: 0,
            })
            .collect();
        slices[0].fade_in = fade_in;
        slices.last_mut().unwrap().fade_out = fade_out;
        if self.fade > 0 {
            // Existing clip envelopes reach unity after N intervals. Include
            // both endpoints so coincident linear ramps add to exactly one.
            let n = u64::from(self.fade) + 1;
            for (i, pair) in parts.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                let cut = b.from;
                // Split the available space between adjacent joins. Shift a
                // join inwards when one recording ends at the target cut.
                let left = (cut - spans[&b.clip].start).min((a.to - a.from) / 2);
                let right = (spans[&a.clip].end - cut).min((b.to - b.from) / 2);
                if left + right < n || (i > 0 && a.to - a.from < n) {
                    return Err("Too little shared audio for this crossfade. Shorten it or choose a hard cut.".into());
                }
                let before = (n / 2).clamp(n.saturating_sub(right), left);
                slices[i].choice.to = cut + (n - before);
                slices[i].fade_out = self.fade;
                slices[i + 1].choice.from = cut - before;
                slices[i + 1].fade_in = self.fade;
            }
        }
        if slices.len() > 1
            && slices.iter().any(|s| {
                u64::from(s.fade_in) + u64::from(s.fade_out) >= s.choice.to - s.choice.from
            })
        {
            return Err(
                "Fades overlap. Shorten the blend, move the phrase or reduce the main clip fades."
                    .into(),
            );
        }
        Ok(slices)
    }
    pub fn check(&self, p: &Project) -> Result<()> {
        self.plan(p).map(|_| ())
    }

    /// Compare the main performance and comp through the same strip. Only
    /// the temporary score changes. In either version the other takes are
    /// silent, including when the user chooses to hear the backing.
    pub fn audition(&self, p: &Project, use_comp: bool, backing: bool) -> Result<Project> {
        let mut preview = p.clone();
        let compare = if use_comp {
            let mut work = self.clone();
            work.deep = false;
            work.mute_originals = true;
            work.apply(&mut preview)?
        } else {
            let &main = self.takes.first().ok_or("Select a main take.")?;
            let (primary, source) = song_take(p, main)?;
            bounds(p, source)?;
            let mut item = source.clone();
            item.id = preview.alloc();
            item.mute = false;
            for c in preview.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                if self.takes.contains(&c.id) {
                    c.mute = true;
                }
            }
            let id = preview.add_track(0, "Main take")?;
            preview.inherit_output(primary.id, id);
            let track = preview.track_mut(id)?;
            track.mix = primary.mix;
            track.volume = primary.volume.clone();
            track.motion = primary.motion.clone();
            track.clips.push(item);
            id
        };
        if !backing {
            preview.tracks.retain(|t| t.id == compare);
            preview.routing = Default::default();
            let t = preview.track_mut(compare)?;
            t.mix.mute = false;
            t.mix.solo = false;
        }
        preview.validate()?;
        Ok(preview)
    }

    pub(crate) fn apply(&self, p: &mut Project) -> Result<Id> {
        let slices = self.plan(p)?;
        let (primary, _) = song_take(p, self.takes[0])?;
        let name = unique_name(
            format!(
                "Comp · {}",
                primary.name.chars().take(96).collect::<String>()
            ),
            &p.tracks.iter().map(|t| t.name.clone()).collect(),
        );
        let mix = primary.mix;
        let volume = primary.volume.clone();
        let motion = primary.motion.clone();
        let primary_id = primary.id;
        let takes = self
            .takes
            .iter()
            .map(|&id| {
                let (_, c) = song_take(p, id)?;
                Ok((id, (c.clone(), p.start(c))))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mut copies = BTreeMap::new();
        let mut names = if self.deep {
            p.blocks.values().map(|b| b.name.clone()).collect()
        } else {
            BTreeSet::new()
        };
        let mut clips = Vec::with_capacity(slices.len());
        for Slice {
            choice,
            fade_in,
            fade_out,
        } in slices
        {
            let (old, start) = &takes[&choice.clip];
            let mut c = old.clone();
            c.id = p.alloc();
            if self.deep {
                let fresh = !copies.contains_key(&c.block);
                c.block = p.fork(c.block, &mut copies)?;
                if fresh {
                    let block = p.blocks.get_mut(&c.block).ok_or("Missing editable copy")?;
                    let short = block.name.chars().take(96).collect::<String>();
                    block.name = unique_name(format!("{short} · Comp"), &names);
                    names.insert(block.name.clone());
                }
            }
            c.offset += choice.from - *start;
            c.span = Some(choice.to - choice.from);
            c.at = p.tick(choice.from);
            c.locks = BTreeMap::from([(String::new(), choice.from)]);
            c.mute = false;
            c.fade_in = fade_in;
            c.fade_out = fade_out;
            clips.push(c);
        }
        if self.mute_originals {
            let ids = self.takes.iter().copied().collect::<BTreeSet<_>>();
            for c in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                if ids.contains(&c.id) {
                    c.mute = true;
                }
            }
        }
        let id = p.add_track(0, name)?;
        p.inherit_output(primary_id, id);
        let track = p.track_mut(id)?;
        track.mix = mix;
        track.volume = volume;
        track.motion = motion;
        track.clips = clips;
        Ok(id)
    }
}
