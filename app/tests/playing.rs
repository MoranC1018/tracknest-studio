use std::{fs, sync::atomic::AtomicBool};
use tracknest::{
    commands::{Command, Session},
    formats::{self, Output},
    project::*,
    render::Renderer,
    storage,
};
#[path = "../src/scratch.rs"]
mod scratch;

fn song(preset: &str) -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let t = p.add_track(0, "Lead").unwrap();
    let b = p.add(Block::notes(
        "One",
        preset,
        BAR,
        vec![Note::new(57, 0, PPQ), Note::new(62, PPQ * 2, PPQ)],
    ));
    let c = p.place(t, b, 0).unwrap();
    (Session::from_project(p), c, b)
}

fn read(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut out = vec![[0.; 2]; 120000];
    r.fill(&mut out).unwrap();
    out
}

fn clip(s: &mut Session, id: Id, v: Playing) {
    let mut c = s.p.clip(id).unwrap().clone();
    c.playing = v;
    s.apply(Command::Adjust(c)).unwrap();
}

fn copy(s: &mut Session, id: Id, deep: bool, at: u64) -> Id {
    s.apply(Command::Copy { clip: id, deep, at }).unwrap()
}

#[test]
fn clip_overrides_specific_fields_and_reset_recovers_the_shared_sound() {
    let (mut s, c, b) = song("soft-keys");
    let dry = read(&s.p);
    let mut shared = s.p.blocks[&b].clone();
    let Kind::Notes { playing, notes, .. } = &mut shared.kind else {
        unreachable!()
    };
    playing.tone_db = Some(5);
    playing.attack_db = Some(4);
    notes[0].playing.attack_db = Some(-10);
    notes[0].playing.damp_db_s = Some(14);
    let shared_value = notes[0].playing.over(*playing);
    assert_eq!(shared_value.tone_db, Some(5));
    assert_eq!(shared_value.attack_db, Some(-10));
    s.apply(Command::Edit(shared)).unwrap();
    let before = read(&s.p);
    assert!(dry != before);
    let local = Playing {
        attack_db: Some(4),
        ..Playing::default()
    };
    clip(&mut s, c, local);
    let after = read(&s.p);
    assert!(before[..2500] != after[..2500]);
    assert!(before[60000..] == after[60000..]);
    assert_eq!(local.over(shared_value).damp_db_s, Some(14));
    clip(&mut s, c, Playing::default());
    assert!(before == read(&s.p));
    assert!(s.undo());
    assert!(after == read(&s.p));
    assert!(s.redo());
    assert!(before == read(&s.p));
}

#[test]
fn linked_placements_and_nested_deep_copies_preserve_the_right_values() {
    let (mut s, c, b) = song("hammer-piano");
    let start = Playing {
        cents: Some(-31),
        ..Playing::default()
    };
    clip(&mut s, c, start);
    let sibling = copy(&mut s, c, false, BAR);
    assert_eq!(s.p.clip(sibling).unwrap().playing, start);
    clip(&mut s, sibling, Playing::default());
    assert_eq!(s.p.clip(c).unwrap().playing, start);
    let group = s
        .apply(Command::Group {
            clips: vec![c, sibling],
            name: "Verse".into(),
        })
        .unwrap();
    let outer = s
        .apply(Command::Group {
            clips: vec![group],
            name: "Two bars".into(),
        })
        .unwrap();
    let linked = copy(&mut s, outer, false, 2 * BAR);
    let fork = copy(&mut s, outer, true, 4 * BAR);
    let mut edit = s.p.blocks[&b].clone();
    edit.notes_mut().unwrap()[1].playing.attack_db = Some(6);
    s.apply(Command::Edit(edit)).unwrap();
    let dir = scratch::dir("nested-playing");
    let path = dir.join("Nested.nest");
    storage::save(&s.p, &path).unwrap();
    let q = storage::open(&path).unwrap();
    let child = |id| {
        let outer = q.clip(id).unwrap().block;
        let inner = q.tracks_in(outer).unwrap()[0].clips[0].block;
        &q.tracks_in(inner).unwrap()[0].clips[0]
    };
    assert_eq!(child(outer), child(linked));
    assert_ne!(child(outer).block, child(fork).block);
    assert_eq!(child(fork).playing, start);
    assert_eq!(
        q.blocks[&child(linked).block].notes_ref()[1]
            .playing
            .attack_db,
        Some(6)
    );
    assert!(q.blocks[&child(fork).block].notes_ref()[1].playing.empty());
    assert!(read(&q) == read(&s.p));
}

