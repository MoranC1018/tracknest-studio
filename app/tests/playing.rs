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
