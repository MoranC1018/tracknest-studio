//! Independent Standard MIDI File events at the drum/notes boundary.
use super::*;
use crate::{
    beats::{Cell, Edit, Grid, SOUNDS},
    commands::{Command, Session},
    scratch,
};

fn manual() -> Vec<u8> {
    // Format 0, 960 ticks. Kick and hat on channel 10, another key on
    // channel 10 outside our kit and the same pitch on a melodic channel.
    let events = [
        0, 0x99, 36, 110, 0, 42, 87, 0, 77, 64, 0, 0x90, 36, 89, 120, 0x89, 36, 0, 0, 42, 0, 0, 77,
        0, 0, 0x80, 36, 0, 0x81, 40, 0x99, 39, 71, 120, 39, 0, 0, 0xff, 0x2f, 0,
    ];
    let mut header = b"MThd\x00\x00\x00\x06\x00\x00\x00\x01\x03\xc0MTrk".to_vec();
    header.extend((events.len() as u32).to_be_bytes());
    header.extend(events);
    header
}
fn lights(p: &Project) -> Id {
    p.blocks
        .values()
        .find(|b| matches!(b.kind, Kind::Group { .. }))
        .expect("Known channel 10 instruments need one editable drum group")
        .id
}

#[test]
fn import_preserves_outside_keys_and_channel_ten_hits_and_timing() {
    let dir = scratch::dir("notes-kit");
    let path = dir.join("Two channels.mid");
    fs::write(&path, manual()).unwrap();
    let p = read_midi(&path).unwrap();
    let group = lights(&p);
    let kit = Grid::read(&p, group).unwrap();
    assert_eq!((kit.bars, kit.hits(), kit.swing()), (1, 3, Some(60)));
    assert_eq!(kit.note(0, 0).unwrap().key, 36);
    let clap = kit.note(3, 1).unwrap();
    assert_eq!((clap.at, clap.len, clap.key), (288, 120, 39));
    assert_eq!((clap.velocity * 127.).round() as u8, 71);
    let mut other = p
        .blocks
        .values()
        .filter_map(|b| match &b.kind {
            Kind::Notes { preset, notes, .. } if preset == "soft-keys" => Some(notes[0].key),
            _ => None,
        })
        .collect::<Vec<_>>();
    other.sort_unstable();
    assert_eq!(other, [36, 77]);
    assert_eq!(p.tracks.len(), 3);
    assert_eq!(fs::read(&path).unwrap(), manual());
}

#[test]
fn drop_adds_a_portable_unplaced_kit_with_fresh_ids_in_a_vocal_session() {
    let dir = scratch::dir("kit-drop");
    let file = dir.join("Beat.mid");
    fs::write(&file, manual()).unwrap();
    let mut r = crate::check::Rig::new(980., 640.);
    r.app
        .session
        .transaction(|p| {
            let dry = p.add_audio("Dry line", Asset::mono(vec![0.03; 4800], RATE)?)?;
            let t = p.add_track(0, "Lead")?;
            p.place(t, dry, PPQ)
        })
        .unwrap();
    let before = r.app.session.p.clone();
    r.drop_files(vec![file]).unwrap();
    let p = &r.app.session.p;
    let kit = lights(p);
    assert_eq!(p.tempos, before.tempos);
    assert_eq!(p.tracks, before.tracks);
    assert_eq!(p.blocks[&1], before.blocks[&1]);
    assert_eq!(p.uses(kit), 0);
    assert_eq!(Grid::read(p, kit).unwrap().hits(), 3);
    p.validate().unwrap();
    let song = dir.join("Still mine.nest");
    crate::storage::save(p, &song).unwrap();
    assert_eq!(crate::storage::open(&song).unwrap().blocks, p.blocks);
    assert!(r.app.session.undo());
    assert_eq!(r.app.session.p.blocks, before.blocks);
    assert!(r.app.session.redo());
    assert_eq!(Grid::read(&r.app.session.p, kit).unwrap().hits(), 3);
}