#[test]
fn paired_strings_stay_playable_in_the_bin_and_on_a_track_after_an_upgrade() {
    let dir = scratch::dir("paired");
    let (mut s, _, b) = song("steel-strings");
    let old = dir.join("First.nest");
    storage::save(&s.p, &old).unwrap();
    let bytes = fs::read(&old).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN14");
    // Only opening an older document makes it an import source.
    s.p = storage::open(&old).unwrap();
    let dry = read(&s.p);
    let spare =
        s.p.add(Block::notes("Unused", "paired-strings", BAR, vec![]));
    assert_eq!(storage::required_version(&s.p), 20);
    s.p.blocks.remove(&spare);
    assert_eq!(storage::required_version(&s.p), 14);
    let Kind::Notes { preset, .. } = &mut s.p.blocks.get_mut(&b).unwrap().kind else {
        unreachable!()
    };
    *preset = "paired-strings".into();
    let struck = read(&s.p);
    assert!(struck != dry);
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(bytes, fs::read(&old).unwrap());
    let new = dir.join("Second.nest");
    storage::save(&s.p, &new).unwrap();
    let mut changed = fs::read(&new).unwrap();
    assert_eq!(&changed[..8], b"TRACKN20");
    assert!(read(&storage::open(&new).unwrap()) == struck);
    changed[..8].copy_from_slice(b"TRACKN19");
    let invalid = dir.join("Mislabeled.nest");
    fs::write(&invalid, changed).unwrap();
    assert!(storage::open(&invalid).is_err());
}

#[test]
fn struck_instruments_need_format_18_even_before_placement() {
    let root = scratch::dir("kit-format");
    for (name, prior) in [
        ("punch-kick", "deep-kick"),
        ("wire-snare", "room-snare"),
        ("pedal-hat", "metal-hat"),
    ] {
        let (mut s, c, b) = song(prior);
        clip(
            &mut s,
            c,
            Playing {
                cents: Some(42),
                ..Default::default()
            },
        );
        let old = root.join(format!("{prior}.nest"));
        storage::save(&s.p, &old).unwrap();
        let bytes = fs::read(&old).unwrap();
        assert_eq!(&bytes[..8], b"TRACKN17");
        let mut p = storage::open(&old).unwrap();
        let original = read(&p);
        let blank = p.add(Block::notes("Spare", name, BAR, vec![]));
        assert_eq!(storage::required_version(&p), 18);
        p.blocks.remove(&blank);
        assert_eq!(storage::required_version(&p), 17);
        let Kind::Notes { preset, .. } = &mut p.blocks.get_mut(&b).unwrap().kind else {
            unreachable!()
        };
        *preset = name.into();
        let sound = read(&p);
        assert!(sound != original);
        assert!(storage::save(&p, &old).is_err());
        assert_eq!(bytes, fs::read(&old).unwrap());
        let path = root.join(format!("{name}.nest"));
        storage::save(&p, &path).unwrap();
        let mut updated = fs::read(&path).unwrap();
        assert_eq!(&updated[..8], b"TRACKN18");
        assert!(sound == read(&storage::open(&path).unwrap()));
        updated[..8].copy_from_slice(b"TRACKN17");
        let mislabeled = root.join(format!("invalid-{name}.nest"));
        fs::write(&mislabeled, updated).unwrap();
        assert!(storage::open(&mislabeled).is_err());
    }
}

