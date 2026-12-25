//! A sampled instrument is a collection of immutable single notes. Files
//! are only opened during explicit local import. Project data has no paths.
use crate::{elastic::SampleReader, project::*};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

const PREFIX: &str = "sample:";
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const NAMING: &str = "Choose one set of notes, such as Piano 60.wav and Piano 64.wav. Use one MIDI key per file from 0 to 127.";
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Instrument {
    roots: BTreeMap<u8, String>,
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name.trim() == name
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}
pub(crate) fn name(id: &str) -> &str {
    id.strip_prefix(PREFIX).unwrap_or(id)
}
fn parse(path: &Path) -> Result<(&str, u8)> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        return Err(NAMING.into());
    }
    let (label, num) = path
        .file_stem()
        .and_then(|x| x.to_str())
        .and_then(|s| s.rsplit_once(' '))
        .ok_or(NAMING)?;
    let key = num.parse::<u8>().map_err(|_| NAMING)?;
    if !valid_name(label) || key > 127 || !num.bytes().all(|n| n.is_ascii_digit()) {
        return Err(NAMING.into());
    }
    Ok((label, key))
}
impl Instrument {
    pub(crate) fn check(&self, p: &Project, id: &str) -> Result<()> {
        if !id.strip_prefix(PREFIX).is_some_and(valid_name)
            || self.roots.is_empty()
            || self.roots.len() > 128
        {
            return Err("Invalid sampled instrument name or root count.".into());
        }
        let mut channels = None;
        let mut total = 0;
        for (key, hash) in &self.roots {
            let a = p
                .media
                .get(hash)
                .ok_or("A recorded instrument note is missing.")?;
            total += a.bytes();
            if *key > 127
                || a.frames > u64::from(a.rate) * 30
                || total > MAX_BYTES
                || channels.is_some_and(|c| c != a.channels)
            {
                return Err("Use the same channel count for all notes, up to 30 seconds each and 128 MiB decoded per instrument.".into());
            }
            channels = Some(a.channels);
        }
        Ok(())
    }
    pub(crate) fn references(&self, hash: &str) -> bool {
        self.roots.values().any(|v| v == hash)
    }
    pub(crate) fn bound(&self) -> usize {
        1024 + 128 * self.roots.len()
    }
    fn nearest(&self, key: u8) -> (u8, &str) {
        let low = self.roots.range(..=key).next_back();
        let high = self.roots.range(key..).next();
        // Maps are validated before scheduling. Prefer the higher recording
        // on ties to avoid pitching bright attacks up unnecessarily.
        let (&root, source) = [high, low]
            .into_iter()
            .flatten()
            .min_by_key(|(k, _)| k.abs_diff(key))
            .expect("non-empty sampled instrument");
        (root, source)
    }
    pub(crate) fn mono(&self, p: &Project) -> bool {
        p.media[self.nearest(60).1].channels == 1
    }
    pub(crate) fn demo(&self, id: &str) -> Block {
        let centre = self.nearest(60).0;
        let notes = [0u8, 4, 7, 12]
            .into_iter()
            .enumerate()
            .map(|(i, d)| {
                let mut note = Note::new(centre.min(115) + d, i as u64 * PPQ / 2, PPQ / 2);
                note.velocity = 0.48 + i as f32 * 0.13;
                note
            })
            .collect();
        Block::notes(name(id), id, BAR, notes)
    }
}
/// Called only on an import worker's private draft. The caller commits the
/// draft after a revision/cancellation check, making import one undo step.
pub(crate) fn load(p: &mut Project, paths: &[PathBuf], cancel: &AtomicBool) -> Result<String> {
    let label = parse(paths.first().ok_or(NAMING)?)?.0;
    let id = format!("{PREFIX}{label}");
    let mut selected = BTreeMap::new();
    if paths.len() > 128 {
        return Err(NAMING.into());
    }
    for path in paths {
        let (group, root) = parse(path)?;
        if group != label || selected.insert(root, path).is_some() {
            return Err(NAMING.into());
        }
    }
    let mut map = Instrument {
        roots: BTreeMap::new(),
    };
    let mut size = 0u64;
    for (root, path) in selected {
        if cancel.load(Ordering::Acquire) {
            return Err("Instrument import cancelled.".into());
        }
        let wav = hound::WavReader::open(path).map_err(err)?;
        let spec = wav.spec();
        let frames = u64::from(wav.duration());
        size += frames * u64::from(spec.channels) * 4;
        if frames > u64::from(spec.sample_rate) * 30 || spec.channels > 2 || size > MAX_BYTES {
            return Err("Choose mono or stereo WAV notes up to 30 seconds each and 128 MiB decoded in total.".into());
        }
        let a = Asset::wav_checked(path, cancel)?;
        map.roots.insert(root, p.register_checked(a, cancel)?);
    }
    map.check(p, &id)?;
    if p.sampled.get(&id).is_some_and(|existing| **existing != map) {
        return Err(
            "A different instrument already uses this name. Rename the new WAV set first.".into(),
        );
    }
    p.sampled.insert(id.clone(), Arc::new(map));
    Ok(id)
}