fn song() -> Session {
    let mut s = Session::new();
    let g = s
        .apply(Command::Beat(Edit::New {
            name: "Two bars".into(),
        }))
        .unwrap();
    s.apply(Command::Beat(Edit::Paint {
        group: g,
        cells: SOUNDS
            .iter()
            .enumerate()
            .map(|(i, v)| Cell {
                sound: v.0.into(),
                step: i as u16,
                velocity: 60 + i as u8,
                offset: None,
            })
            .collect(),
    }))
    .unwrap();
    s.apply(Command::Beat(Edit::Swing {
        group: g,
        percent: 60,
    }))
    .unwrap();
    s.apply(Command::Beat(Edit::Append {
        group: g,
        repeat: None,
    }))
    .unwrap();
    let t = s.p.add_track(0, "Mixed").unwrap();
    s.p.place(t, g, 0).unwrap();
    let inst = s.p.add(Block::notes(
        "Mid",
        "soft-keys",
        BAR,
        vec![Note::new(36, 0, 120)],
    ));
    s.p.place(t, inst, 0).unwrap();
    for _ in 1..18 {
        let t = s.p.add_track(0, "Pitched").unwrap();
        s.p.place(t, inst, 0).unwrap();
    }
    s.p.tempos.push(Tempo {
        at: BAR,
        bpm: 125000,
    });
    s
}

fn inspect(path: &Path) -> Vec<(u8, u8, u8, u64)> {
    let bytes = fs::read(path).unwrap();
    let smf = Smf::parse(&bytes).unwrap();
    let mut rows = vec![];
    for track in smf.tracks {
        let mut tick = 0u64;
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Midi {
                channel,
                message: MidiMessage::NoteOn { key, vel },
            } = ev.kind
            {
                if vel.as_int() > 0 {
                    rows.push((channel.as_int(), key.as_int(), vel.as_int(), tick));
                }
            }
        }
    }
    rows
}

#[test]
fn pitched_tracks_skip_reserved_percussion_channel_even_after_wrapping() {
    let d = scratch::dir("literal-beat");
    let path = d.join("Notes.mid");
    let mut s = song();
    let id = Grid::read(&s.p, lights(&s.p)).unwrap().rows[0]
        .as_ref()
        .unwrap()
        .block;
    s.p.blocks.get_mut(&id).unwrap().notes_mut().unwrap()[0].key = 71;
    write_midi(&s.p, &path).unwrap();
    let events = inspect(&path);
    assert_eq!(events.len(), 18 + SOUNDS.len());
    assert!(events.iter().all(|e| e.0 != 9));
    assert!(events.iter().any(|e| e.1 == 71));
}

#[test]
fn alternate_drum_sounds_use_their_row_keys_in_kit_mode_only() {
    let d = scratch::dir("alternate-kit");
    let mut s = song();
    let group = lights(&s.p);
    let standard = d.join("standard.mid");
    write_drum_midi(&s.p, &standard).unwrap();
    for (from, to) in [
        ("room-snare", "wire-snare"),
        ("deep-kick", "punch-kick"),
        ("metal-hat", "pedal-hat"),
        ("pedal-hat", "loose-hat"),
        ("wire-snare", "live-snare"),
        ("punch-kick", "stage-kick"),
        ("brush-snare", "rim-click"),
    ] {
        s.apply(Command::Beat(Edit::Replace {
            group,
            from: from.into(),
            to: to.into(),
        }))
        .unwrap();
    }
    let alternate = d.join("alternate.mid");
    write_drum_midi(&s.p, &alternate).unwrap();
    assert_eq!(inspect(&standard), inspect(&alternate));
    let literal = d.join("literal.mid");
    write_midi(&s.p, &literal).unwrap();
    assert!(inspect(&literal).iter().all(|e| e.0 != 9));
}

#[test]
fn percussion_export_handles_a_mixed_track_tempo_and_a_trailing_blank_bar() {
    let d = scratch::dir("mapped-beat");
    let path = d.join("Grid.mid");
    let mut s = song();
    let id = Grid::read(&s.p, lights(&s.p)).unwrap().rows[0]
        .as_ref()
        .unwrap()
        .block;
    s.p.blocks.get_mut(&id).unwrap().notes_mut().unwrap()[0].key = 71;
    write_drum_midi(&s.p, &path).unwrap();
    let events = inspect(&path);
    let drums = events
        .iter()
        .filter(|e| e.0 == 9)
        .copied()
        .collect::<Vec<_>>();
    let expected = SOUNDS
        .iter()
        .enumerate()
        .map(|(i, v)| (9, v.1, 60 + i as u8, i as u64 * 240 + (i % 2) as u64 * 48))
        .collect::<Vec<_>>();
    assert_eq!(drums, expected);
    assert_eq!(events.len(), 18 + SOUNDS.len());
    let q = read_midi(&path).unwrap();
    assert_eq!(s.p.tempos, q.tempos);
    let g = Grid::read(&q, lights(&q)).unwrap();
    assert_eq!((g.bars, g.hits(), g.swing()), (2, 9, Some(60)));
    assert_eq!(SOUNDS.map(|s| s.1), [36, 35, 38, 39, 42, 82, 45, 40, 64]);
    assert_eq!(s.p.blocks[&id].notes_ref()[0].key, 71);
}
