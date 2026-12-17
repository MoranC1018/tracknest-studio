//! Standard MIDI file interchange. Audio, mix effects and preset-specific
//! timbre stay in .nest. MIDI carries note, velocity and tempo events.
use crate::{project::*, storage::staged};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::Path,
};
type Edge = (u64, bool, u8, u8);
fn gather(p: &Project, c: &Placement, origin: u64, out: &mut Vec<Edge>) -> Result<()> {
    if c.mute {
        return Ok(());
    }
    let at = origin + c.at;
    let b = &p.blocks[&c.block];
    match &b.kind {
        Kind::Audio { .. } => {}
        Kind::Notes { notes, .. } => {
            let end = c.offset + c.span.unwrap_or(b.length - c.offset);
            for n in notes {
                let start = n.at.max(c.offset);
                let off = (n.at + n.len).min(end);
                if start >= off || n.velocity == 0. {
                    continue;
                }
                if out.len() > 1_000_000 {
                    return Err("MIDI export exceeds the event limit".into());
                }
                let v = (n.velocity * 127.).round().max(1.) as u8;
                out.push((at + start - c.offset, true, n.key, v));
                out.push((at + off - c.offset, false, n.key, 0));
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
pub fn write_midi(p: &Project, dest: &Path) -> Result<()> {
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
        let mut notes = vec![];
        for c in &t.clips {
            gather(p, c, 0, &mut notes)?
        }
        if notes.is_empty() {
            continue;
        }
        notes.sort_unstable();
        let mut track = vec![timed(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(t.name.as_bytes())),
        )?];
        let mut last = 0;
        for (at, on, key, vel) in notes {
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
                    channel: ((i % 16) as u8).into(),
                    message,
                },
            )?);
            last = at;
        }
        track.push(end);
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
    let mut p = Project::new();
    p.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut tempos = BTreeMap::from([(0, 120000u32)]);
    for (index, track) in smf.tracks.iter().enumerate() {
        let mut key_down: BTreeMap<(u8, u8), VecDeque<(u64, u8)>> = BTreeMap::new();
        let mut channels: BTreeMap<u8, Vec<Note>> = BTreeMap::new();
        let mut time = 0u64;
        let mut name = format!("MIDI {}", index + 1);
        for event in track {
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
            let length = notes.iter().map(|n| n.at + n.len).max().unwrap_or(BAR);
            let title = format!("{} · {}", name, ch + 1);
            let block = p.add(Block::notes(&title, "soft-keys", length, notes));
            let t = p.add_track(0, title)?;
            p.place(t, block, 0)?;
        }
    }
    p.tempos = tempos
        .into_iter()
        .map(|(at, bpm)| Tempo { at, bpm })
        .collect();
    if p.tracks.is_empty() {
        return Err("No complete MIDI notes found".into());
    }
    p.validate()?;
    Ok(p)
}
