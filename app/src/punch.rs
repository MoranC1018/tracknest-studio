//! Explicit, bounded song recording. No device I/O lives in the edit model.
//! Punch positions are absolute 48 kHz frames and the end is exclusive.
use crate::{commands::Session, comp, project::*};
use std::collections::BTreeSet;

pub const MAX_PASSES: u8 = 8;
pub const MAX_DURATION: u64 = RATE as u64 * 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    Count,
    Backing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Punch {
    pub from: u64,
    pub to: u64,
    pub passes: u8,
    pub lead: Lead,
    /// Existing song placement to hear before the punch and keep afterwards.
    pub main: Option<Id>,
}

#[derive(Clone, Copy, Debug)]
pub struct Prepared {
    pub(crate) range: Punch,
    lead: u64,
    project: Id,
    revision: u64,
}

impl Punch {
    pub fn at(p: &Project, tick: u64, bars: u64) -> Result<Self> {
        if !(1..=32).contains(&bars) || tick > END - bars * BAR {
            return Err("Choose 1 to 32 bars inside the song.".into());
        }
        Ok(Self {
            from: p.frame(tick),
            to: p.frame(tick + bars * BAR),
            passes: 1,
            lead: Lead::Count,
            main: None,
        })
    }
    pub fn over(p: &Project, clip: Id) -> Result<Self> {
        let span = comp::bounds(p, comp::song_take(p, clip)?.1)?;
        Ok(Self {
            from: span.start,
            to: span.end,
            passes: 1,
            lead: Lead::Count,
            main: Some(clip),
        })
    }
    pub fn prepare(self, s: &Session) -> Result<Prepared> {
        let p = &s.p;
        let count = usize::from(self.passes);
        if !(1..=MAX_PASSES).contains(&self.passes) {
            return Err("Choose 1 to 8 passes.".into());
        }
        if self.to > p.frame(END) || self.to.saturating_sub(self.from) < 6 {
            return Err("Set Out after In. Leave at least six frames inside the song.".into());
        }
        if self.to - self.from > MAX_DURATION / u64::from(self.passes) {
            return Err(
                "Shorten the range or use fewer passes. Two minutes total are available.".into(),
            );
        }
        if p.blocks.len() + count > MAX_BLOCKS
            || p.tracks.len() + count > 256
            || p.next > u64::MAX / 2 - 3 * count as u64
        {
            return Err("There is no room for these takes. Choose fewer passes or free up tracks and blocks.".into());
        }
        if let Some(id) = self.main {
            let span = Self::over(p, id)?;
            if self.from < span.from || self.to > span.to {
                return Err("Keep In and Out within the selected clip.".into());
            }
        }
        // Carry the fractional-tick offset through a tempo change. When the
        // punch starts in bar one, use the available preceding audio only.
        let at = p.tick(self.from);
        let lead =
            match self.lead {
                Lead::Count => (RATE as f64 * 240. / p.bpm(at) as f64).round() as u64,
                Lead::Backing if self.from == 0 => return Err(
                    "Backing needs time before In. Choose Four clicks at the start of the song."
                        .into(),
                ),
                Lead::Backing if at < BAR => self.from,
                Lead::Backing => (p.frame(at) - p.frame(at - BAR)).min(self.from),
            };
        Ok(Prepared {
            range: self,
            lead,
            project: p.id,
            revision: s.rev,
        })
    }
}

pub(crate) fn input_frame(n: u64, hz: u32) -> usize {
    ((n * u64::from(hz) + u64::from(RATE) / 2) / u64::from(RATE)) as usize
}

impl Prepared {
    pub fn request(&self) -> Punch {
        self.range
    }
    pub fn lead(&self) -> u64 {
        self.lead
    }
    pub fn period(&self) -> u64 {
        self.range.to - self.range.from
    }
    pub fn duration(&self) -> u64 {
        self.period() * u64::from(self.range.passes)
    }
    /// Source-frame cuts relative to the first retained sample. Round each
    /// boundary from the original arm point, never from a prior rounded cut.
    pub fn boundaries(&self, hz: u32) -> Result<Vec<usize>> {
        if !(8000..=192000).contains(&hz) {
            return Err("Choose an input rate between 8 and 192 kHz.".into());
        }
        let skip = input_frame(self.lead, hz);
        Ok((0..=self.range.passes)
            .map(|i| input_frame(self.lead + u64::from(i) * self.period(), hz) - skip)
            .collect())
    }
    /// Called after the stream is stopped. The caller owns the complete dry
    /// buffer until the transaction succeeds, so every failure is recoverable.
    pub fn accept(&self, s: &mut Session, audio: &Asset) -> Result<Vec<Id>> {
        if s.p.id != self.project
            || s.rev != self.revision
            || self.range.prepare(s)?.lead != self.lead
        {
            return Err(
                "The song changed during the take. Keep the complete recording as a WAV.".into(),
            );
        }
        let cuts = self.boundaries(audio.rate)?;
        let Content::Pcm(data) = &audio.data else {
            return Err("Expected the dry recording in memory.".into());
        };
        if data.is_empty()
            || data.len() as u64 != audio.frames
            || data.len() > *cuts.last().unwrap()
        {
            return Err("The captured duration does not match the selected passage.".into());
        }
        let mut clips = Vec::new();
        s.transaction(|p| {
            let mut names: BTreeSet<String> = p
                .blocks
                .values()
                .map(|b| b.name.clone())
                .chain(p.tracks.iter().map(|t| t.name.clone()))
                .collect();
            let mut next = 1;
            let tick = p.tick(self.range.from);
            for (i, pair) in cuts.windows(2).enumerate() {
                let start = pair[0];
                if start >= data.len() {
                    break;
                }
                let end = pair[1].min(data.len());
                let mut samples = Vec::new();
                samples
                    .try_reserve_exact(end - start)
                    .map_err(|_| "Not enough memory to separate takes.")?;
                samples.extend_from_slice(&data[start..end]);
                let media = Asset::pcm(samples, audio.rate, audio.channels)?;
                let name = loop {
                    let test = format!("Pass {next:02}");
                    next += 1;
                    if names.insert(test.clone()) {
                        break test;
                    }
                };
                let block = p.add_audio(name.clone(), media)?;
                let track = p.add_track(0, name)?;
                let id = p.place(track, block, tick)?;
                let placement = &mut p.track_mut(track)?.clips[0];
                placement.locks.insert(String::new(), self.range.from);
                placement.mute = i > 0 || self.range.main.is_some();
                clips.push(id);
            }
            clips
                .first()
                .copied()
                .ok_or_else(|| "No input reached the passage.".into())
        })?;
        Ok(clips)
    }
}
