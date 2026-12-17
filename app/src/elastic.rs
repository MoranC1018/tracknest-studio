//! Independent pitch and duration. The source remains immutable. A small
//! waveform-similarity map lives with the block, shared across linked uses.
use crate::{
    commands::{Command, Session},
    project::*,
};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[path = "alignment.rs"]
mod alignment;
#[path = "resample.rs"]
mod resample;
pub(crate) use resample::{Playback, SampleReader};

const SCALE: f64 = 1_000_000_000_000.;
const SUB: f64 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Multiplier applied to the current unprocessed playback duration.
    pub length: f64,
    pub cents: i16,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            length: 1.,
            cents: 0,
        }
    }
}
impl Settings {
    /// A beat fit follows every tempo step in the requested interval, taking
    /// effect once. Later tempo edits keep the recording on its absolute clock.
    pub fn fit_beats(p: &Project, block: Id, at: u64, beats: u64, cents: i16) -> Result<Self> {
        let end = beats
            .checked_mul(PPQ)
            .and_then(|d| at.checked_add(d))
            .filter(|t| *t > at && *t <= END)
            .ok_or("Choose a positive beat count inside the song timeline.")?;
        Self::fit_frames(p, block, p.frame(end) - p.frame(at), cents)
    }
    pub fn fit_frames(p: &Project, block: Id, frames: u64, cents: i16) -> Result<Self> {
        let dry = Self::base_frames(p, block)?;
        let length = (frames as f64 / dry).clamp(0.5, 2.);
        let result = Self {
            length: (length * SCALE).round() / SCALE,
            cents,
        };
        result.check()?;
        if frames == 0 || (result.length * dry).round().max(1.) as u64 != frames {
            return Err("This length is outside 50% to 200%. Try another number of beats or trim the block.".into());
        }
        Ok(result)
    }
    pub(crate) fn base_frames(p: &Project, block: Id) -> Result<f64> {
        let Some(Block {
            kind:
                Kind::Audio {
                    source,
                    from,
                    to,
                    speed,
                    ..
                },
            ..
        }) = p.blocks.get(&block)
        else {
            return Err("Choose a recording.".into());
        };
        let a = p.media.get(source).ok_or("The recording is unavailable.")?;
        Ok((to - from) as f64 * f64::from(RATE) / (f64::from(a.rate) * f64::from(*speed)))
    }
    pub fn check(self) -> Result<()> {
        if !(0.5..=2.).contains(&self.length) || !(-1200..=1200).contains(&self.cents) {
            return Err("Set length between 50% and 200% and pitch within one octave.".into());
        }
        Ok(())
    }
    fn pitch(self) -> f64 {
        2f64.powf(f64::from(self.cents) / 1200.)
    }
    fn slope(self) -> f64 {
        self.pitch() * self.length
    }
    fn hop(self, rate: u32) -> u64 {
        (f64::from(rate) * 0.020 / self.length.max(1.)).round() as u64
    }
    fn count(self, a: &Asset) -> usize {
        (a.frames.div_ceil(self.hop(a.rate)) + 1) as usize
    }
}
fn radius(rate: u32) -> i32 {
    // The full search span has to cover at least one cycle. A ±10 ms
    // search cannot align a low B (32.4 ms period) when the optimal
    // displacement wraps. At 192 kHz this remains within i16 eighth-samples.
    (rate / 50) as i32
}
fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        Err("Time and pitch edit cancelled. No changes applied.".into())
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Map {
    // Fixed precision prevents deserialization from shifting a split by one frame.
    length: u64,
    cents: i16,
    source: String,
    shifts: Vec<i16>,
    attacks: Vec<u64>,
}
impl Map {
    pub(crate) fn maximum_bytes(&self) -> usize {
        // i16 with sign and delimiter, then unsigned native frame numbers.
        256 + 7 * self.shifts.len() + 21 * self.attacks.len()
    }
    pub fn settings(&self) -> Settings {
        Settings {
            length: self.length as f64 / SCALE,
            cents: self.cents,
        }
    }
    pub(crate) fn validate(&self, source: &str, a: &Asset) -> Result<()> {
        let settings = self.settings();
        settings.check()?;
        if self.source != source
            || settings == Settings::default()
            || self.shifts.len() != settings.count(a)
            || self.shifts.first() != Some(&0)
            || self
                .shifts
                .iter()
                .any(|d| i32::from(*d).abs() > radius(a.rate) * SUB as i32)
            || self.attacks.iter().any(|&i| i >= a.frames)
            || self
                .attacks
                .windows(2)
                .any(|v| v[1] < v[0] + u64::from(a.rate) / 100)
        {
            return Err(
                "Time and pitch data do not match the recording. Open an intact backup.".into(),
            );
        }
        Ok(())
    }
}
impl Block {
    pub fn time_pitch(&self) -> Settings {
        match &self.kind {
            Kind::Audio {
                elastic: Some(map), ..
            } => map.settings(),
            _ => Settings::default(),
        }
    }
}