#[test]
fn portable_overrides_need_a_new_header_and_are_present_in_the_export() {
    let (s, c, _) = song("hammer-piano");
    let initial = read(&s.p);
    let out = scratch::dir("playing-export");
    let old = out.join("Original.nest");
    storage::save(&s.p, &old).unwrap();
    let baseline = fs::read(&old).unwrap();
    assert_eq!(&baseline[..8], b"TRACKN14");
    let mut s = Session::from_project(storage::open(&old).unwrap());
    clip(
        &mut s,
        c,
        Playing {
            attack_db: Some(6),
            tone_db: Some(10),
            damp_db_s: Some(10),
            cents: Some(32),
            ..Playing::default()
        },
    );
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(baseline, fs::read(&old).unwrap());
    let new = out.join("Played.nest");
    storage::save(&s.p, &new).unwrap();
    let mut bytes = fs::read(&new).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN17");
    bytes[..8].copy_from_slice(b"TRACKN16");
    let wrong = out.join("Wrong.nest");
    fs::write(&wrong, bytes).unwrap();
    assert!(storage::open(&wrong).is_err());
    let p = storage::open(&new).unwrap();
    let sound = read(&p);
    assert!(sound != initial);
    assert!(sound == read(&s.p));
    let exported = out.join("Played.wav");
    let stems = out.join("Stems");
    for (path, kind) in [(&exported, Output::Float), (&stems, Output::Stems)] {
        formats::export(&p, path, kind, 0, &AtomicBool::new(false)).unwrap();
    }
    for path in [
        exported,
        stems.join(format!("track-001-{}.wav", p.tracks[0].id)),
    ] {
        let v: Vec<f32> = hound::WavReader::open(path)
            .unwrap()
            .samples::<f32>()
            .map(|v| v.unwrap())
            .collect();
        assert!(v.as_slice() == sound.as_flattened());
    }
    clip(&mut s, c, Playing::default());
    assert_eq!(storage::required_version(&s.p), 14);
    assert!(read(&s.p) == initial);
}

#[test]
fn raising_a_legacy_hat_makes_it_brighter_without_losing_the_attack() {
    let (mut s, c, _) = song("classic-kit");
    let tilt = [-600, 0, 600].map(|cents| {
        clip(
            &mut s,
            c,
            Playing {
                cents: Some(cents),
                ..Playing::default()
            },
        );
        let x = read(&s.p);
        assert!(x[0][0] != 0.);
        x[..12000]
            .windows(2)
            .map(|v| (v[1][0] - v[0][0]).powi(2))
            .sum::<f32>()
            / x[..12000].iter().map(|v| v[0] * v[0]).sum::<f32>()
    });
    assert!(tilt[2] > tilt[1] && tilt[1] > tilt[0], "{tilt:?}");
}

#[test]
fn invalid_settings_cannot_commit_or_hide_on_audio() {
    let (mut s, c, b) = song("soft-keys");
    for v in [
        Playing {
            tone_db: Some(16),
            ..Playing::default()
        },
        Playing {
            attack_db: Some(-13),
            ..Playing::default()
        },
        Playing {
            damp_db_s: Some(-1),
            ..Playing::default()
        },
        Playing {
            octave_ring: Some(101),
            ..Playing::default()
        },
        Playing {
            cents: Some(601),
            ..Playing::default()
        },
    ] {
        let mut bad = s.p.clip(c).unwrap().clone();
        bad.playing = v;
        assert!(s.apply(Command::Adjust(bad)).is_err());
        let mut event = s.p.blocks[&b].clone();
        event.notes_mut().unwrap()[0].playing = v;
        assert!(s.apply(Command::Edit(event)).is_err());
        let mut shared = s.p.blocks[&b].clone();
        let Kind::Notes { playing, .. } = &mut shared.kind else {
            unreachable!()
        };
        *playing = v;
        assert!(s.apply(Command::Edit(shared)).is_err());
    }
    assert_eq!(s.rev, 0);
    let a =
        s.p.add_audio("Take", Asset::pcm(vec![[0.; 2]; 1000], RATE, 2).unwrap())
            .unwrap();
    s.apply(Command::Replace { clip: c, block: a }).unwrap();
    let mut bad = s.p.clip(c).unwrap().clone();
    bad.playing.cents = Some(12);
    assert!(s.apply(Command::Adjust(bad)).is_err());
}