pub(crate) fn straight(ms: &i16) -> bool {
    *ms == 0
}
/// Low to high for a positive stroke, high to low for a negative one.
/// Group only truly simultaneous attacks, independent of drawing order.
pub(crate) fn offsets(notes: &[Note], ms: i16) -> BTreeMap<(u64, u8), u64> {
    let mut times = BTreeMap::new();
    if ms == 0 {
        return times;
    }
    let mut keys: Vec<_> = notes.iter().map(|n| (n.at, n.key)).collect();
    keys.sort_unstable();
    keys.dedup();
    let span = u64::from(ms.unsigned_abs()) * u64::from(RATE) / 1000;
    for chord in keys.chunk_by(|a, b| a.0 == b.0) {
        if chord.len() < 2 {
            continue;
        }
        let last = (chord.len() - 1) as u64;
        for (i, &k) in chord.iter().enumerate() {
            let rank = if ms > 0 { i as u64 } else { last - i as u64 };
            times.insert(k, span * rank / last);
        }
    }
    times
}
#[derive(Clone)]
pub(crate) struct Voice {
    reader: SampleReader,
    filter: f32,
    state: [f32; 2],
    gain: f32,
    length: u64,
}
impl Voice {
    pub(crate) fn new(map: &Instrument, p: &Project, n: &Note, cents: i16) -> Result<Self> {
        let (root, hash) = map.nearest(n.key);
        let a = &p.media[hash];
        let step = (a.rate as f64 / RATE as f64)
            * 2.0_f64.powf((n.key as f64 - root as f64) / 12. + f64::from(cents) / 1200.);
        let length = (a.frames as f64 / step).ceil() as u64;
        // Quiet gestures have a softer pick. Keep strong attacks open.
        let cutoff = 850. + 16000. * n.velocity * n.velocity;
        Ok(Self {
            reader: SampleReader::new(a, step)?,
            length,
            state: [0.; 2],
            filter: 1. - (-std::f32::consts::TAU * cutoff / RATE as f32).exp(),
            gain: n.velocity.powf(1.32),
        })
    }
    pub(crate) fn duration(&self, held: u64) -> u64 {
        self.length.min(held + u64::from(RATE) * 36 / 100)
    }
    pub(crate) fn frame(&mut self, age: u64, held: u64) -> Result<[f32; 2]> {
        if age >= self.duration(held) {
            return Ok([0.; 2]);
        }
        let x = self.reader.read(age)?;
        let release = age.saturating_sub(held) as f32 / RATE as f32;
        let attack = (age as f32 / 12.).min(1.);
        let tail = ((self.duration(held) - age - 1) as f32 / 144.).min(1.);
        let gain = self.gain * attack * tail * (-20. * release).exp();
        for (s, v) in self.state.iter_mut().zip(x) {
            *s += self.filter * (v - *s)
        }
        Ok(self.state.map(|s| s * gain))
    }
}

#[cfg(test)]
#[path = "instrument_tests.rs"]
mod tests;
