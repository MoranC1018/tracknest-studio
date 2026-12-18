//! Standard MIDI file interchange. Audio, mix effects and preset-specific
//! timbre stay in .nest. MIDI carries note, velocity and tempo events.
use crate::{beats::SOUNDS, project::*, storage::staged};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::Path,
};
type Edge = (u64, bool, u8, u8, u8);
const PERCUSSION: u8 = 9;
struct Events {
    notes: Vec<Edge>,
    map_drums: bool,
    channel: u8,
    drum_end: u64,
}
fn gather(p: &Project, c: &Placement, origin: u64, out: &mut Events) -> Result<()> {
    if c.mute {
        return Ok(());
    }
    let at = origin + c.at;
    let b = &p.blocks[&c.block];
    match &b.kind {
        Kind::Audio { .. } => {}
        Kind::Notes { notes, preset, .. } => {
            let end = c.offset + c.span.unwrap_or(b.length - c.offset);
            let sound = if out.map_drums {
                crate::beats::Sound::lookup(preset).ok().map(|(_, s)| s)
            } else {
                None
            };
            if sound.is_some() {
                out.drum_end = out.drum_end.max(at + end - c.offset);
            }
            for n in notes {
                let start = n.at.max(c.offset);
                let off = (n.at + n.len).min(end);
                if start >= off || n.velocity == 0. {
                    continue;
                }
                if out.notes.len() > 1_000_000 {
                    return Err("MIDI export exceeds the event limit".into());
                }
                let v = (n.velocity * 127.).round().max(1.) as u8;
                let (ch, key) = sound.map_or((out.channel, n.key), |v| (PERCUSSION, v.1));
                out.notes.push((at + start - c.offset, true, key, v, ch));
                out.notes.push((at + off - c.offset, false, key, 0, ch));
            }
        }
        Kind::Group { tracks } => {
            for t in tracks {
                for child in &t.clips {
                    gather(p, child, at, out)?
                }
            }
        }
    }
    Ok(())
}
fn timed<'a>(delta: u64, kind: TrackEventKind<'a>) -> Result<TrackEvent<'a>> {
    if delta > 0x0fff_ffff {
        return Err("Gap too long for MIDI".into());
    }
    Ok(TrackEvent {
        delta: (delta as u32).into(),
        kind,
    })
}
/// Preserve written pitches, including any custom keys on a drum part.
pub fn write_midi(p: &Project, dest: &Path) -> Result<()> {
    write(p, dest, false)
}
/// Route the drum grid sounds, including alternate voices, to their kit keys on channel 10.
pub fn write_drum_midi(p: &Project, dest: &Path) -> Result<()> {
    write(p, dest, true)
}
fn write(p: &Project, dest: &Path, map_drums: bool) -> Result<()> {
    p.validate()?;
    let mut smf = Smf::new(Header::new(
        Format::Parallel,
        Timing::Metrical((PPQ as u16).into()),
    ));
    let mut tempos = vec![];
    let mut last = 0;
    for point in &p.tempos {
        let us = (60_000_000_000f64 / point.bpm as f64).round() as u32;
        tempos.push(timed(
            point.at - last,
            TrackEventKind::Meta(MetaMessage::Tempo(us.into())),
        )?);
        last = point.at;
    }
    let end = timed(0, TrackEventKind::Meta(MetaMessage::EndOfTrack))?;
    tempos.push(end);
    smf.tracks.push(tempos);
    for (i, t) in p.tracks.iter().enumerate() {
        let channel = (i % 15) as u8;
        let mut events = Events {
            notes: vec![],
            map_drums,
            channel: channel + u8::from(channel >= PERCUSSION),
            drum_end: 0,
        };
        for c in &t.clips {
            gather(p, c, 0, &mut events)?
        }
        if events.notes.is_empty() {
            continue;
        }
        events.notes.sort_unstable();
        let mut track = vec![timed(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(t.name.as_bytes())),
        )?];
        let mut last = 0;
        for (at, on, key, vel, channel) in events.notes {
            let message = if on {
                MidiMessage::NoteOn {
                    key: key.into(),
                    vel: vel.into(),
                }
            } else {
                MidiMessage::NoteOff {
                    key: key.into(),
                    vel: 0.into(),
                }
            };
            track.push(timed(
                at - last,
                TrackEventKind::Midi {
                    channel: channel.into(),
                    message,
                },
            )?);
            last = at;
        }
        // Preserve full bars of a drum group, including deliberate rests.
        track.push(timed(events.drum_end.saturating_sub(last), end.kind)?);
        smf.tracks.push(track);
    }
    if smf.tracks.len() < 2 {
        return Err("MIDI needs at least one placed instrument note".into());
    }
    staged(
        dest,
        |mut f| smf.write_std(&mut f).map_err(err),
        |tmp| read_midi(tmp).map(|_| ()),
    )
}
pub fn read_midi(path: &Path) -> Result<Project> {
    let mut p = Project::new();
    p.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    decode(path, &mut p, None)?;
    p.validate()?;
    Ok(p)
}
/// Decode into the import worker's private draft. No source IDs, song tracks or
/// tempo points are transplanted. The worker discards the draft on any error.
pub(crate) fn import_blocks(
    path: &Path,
    draft: &mut Project,
    cancel: &AtomicBool,
) -> Result<Vec<Id>> {
    decode(path, draft, Some(cancel))
}
fn decode(path: &Path, p: &mut Project, import: Option<&AtomicBool>) -> Result<Vec<Id>> {
    let mut created = Vec::new();
    if fs::metadata(path).map_err(err)?.len() > 16 * 1024 * 1024 {
        return Err("MIDI file exceeds 16 MiB".into());
    }
    let bytes = fs::read(path).map_err(err)?;
    let smf = Smf::parse(&bytes).map_err(err)?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("Only beat-based MIDI is supported".into());
    };
    let div = ppq.as_int() as u64;
    if div == 0 || smf.header.format == Format::Sequential {
        return Err("MIDI needs one shared metrical timeline".into());
    }
    let mut tempos = BTreeMap::from([(0, 120000u32)]);
    for (index, track) in smf.tracks.iter().enumerate() {
        let mut key_down: BTreeMap<(u8, u8), VecDeque<(u64, u8)>> = BTreeMap::new();
        let mut channels: BTreeMap<u8, Vec<Note>> = BTreeMap::new();
        let mut time = 0u64;
        let mut name = format!("MIDI {}", index + 1);
        for event in track {
            if import.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
                return Err("Import cancelled".into());
            }
            time += u64::from(event.delta.as_int());
            let at = (time * PPQ + div / 2) / div;
            if at > END {
                return Err("MIDI file exceeds the timeline limit".into());
            }
            match event.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(bytes)) => {
                    name = String::from_utf8_lossy(bytes).chars().take(100).collect();
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    if us.as_int() == 0 {
                        return Err("Invalid MIDI tempo".into());
                    }
                    tempos.insert(at, (60_000_000_000f64 / us.as_int() as f64).round() as u32);
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    let (key, vel) = match message {
                        MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int()),
                        MidiMessage::NoteOff { key, .. } => (key.as_int(), 0),
                        _ => continue,
                    };
                    let queued = key_down.entry((ch, key)).or_default();
                    if vel > 0 {
                        queued.push_back((at, vel))
                    } else if let Some((start, v)) = queued.pop_front() {
                        let mut n = Note::new(key, start, (at - start).max(1));
                        n.velocity = v as f32 / 127.;
                        channels.entry(ch).or_default().push(n);
                    }
                }
                _ => {}
            }
        }
        for (ch, mut notes) in channels {
            notes.sort_by_key(|n| (n.at, n.key));
            let mut kit: BTreeMap<u8, Vec<Note>> = BTreeMap::new();
            if ch == PERCUSSION {
                let (drums, other): (Vec<_>, Vec<_>) = notes
                    .into_iter()
                    .partition(|n| SOUNDS.iter().any(|v| v.1 == n.key));
                for n in drums {
                    kit.entry(n.key).or_default().push(n);
                }
                notes = other;
            }
            if !notes.is_empty() {
                let title = if ch == PERCUSSION {
                    format!("{name} · Other keys")
                } else {
                    format!("{} · {}", name, ch + 1)
                };
                let length = notes.iter().map(|n| n.at + n.len).max().unwrap_or(BAR);
                let block = p.add(Block::notes(&title, "soft-keys", length, notes));
                if import.is_none() {
                    let t = p.add_track(0, title)?;
                    p.place(t, block, 0)?;
                }
                created.push(block);
            }
            if !kit.is_empty() {
                let end = (time * PPQ + div / 2) / div;
                let length = kit
                    .values()
                    .flatten()
                    .map(|n| n.at + n.len)
                    .max()
                    .unwrap_or(1)
                    .max(end)
                    .div_ceil(BAR)
                    * BAR;
                let title = format!("{name} · Drums");
                let group = p.add(Block {
                    id: 0,
                    name: title.clone(),
                    length,
                    kind: Kind::Group { tracks: vec![] },
                });
                for sound in SOUNDS {
                    if let Some(notes) = kit.remove(&sound.1) {
                        let block = p.add(Block::notes(sound.name(), sound.0, length, notes));
                        let t = p.add_track(group, sound.name())?;
                        p.track_mut(t)?.mix.db = -9.;
                        p.place(t, block, 0)?;
                    }
                }
                if import.is_none() {
                    let track = p.add_track(0, title)?;
                    p.place(track, group, 0)?;
                }
                created.push(group);
            }
        }
    }
    if created.is_empty() {
        return Err("No complete MIDI notes found".into());
    }
    if import.is_none() {
        p.tempos = tempos
            .into_iter()
            .map(|(at, bpm)| Tempo { at, bpm })
            .collect();
    }
    Ok(created)
}

#[cfg(test)]
#[path = "midi_tests.rs"]
mod midi_tests;