#[test]
fn octave_ring_is_edited_per_note_and_clip_and_guarded_across_versions() {
    let (s, c, b) = song("bright-upright");
    let dry = read(&s.p);
    let out = scratch::dir("octaves");
    let old = out.join("Old.nest");
    storage::save(&s.p, &old).unwrap();
    let bytes = fs::read(&old).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN21");
    let mut s = Session::from_project(storage::open(&old).unwrap());
    let mut block = s.p.blocks[&b].clone();
    let Kind::Notes { playing, notes, .. } = &mut block.kind else {
        unreachable!()
    };
    playing.octave_ring = Some(95);
    notes[0].playing.octave_ring = Some(0);
    s.apply(Command::Edit(block)).unwrap();
    let n = read(&s.p);
    assert!(n[..48000] == dry[..48000] && n[48000..] != dry[48000..]);
    assert_eq!(storage::required_version(&s.p), 23);
    clip(
        &mut s,
        c,
        Playing {
            octave_ring: Some(100),
            ..Default::default()
        },
    );
    let changed = read(&s.p);
    assert!(changed[..48000] != dry[..48000]);
    assert!(s.undo() && read(&s.p) == n);
    assert!(s.redo() && read(&s.p) == changed);
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(fs::read(&old).unwrap(), bytes);
    let new = out.join("New.nest");
    storage::save(&s.p, &new).unwrap();
    let restored = storage::open(&new).unwrap();
    assert!(read(&restored) == changed);
    assert_eq!(restored.clip(c).unwrap().playing.octave_ring, Some(100));
    assert_eq!(
        restored.blocks[&b].notes_ref()[0].playing.octave_ring,
        Some(0)
    );
    let mut file = fs::read(&new).unwrap();
    assert_eq!(&file[..8], b"TRACKN23");
    file[..8].copy_from_slice(b"TRACKN22");
    let mis = out.join("Wrong.nest");
    fs::write(&mis, file).unwrap();
    assert!(storage::open(&mis).is_err());
    let wav = out.join("Piano.wav");
    formats::export(&restored, &wav, Output::Float, 0, &AtomicBool::new(false)).unwrap();
    let actual = hound::WavReader::open(&wav)
        .unwrap()
        .samples::<f32>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert!(actual.as_slice() == &changed.as_flattened()[..actual.len()]);
    let mut clean = storage::open(&old).unwrap();
    clean.tracks[0].clips[0].playing.octave_ring = Some(0);
    assert_eq!(storage::required_version(&clean), 23);
    assert!(read(&clean) == dry);
    clean.tracks[0].clips[0].playing = Playing::default();
    let mut spare = Block::notes("Unused", "bright-upright", BAR, vec![Note::new(60, 0, PPQ)]);
    spare.notes_mut().unwrap()[0].playing.octave_ring = Some(100);
    clean.add(spare);
    assert_eq!(storage::required_version(&clean), 23);
}

