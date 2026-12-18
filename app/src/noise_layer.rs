//! A block keeps its original recording. The optional render is
//! immutable media too, addressed by content, never a live effect.
use super::*;
use crate::commands::Session;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    original: String,
    pub output: String,
    pub profiles: [Option<Profile>; 2],
    algorithm: u8,
    // An unreferenced import may have had these bytes already. Only
    // remove a render we know was created by a reduction operation.
    managed: bool,
}
impl Layer {
    pub(crate) fn validate(&self, p: &Project, key: &str) -> Result<()> {
        let dry = p.media.get(key).ok_or("Missing original recording.")?;
        let wet = p
            .media
            .get(&self.output)
            .ok_or("Missing noise reduction media.")?;
        if self.algorithm != 1
            || self.original != key
            || key == self.output
            || (dry.channels, dry.rate, dry.frames) != (wet.channels, wet.rate, wet.frames)
            || self.profiles.iter().all(Option::is_none)
            || (dry.channels == 1 && self.profiles[1].is_some())
        {
            return Err("The noise reduction does not belong to this recording.".into());
        }
        for profile in self.profiles.iter().flatten() {
            profile.validate(dry)?;
        }
        Ok(())
    }
}
impl Block {
    pub fn noise(&self) -> Option<&Layer> {
        match &self.kind {
            Kind::Audio { reduction, .. } => reduction.as_deref(),
            _ => None,
        }
    }
    /// The signal before sample repairs and channel controls. source()
    /// always identifies the untouched recording and its take position.
    pub fn input_source(&self) -> Option<&str> {
        self.noise()
            .map(|v| v.output.as_str())
            .or_else(|| self.source())
    }
}

pub struct Plan {
    project: Id,
    rev: u64,
    block: Id,
    original: String,
    dry: Asset,
    profiles: [Option<Profile>; 2],
    requested: [Option<Profile>; 2],
    same: bool,
    expected: Option<String>,
}
pub struct Prepared {
    project: Id,
    rev: u64,
    block: Id,
    render: Option<(Layer, Asset)>,
}
impl Plan {
    /// Choose a native, unprocessed noise-only range, or None to reset.
    /// Keep the other channel's settings, even on a split definition.
    pub fn new(s: &Session, id: Id, side: Option<usize>, sample: Option<Profile>) -> Result<Self> {
        s.p.validate()?;
        let b = s.p.blocks.get(&id).ok_or("Select a recording.")?;
        let Kind::Audio {
            source, channels, ..
        } = &b.kind
        else {
            return Err("Choose an audio block.".into());
        };
        let a = &s.p.media[source];
        if matches!(a.data, Content::Offline) {
            return Err("Restore the original audio before reducing noise.".into());
        }
        if let Some(p) = sample {
            p.validate(a)?;
        }
        let old = b.noise().map(|x| x.profiles).unwrap_or_default();
        let mut profiles = old;
        let mut requested = [None; 2];
        let mut available = false;
        for i in 0..a.channels as usize {
            if side.is_none_or(|v| v == i) && channels.layout.input().is_none_or(|j| j == i) {
                profiles[i] = sample;
                requested[i] = sample;
                available = true;
            }
        }
        if !available {
            return Err("Choose an input available on this recording.".into());
        }
        let same = profiles == old;
        if same
            && sample.is_some()
            && b.noise()
                .is_some_and(|x| matches!(s.p.media[&x.output].data, Content::Offline))
        {
            return Self::rebuild(s, id);
        }
        if same && sample.is_none() {
            return Err("The selected input is already dry.".into());
        }
        Ok(Self {
            project: s.p.id,
            rev: s.rev,
            block: id,
            original: source.clone(),
            dry: a.clone(),
            profiles,
            requested,
            same,
            expected: None,
        })
    }
    /// Rebuild exactly the committed signal, including different profiles
    /// on the two sides, without touching the damaged file.
    pub fn rebuild(s: &Session, id: Id) -> Result<Self> {
        s.p.validate()?;
        let prior =
            s.p.blocks
                .get(&id)
                .and_then(Block::noise)
                .ok_or("No saved noise reduction.")?;
        let a = &s.p.media[&prior.original];
        if matches!(a.data, Content::Offline) {
            return Err("Restore the original recording first.".into());
        }
        if !matches!(s.p.media[&prior.output].data, Content::Offline) {
            return Err("The cleaned signal is already available.".into());
        }
        Ok(Self {
            project: s.p.id,
            rev: s.rev,
            block: id,
            original: prior.original.clone(),
            dry: a.clone(),
            profiles: prior.profiles,
            requested: [None; 2],
            same: false,
            expected: Some(prior.output.clone()),
        })
    }
    pub fn preview(
        &self,
        selection: Range<u64>,
        mode: Signal,
        cancel: &AtomicBool,
    ) -> Result<Asset> {
        if mode == Signal::Render
            || selection.end.saturating_sub(selection.start) > 10 * u64::from(self.dry.rate)
        {
            return Err("Choose up to ten seconds to compare.".into());
        }
        process(&self.dry, self.requested, selection, mode, cancel)
    }
    pub fn run(self, cancel: &AtomicBool) -> Result<Prepared> {
        check_cancel(cancel)?;
        if self.same {
            return Err("This noise reduction is already applied.".into());
        }
        let render = if self.profiles.iter().all(Option::is_none) {
            None
        } else {
            let asset = process(
                &self.dry,
                self.profiles,
                0..self.dry.frames,
                Signal::Render,
                cancel,
            )?;
            let output = asset.stream(&mut std::io::sink(), cancel)?;
            if self.expected.is_some_and(|previous| previous != output) {
                return Err(
                    "This rebuild differs from the saved sound. Keep the file and open a backup."
                        .into(),
                );
            }
            if output == self.original {
                return Err("The noise reduction made no audible change.".into());
            }
            Some((
                Layer {
                    original: self.original,
                    output,
                    profiles: self.profiles,
                    algorithm: 1,
                    managed: false,
                },
                asset,
            ))
        };
        check_cancel(cancel)?;
        Ok(Prepared {
            project: self.project,
            rev: self.rev,
            block: self.block,
            render,
        })
    }
}
impl Prepared {
    pub fn apply(self, s: &mut Session) -> Result<Id> {
        if self.project != s.p.id || self.rev != s.rev {
            return Err("The song changed. Sample the background again.".into());
        }
        s.end_gesture();
        s.transaction(move |p| {
            let next = if let Some((mut layer, a)) = self.render {
                layer.managed = !p.media.contains_key(&layer.output)
                    || p.blocks
                        .values()
                        .filter_map(Block::noise)
                        .any(|other| other.managed && other.output == layer.output);
                if p.media
                    .get(&layer.output)
                    .is_none_or(|v| matches!(v.data, Content::Offline))
                {
                    p.media.insert(layer.output.clone(), a);
                }
                Some(Arc::new(layer))
            } else {
                None
            };
            let b = p
                .blocks
                .get_mut(&self.block)
                .ok_or("The block has been removed.")?;
            let Kind::Audio { reduction, .. } = &mut b.kind else {
                return Err("Choose a recording.".into());
            };
            let previous = std::mem::replace(reduction, next);
            if let Some(prior) = previous.filter(|v| v.managed) {
                let hash = Some(prior.output.as_str());
                if !p
                    .blocks
                    .values()
                    .any(|b| b.source() == hash || b.input_source() == hash)
                    && !p.sampled.values().any(|s| s.references(&prior.output))
                {
                    p.media.remove(&prior.output);
                }
            }
            Ok(self.block)
        })
    }
}