pub struct Plan {
    project: Id,
    rev: u64,
    block: Block,
    asset: Asset,
    settings: Settings,
}
pub struct Prepared {
    project: Id,
    rev: u64,
    result: Block,
}
impl Prepared {
    fn check_revision(&self, s: &Session) -> Result<()> {
        if self.project != s.p.id || self.rev != s.rev {
            return Err("The song changed during analysis. Try the edit again.".into());
        }
        Ok(())
    }
    /// A preview has no placements to shorten. Only Apply needs to reject
    /// a change which would invalidate an existing trim on a linked clip.
    pub(crate) fn audition(mut self, s: &Session) -> Result<Block> {
        self.check_revision(s)?;
        self.result.id = 0;
        Ok(self.result)
    }
    pub fn command(self, s: &Session) -> Result<Command> {
        self.check_revision(s)?;
        let id = self.result.id;
        let frames = self
            .result
            .audio_frames(&s.p)
            .ok_or("The recording is missing.")?;
        if s.p
            .all_tracks()
            .flat_map(|t| &t.clips)
            .filter(|c| c.block == id)
            .any(|c| c.offset >= frames || c.span.is_some_and(|n| n > frames - c.offset))
        {
            return Err("A trimmed placement reaches beyond the new end. Lengthen this block or shorten that placement first.".into());
        }
        Ok(Command::Edit(self.result))
    }
}
impl Plan {
    pub fn new(s: &Session, id: Id, settings: Settings) -> Result<Self> {
        settings.check()?;
        s.p.validate()?;
        let block = s.p.blocks.get(&id).ok_or("Choose a recording.")?;
        let Kind::Audio { source, .. } = &block.kind else {
            return Err("Choose an audio block.".into());
        };
        let input = block.input_source().unwrap_or(source);
        let asset = s.p.media.get(input).ok_or("Missing audio.")?;
        if matches!(asset.data, Content::Offline) && settings != Settings::default() {
            return Err("Restore the original before analyzing pitch and duration.".into());
        }
        Ok(Self {
            project: s.p.id,
            rev: s.rev,
            block: block.clone(),
            asset: asset.clone(),
            settings,
        })
    }
    pub fn run(self, cancel: &AtomicBool) -> Result<Prepared> {
        check(cancel)?;
        let mut b = self.block;
        let Kind::Audio {
            elastic, source, ..
        } = &mut b.kind
        else {
            return Err("Choose a recording.".into());
        };
        let n = (self.settings.length * SCALE).round() as u64;
        let settings = Settings {
            length: n as f64 / SCALE,
            ..self.settings
        };
        *elastic = if settings == Settings::default() {
            None
        } else {
            let (shifts, attacks) = alignment::analyse(&self.asset, settings, cancel)?;
            let map = Map {
                length: n,
                cents: settings.cents,
                source: source.clone(),
                shifts,
                attacks,
            };
            map.validate(source, &self.asset)?;
            Some(Arc::new(map))
        };
        check(cancel)?;
        Ok(Prepared {
            project: self.project,
            rev: self.rev,
            result: b,
        })
    }
}

#[cfg(test)]
mod capacity {
    use super::*;
    #[test]
    fn many_long_pitch_maps_cannot_leave_an_unsaveable_edit_or_history_step() {
        // A synthetic one-hour descriptor keeps this a metadata test. No PCM
        // is allocated or read. Independent definitions serialize separately.
        let mut p = Project::new();
        let id = p
            .add_audio("Long take", Asset::mono(vec![0.; 1200], RATE).unwrap())
            .unwrap();
        let mut b = p.blocks[&id].clone();
        let Kind::Audio {
            source,
            elastic,
            to,
            ..
        } = &mut b.kind
        else {
            unreachable!()
        };
        let a = p.media.get_mut(source).unwrap();
        a.frames = u64::from(RATE) * 3600;
        a.data = Content::Offline;
        *to = a.frames;
        let fx = Settings {
            length: 1.,
            cents: 14,
        };
        let mut shifts = vec![1250; fx.count(a)];
        shifts[0] = 0;
        *elastic = Some(Arc::new(Map {
            length: SCALE as u64,
            cents: fx.cents,
            source: source.clone(),
            shifts,
            attacks: vec![],
        }));
        let mut s = Session::from_project(p);
        s.apply(Command::Edit(b.clone())).unwrap();
        let rev = s.rev;
        let result = s.transaction(|draft| {
            for _ in 0..38 {
                draft.add(b.clone());
            }
            Ok(id)
        });
        assert!(
            matches!(result,Err(ref e) if e.contains("32 MiB")),
            "Unexpected result {result:?}"
        );
        assert_eq!(s.rev, rev);
        assert_eq!(s.p.blocks.len(), 1);
        assert_eq!(s.p.blocks[&id].time_pitch(), fx);
        assert!(s.undo());
        assert_eq!(s.p.blocks[&id].time_pitch(), Settings::default());
    }
}