#[test]
fn dormant_ring_in_a_nested_clip_survives_copy_and_reset() {
    let (mut s, c, _) = song("hammer-piano");
    for invalid in [-1, 101] {
        let mut bad = s.p.clip(c).unwrap().clone();
        bad.playing.octave_ring = Some(invalid);
        assert!(s.apply(Command::Adjust(bad)).is_err());
    }
    let dry = read(&s.p);
    let value = Playing {
        octave_ring: Some(79),
        ..Playing::default()
    };
    clip(&mut s, c, value);
    assert!(dry == read(&s.p));
    let group = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Keys".into(),
        })
        .unwrap();
    assert_eq!(storage::required_version(&s.p), 23);
    let linked = copy(&mut s, group, false, BAR);
    let fork = copy(&mut s, group, true, 2 * BAR);
    let nested = |p: &Project, id| p.tracks_in(p.clip(id).unwrap().block).unwrap()[0].clips[0].id;
    let inner = nested(&s.p, group);
    assert_eq!(nested(&s.p, linked), inner);
    let other = nested(&s.p, fork);
    assert_ne!(inner, other);
    clip(&mut s, inner, Playing::default());
    let folder = scratch::dir("nested-ring");
    let f = folder.join("Nested.nest");
    storage::save(&s.p, &f).unwrap();
    let p = storage::open(&f).unwrap();
    assert!(p.clip(nested(&p, linked)).unwrap().playing.empty());
    assert_eq!(p.clip(nested(&p, fork)).unwrap().playing, value);
    assert_eq!(storage::required_version(&p), 23);
    clip(&mut s, other, Playing::default());
    assert!(storage::required_version(&s.p) < 23);
}

#[test]
fn drum_body_preserves_note_priority_in_a_versioned_save_and_float_export() {
    let (s, c, b) = song("live-snare");
    let out = scratch::dir("drum-body");
    let old = out.join("Dry.nest");
    storage::save(&s.p, &old).unwrap();
    let old_bytes = fs::read(&old).unwrap();
    assert_eq!(&old_bytes[..8], b"TRACKN22");
    let mut s = Session::from_project(storage::open(&old).unwrap());
    let dry = read(&s.p);
    let mut drum = s.p.blocks[&b].clone();
    let Kind::Notes { playing, notes, .. } = &mut drum.kind else {
        unreachable!()
    };
    playing.drum_body = Some(82);
    notes[0].playing.drum_body = Some(0);
    s.apply(Command::Edit(drum)).unwrap();
    let one = read(&s.p);
    assert!(one[..48000] == dry[..48000] && one[48000..] != dry[48000..]);
    assert_eq!(storage::required_version(&s.p), 24);
    for invalid in [-1, 101] {
        let mut bad = s.p.clip(c).unwrap().clone();
        bad.playing.drum_body = Some(invalid);
        assert!(s.apply(Command::Adjust(bad)).is_err());
    }
    clip(
        &mut s,
        c,
        Playing {
            drum_body: Some(100),
            ..Default::default()
        },
    );
    let two = read(&s.p);
    assert!(one[..48000] != two[..48000]);
    assert!(s.undo() && read(&s.p) == one);
    assert!(s.redo() && read(&s.p) == two);
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(fs::read(&old).unwrap(), old_bytes);
    let new = out.join("Live.nest");
    storage::save(&s.p, &new).unwrap();
    let restored = storage::open(&new).unwrap();
    assert!(read(&restored) == two);
    assert_eq!(
        restored.blocks[&b].notes_ref()[0].playing.drum_body,
        Some(0)
    );
    let mut bytes = fs::read(&new).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN24");
    bytes[..8].copy_from_slice(b"TRACKN23");
    let wrong = out.join("Older.nest");
    fs::write(&wrong, bytes).unwrap();
    assert!(storage::open(&wrong).is_err());
    let wav = out.join("Drum.wav");
    formats::export(&restored, &wav, Output::Float, 0, &AtomicBool::new(false)).unwrap();
    let actual = hound::WavReader::open(&wav)
        .unwrap()
        .samples::<f32>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert!(actual.as_slice() == &two.as_flattened()[..actual.len()]);
}

#[test]
fn drum_body_keeps_inactive_and_zero_overrides_in_nested_copies() {
    let (mut s, c, b) = song("bright-upright");
    let original = read(&s.p);
    let local = Playing {
        drum_body: Some(95),
        ..Default::default()
    };
    clip(&mut s, c, local);
    assert!(read(&s.p) == original);
    let group = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Parts".into(),
        })
        .unwrap();
    let linked = copy(&mut s, group, false, BAR);
    let fork = copy(&mut s, group, true, BAR * 2);
    let first = |p: &Project, id| p.tracks_in(p.clip(id).unwrap().block).unwrap()[0].clips[0].id;
    let inner = first(&s.p, group);
    clip(&mut s, inner, Playing::default());
    let folder = scratch::dir("nested-body");
    let out = folder.join("Copy.nest");
    storage::save(&s.p, &out).unwrap();
    let p = storage::open(&out).unwrap();
    assert_eq!(storage::required_version(&p), 24);
    assert!(p.clip(first(&p, linked)).unwrap().playing.empty());
    assert_eq!(p.clip(first(&p, fork)).unwrap().playing, local);
    let (mut s, _, _) = song("bright-upright");
    let mut spare = p.blocks[&b].clone();
    spare.notes_mut().unwrap()[0].playing.drum_body = Some(0);
    s.p.add(spare);
    assert_eq!(storage::required_version(&s.p), 24);
}

#[test]
fn bass_contact_round_trips_on_a_slide_without_changing_the_old_session() {
    let (mut s, c, b) = song("picked-bass");
    let mut part = s.p.blocks[&b].clone();
    {
        let notes = part.notes_mut().unwrap();
        notes[0].key = 33;
        notes[0].len = PPQ * 2;
        notes[1].key = 36;
    }
    s.apply(Command::Edit(part)).unwrap();
    let out = scratch::dir("bass-contact");
    let old = out.join("Neutral.nest");
    storage::save(&s.p, &old).unwrap();
    let bytes = fs::read(&old).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN22");
    let mut s = Session::from_project(storage::open(&old).unwrap());
    let dry = read(&s.p);
    let mut part = s.p.blocks[&b].clone();
    let Kind::Notes { playing, notes, .. } = &mut part.kind else {
        unreachable!()
    };
    playing.string_contact = Some(90);
    notes[0].playing.string_contact = Some(0);
    s.apply(Command::Edit(part)).unwrap();
    let joined = read(&s.p);
    assert!(dry[..48000] == joined[..48000] && dry[48000..] != joined[48000..]);
    for amount in [-1, 101] {
        let mut bad = s.p.clip(c).unwrap().clone();
        bad.playing.string_contact = Some(amount);
        assert!(s.apply(Command::Adjust(bad)).is_err());
    }
    clip(
        &mut s,
        c,
        Playing {
            string_contact: Some(100),
            ..Default::default()
        },
    );
    let wet = read(&s.p);
    assert!(wet[..48000] != joined[..48000]);
    assert!(s.undo() && read(&s.p) == joined);
    assert!(s.redo() && read(&s.p) == wet);
    assert_eq!(storage::required_version(&s.p), 25);
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(fs::read(&old).unwrap(), bytes);
    let new = out.join("Playing.nest");
    storage::save(&s.p, &new).unwrap();
    let restored = storage::open(&new).unwrap();
    assert!(read(&restored) == wet);
    let part = tracknest::device::rehearse_window(&restored, 48753..67364, RATE, 473).unwrap();
    assert!(part == wet[48753..67364]);
    assert_eq!(
        restored.blocks[&b].notes_ref()[0].playing.string_contact,
        Some(0)
    );
    let mut data = fs::read(&new).unwrap();
    assert_eq!(&data[..8], b"TRACKN25");
    data[..8].copy_from_slice(b"TRACKN24");
    let wrong = out.join("Mislabeled.nest");
    fs::write(&wrong, data).unwrap();
    assert!(storage::open(&wrong).is_err());
    let wav = out.join("Bass.wav");
    formats::export(&restored, &wav, Output::Float, 0, &AtomicBool::new(false)).unwrap();
    let actual = hound::WavReader::open(&wav)
        .unwrap()
        .samples::<f32>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert!(actual.as_slice() == &wet.as_flattened()[..actual.len()]);
}

#[test]
fn inactive_contact_is_preserved_in_a_nested_fork_without_revoicing_it() {
    let (mut s, c, _) = song("bright-upright");
    let dry = read(&s.p);
    let value = Playing {
        string_contact: Some(62),
        ..Default::default()
    };
    clip(&mut s, c, value);
    assert!(read(&s.p) == dry);
    let group = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Section".into(),
        })
        .unwrap();
    let linked = copy(&mut s, group, false, BAR);
    let fork = copy(&mut s, group, true, 2 * BAR);
    let nested = |p: &Project, id| p.tracks_in(p.clip(id).unwrap().block).unwrap()[0].clips[0].id;
    let target = nested(&s.p, linked);
    let other = nested(&s.p, fork);
    assert_ne!(target, other);
    clip(&mut s, target, Playing::default());
    let folder = scratch::dir("optional-fret");
    let file = folder.join("Parts.nest");
    storage::save(&s.p, &file).unwrap();
    let saved = storage::open(&file).unwrap();
    assert!(saved.clip(nested(&saved, group)).unwrap().playing.empty());
    assert_eq!(saved.clip(nested(&saved, fork)).unwrap().playing, value);
    assert_eq!(storage::required_version(&saved), 25);
    clip(&mut s, other, Playing::default());
    assert!(storage::required_version(&s.p) < 25);
    let mut spare = Block::notes("Outtake", "picked-bass", BAR, vec![Note::new(33, 0, PPQ)]);
    spare.notes_mut().unwrap()[0].playing.string_contact = Some(0);
    s.p.add(spare);
    assert_eq!(storage::required_version(&s.p), 25);
}

#[test]
fn note_touch_does_not_step_the_level_of_an_already_sounding_string() {
    let strong = Playing {
        attack_db: Some(8),
        tone_db: Some(10),
        ..Default::default()
    };
    let damped = Playing {
        damp_db_s: Some(26),
        tone_db: Some(-9),
        ..Default::default()
    };
    let dry = Playing::default();
    for (leaving, arriving) in [(dry, strong), (damped, dry), (damped, strong)] {
        let (mut s, _, b) = song("picked-bass");
        let mut part = s.p.blocks[&b].clone();
        let Kind::Notes { notes, playing, .. } = &mut part.kind else {
            unreachable!()
        };
        playing.string_contact = Some(95);
        let join = PPQ + 47;
        notes[0].key = 31;
        notes[0].len = join;
        notes[0].playing = leaving;
        notes[1].key = 34;
        notes[1].at = join;
        notes[1].playing = arriving;
        s.apply(Command::Edit(part.clone())).unwrap();
        let audio = read(&s.p);
        let at = s.p.frame(join) as usize;
        let delta = (audio[at][0] - audio[at - 1][0]).abs();
        assert!(
            delta < 0.012,
            "unexpected level step {delta} at a held fret"
        );
        let preview =
            tracknest::device::rehearse_window(&s.p, at as u64 + 37..at as u64 + 710, RATE, 137)
                .unwrap();
        assert_eq!(preview, audio[at + 37..at + 710]);

        // Changing touch belongs to the arrival. No pre-echo or edits
        // to the first note, and no leakage after the transition.
        part.notes_mut().unwrap()[1].playing = dry;
        s.apply(Command::Edit(part.clone())).unwrap();
        let plain_end = read(&s.p);
        assert!(plain_end[..at] == audio[..at]);
        if arriving != dry {
            assert!(plain_end[at + 500..at + 2300] != audio[at + 500..at + 2300]);
        }
        part.notes_mut().unwrap()[0].playing = dry;
        s.apply(Command::Edit(part)).unwrap();
        assert!(plain_end[at + 500..] == read(&s.p)[at + 500..]);
    }
}
