//! Work in progress is inert until the musician chooses a performance.
use crate::project::*;
use crate::{commands::*, comp::Comp, render::Renderer};
use serde_json::{json, Value};

fn example() -> (Session, Comp) {
    let mut p = Project::new();
    let mut takes = Vec::new();
    for (i, hz) in [220., 330., 293.66].iter().enumerate() {
        let data = (0..48000)
            .map(|k| (std::f32::consts::TAU * k as f32 * hz / 48000.).sin() * 0.12)
            .collect();
        let block = p
            .add_audio(
                format!("Voice {}", i + 1),
                Asset::mono(data, 48000).unwrap(),
            )
            .unwrap();
        let track = p.add_track(0, "Singer").unwrap();
        takes.push(p.place(track, block, 0).unwrap());
    }
    let mut s = Session::from_project(p);
    s.apply(Command::Name("In progress".into())).unwrap();
    let mut choice = Comp::new(takes);
    choice.choose(choice.takes[1], 4107, 11331).unwrap();
    choice.choose(choice.takes[2], 28291, 35022).unwrap();
    choice.fade = 161;
    choice.deep = false;
    choice.mute_originals = false;
    choice.check(&s.p).unwrap();
    (s, choice)
}
fn sound(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::isolated(p, 0).unwrap();
    (0..r.end).map(|_| r.next_frame().unwrap()).collect()
}
fn command(value: Value) -> Command {
    serde_json::from_value(json!({"CompDraft":value})).expect("expected a checked comp draft edit")
}
fn add(name: &str, a: &Comp) -> Command {
    command(json!({"Add":{"name":name,"action":a}}))
}
fn update(id: Id, name: &str, a: &Comp) -> Command {
    command(json!({"Update":{"id":id,"name":name,"action":a}}))
}
fn remove(id: Id) -> Command {
    command(json!({"Remove":id}))
}

#[test]
fn a_named_draft_requires_edit_grant_and_never_auditions_mutes_or_clones_a_take() {
    let (mut s, act) = example();
    let before = s.p.clone();
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 288,
        command: add("Last word", &act),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    assert_eq!(before.next, s.p.next);
    let id = s.dispatch(&req, Grant::Edit).unwrap();
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.p.next, before.next + 1);
    assert_eq!(s.p.blocks, before.blocks);
    assert_eq!(s.p.tracks, before.tracks);
    assert_eq!(s.p.media.len(), 3);
    assert_eq!(sound(&s.p), sound(&before));
    assert!(s.undo());
    assert_eq!(s.p.comp_drafts().len(), 0);
    assert!(s.redo());
    assert_eq!(s.p.resume_comp(id).unwrap(), act);
}
#[test]
fn a_fork_update_and_removal_are_independent_and_reversible() {
    let (mut s, a) = example();
    let one = s.apply(add("Verse", &a)).unwrap();
    let mut b = a.clone();
    b.deep = true;
    b.mute_originals = true;
    b.fade = 0;
    b.choose(b.takes[2], 6101, 10551).unwrap();
    let two = s.apply(add("Verse alternative", &b)).unwrap();
    assert_ne!(one, two);
    assert_eq!(s.p.resume_comp(one).unwrap(), a);
    assert_eq!(s.p.resume_comp(two).unwrap(), b);
    let mut c = b.clone();
    c.fade = 50;
    assert_eq!(s.apply(update(two, "Short blend", &c)).unwrap(), two);
    assert!(s.undo());
    assert_eq!(s.p.resume_comp(two).unwrap(), b);
    assert!(s.redo());
    s.apply(remove(two)).unwrap();
    assert!(s.p.resume_comp(two).is_err());
    assert!(!s.p.comp_drafts().is_empty());
    assert!(s.undo());
    assert_eq!(s.p.resume_comp(two).unwrap(), c);
    let made = s.apply(Command::Comp(c.clone())).unwrap();
    assert_eq!(s.p.track(made).unwrap().clips.len(), 7);
    assert!(s.p.tracks[0].clips[0].mute);
    assert_eq!(s.p.resume_comp(one).unwrap(), a);
    assert_eq!(s.p.resume_comp(two).unwrap(), c);
    assert!(s.undo() && !s.p.tracks[0].clips[0].mute);
}
#[test]
fn invalid_or_ambiguous_draft_edits_roll_back_the_whole_batch() {
    let (mut s, a) = example();
    let one = s.apply(add("Verse", &a)).unwrap();
    let count = s.rev;
    let before = serde_json::to_vec(&s.p).unwrap();
    let mut broken = a.clone();
    broken.picks[0].to = 49000;
    for cmd in [
        add("  ", &a),
        add("new\nline", &a),
        add("verse", &a),
        add("wrong", &broken),
        update(one, "Verse", &a),
        remove(0),
        Command::Batch(vec![remove(one), add("wrong", &broken)]),
    ] {
        assert!(s.apply(cmd).is_err());
        assert_eq!(s.rev, count);
        assert_eq!(serde_json::to_vec(&s.p).unwrap(), before);
    }
}
#[test]
fn a_moved_trimmed_deleted_replaced_or_nested_take_cannot_supply_a_different_phrase() {
    let (mut s, a) = example();
    let id = s.apply(add("Answer", &a)).unwrap();
    let c = a.takes[1];
    let owner = s.p.owner(c).unwrap().id;
    let alt = s.p.clip(a.takes[0]).unwrap().block;
    let mut trimmed = s.p.clip(c).unwrap().clone();
    trimmed.span = Some(46000);
    for edit in [
        Command::Move {
            clip: c,
            track: owner,
            at: PPQ / 2,
        },
        Command::Adjust(trimmed),
        Command::Replace {
            clip: c,
            block: alt,
        },
        Command::Delete(c),
        Command::RemoveTrack(owner),
        Command::Group {
            clips: a.takes.clone(),
            name: "Section".into(),
        },
    ] {
        s.apply(edit).unwrap();
        assert!(s.p.resume_comp(id).is_err());
        s.p.validate().unwrap();
        assert!(s.undo());
        assert_eq!(s.p.resume_comp(id).unwrap(), a);
    }
}
#[test]
fn spurious_ids_bad_ranges_and_hostile_lengths_cannot_be_loaded() {
    let (mut s, a) = example();
    let id = s.apply(add("Verse", &a)).unwrap();
    let data = serde_json::to_value(&s.p).unwrap();
    for (pointer, value) in [
        ("/comp_drafts/0/id", json!(a.takes[0])),
        ("/comp_drafts/0/name", json!(" ")),
        ("/comp_drafts/0/action/takes/0", json!(id)),
        ("/comp_drafts/0/action/picks/0/from", json!(50000)),
        ("/comp_drafts/0/action/picks/1/from", json!(4500)),
        ("/comp_drafts/0/action/picks/0/clip", json!(a.takes[0])),
        ("/comp_drafts/0/action/fade", json!(25000)),
        ("/comp_drafts/0/anchors/0/frame", json!(u64::MAX)),
        ("/comp_drafts/0/anchors/1/length", json!(u64::MAX)),
        ("/comp_drafts/0/anchors/0/source", json!("some file")),
        ("/comp_drafts/0/anchors/1/clip", json!(a.takes[0])),
        ("/comp_drafts/0/anchors/0/rate", json!(0)),
        ("/comp_drafts/0/anchors/1/offset", json!(48000)),
        ("/comp_drafts/0/anchors/0/from", json!(60000)),
        ("/comp_drafts/0/anchors/1/speed", json!(0)),
        ("/comp_drafts/0/anchors/0/stretch", json!(u64::MAX)),
        ("/comp_drafts/0/anchors", json!([])),
        ("/comp_drafts/0/action/picks", json!(vec![a.picks[0]; 1025])),
    ] {
        let mut changed = data.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let p: Project = serde_json::from_value(changed).unwrap();
        assert!(p.validate().is_err(), "Accepted {pointer}");
    }
}
#[test]
fn changing_tone_or_tempo_does_not_forget_the_chosen_syllables() {
    let (mut s, a) = example();
    let original = a.takes[2];
    let mut c = s.p.clip(original).unwrap().clone();
    let id = s.apply(add("Lift", &a)).unwrap();
    c.mute = true;
    c.gain = -7.;
    c.pan = 0.2;
    s.apply(Command::Adjust(c)).unwrap();
    s.apply(Command::Tempo { at: 0, bpm: 82000 }).unwrap();
    assert_eq!(s.p.resume_comp(id).unwrap(), a);
    s.apply(Command::AudioStart {
        clip: original,
        frame: 1,
    })
    .unwrap();
    assert!(s.p.resume_comp(id).is_err());
    assert!(s.apply(update(id, "Changed", &a)).is_err());
    assert!(s.undo());
    assert_eq!(s.p.resume_comp(id).unwrap(), a);
}

#[test]
fn the_song_can_hold_sixty_four_independent_saved_choices() {
    let (mut s, a) = example();
    let mut first = 0;
    for i in 0..64 {
        let id = s.apply(add(&format!("Option {i}"), &a)).unwrap();
        if i == 0 {
            first = id
        }
    }
    assert!(s.apply(add("Too many", &a)).is_err());
    assert_eq!(s.p.comp_drafts().len(), 64);
    assert_eq!(s.apply(update(first, "Main", &a)).unwrap(), first);
    s.apply(remove(first)).unwrap();
    let newest = s.apply(add("New", &a)).unwrap();
    assert_ne!(first, newest);
    assert_eq!(s.p.comp_drafts().len(), 64);
}

#[test]
fn project_move_autosave_and_original_media_survive_a_kept_choice() {
    use crate::{scratch, storage};
    use std::fs;
    let dir = scratch::dir("comp-draft-recovery");
    let old = dir.join("Before.nest");
    let (mut s, a) = example();
    storage::save(&s.p, &old).unwrap();
    let original = fs::read(&old).unwrap();
    assert_eq!(&original[..8], b"TRACKN02");
    let id = s.apply(add("Voix été", &a)).unwrap();
    storage::save(&s.p, &old).unwrap();
    let bytes = fs::read(&old).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN13");
    assert!(bytes.len() < original.len() + 4096);
    assert_eq!(fs::read(storage::backup_path(&old)).unwrap(), original);
    let folder = dir.join("Another folder");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("Performance.nest");
    fs::copy(&old, &path).unwrap();
    let mut s = Session::from_project(storage::open(&path).unwrap());
    assert_eq!(s.p.resume_comp(id).unwrap(), a);
    assert_eq!(s.p.comp_draft(id).unwrap().name, "Voix été");
    let sources = |p: &Project| {
        p.media
            .iter()
            .map(|(hash, src)| {
                assert_eq!(src.hash().unwrap(), *hash);
                hash.clone()
            })
            .collect::<Vec<_>>()
    };
    let prior = sources(&s.p);
    let mut b = a.clone();
    b.fade = 820;
    s.apply(update(id, "Long blend", &b)).unwrap();
    let recovery = storage::autosave_path(&path);
    storage::save(&s.p, &recovery).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let recovered = storage::open(&recovery).unwrap();
    assert_eq!(recovered.resume_comp(id).unwrap(), b);
    assert_eq!(sources(&recovered), prior);
    s.apply(remove(id)).unwrap();
    let plain = dir.join("Without.nest");
    storage::save(&s.p, &plain).unwrap();
    assert_eq!(&fs::read(&plain).unwrap()[..8], b"TRACKN02");
    assert_eq!(sources(&storage::open(&plain).unwrap()), prior);
    assert_eq!(fs::read(&old).unwrap(), bytes);
    assert!(s.undo());
    assert_eq!(s.p.resume_comp(id).unwrap(), b);
}

#[test]
fn an_older_header_or_offline_recording_cannot_silently_discard_a_draft() {
    use crate::{scratch, storage};
    use std::fs;
    let dir = scratch::dir("comp-draft-failures");
    let path = dir.join("Vocal.nest");
    let (mut s, a) = example();
    let id = s.apply(add("Version 1", &a)).unwrap();
    storage::save(&s.p, &path).unwrap();
    let bytes = fs::read(&path).unwrap();
    for head in [b"TRACKN14", b"TRACKN15"] {
        let mut compatible = bytes.clone();
        compatible[..8].copy_from_slice(head);
        let copy = dir.join(format!("Compatible-{}.nest", String::from_utf8_lossy(head)));
        fs::write(&copy, &compatible).unwrap();
        let loaded = storage::open(&copy).unwrap();
        assert_eq!(loaded.comp_drafts().len(), 1);
        assert!(loaded.resume_comp(id).is_ok());
        assert_eq!(fs::read(copy).unwrap(), compatible);
    }
    for head in [b"TRACKN02", b"TRACKN12", b"TRACKN99", b"LOOPRM02"] {
        let mut changed = bytes.clone();
        changed[..8].copy_from_slice(head);
        let suspect = dir.join(format!("Suspect-{}.nest", String::from_utf8_lossy(head)));
        fs::write(&suspect, &changed).unwrap();
        assert!(storage::open(&suspect).is_err());
        assert_eq!(fs::read(suspect).unwrap(), changed);
    }
    let short = dir.join("Incomplete.nest");
    fs::write(&short, &bytes[..bytes.len() - 20]).unwrap();
    let p = storage::open(&short).unwrap();
    assert_eq!(p.offline_count(), 1);
    assert_eq!(p.comp_drafts().len(), 1);
    assert!(p
        .resume_comp(id)
        .unwrap_err()
        .to_lowercase()
        .contains("offline"));
    assert!(storage::save(&p, &path).is_err());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn keep_stale_choices_without_rebinding_them_to_other_audio() {
    use crate::{scratch, storage};
    let dir = scratch::dir("comp-draft-stale");
    let path = dir.join("Missing take.nest");
    let (mut s, a) = example();
    let id = s.apply(add("Lift", &a)).unwrap();
    let old = a.takes[2];
    let c = s.p.clip(old).unwrap().clone();
    let owner = s.p.owner(old).unwrap().id;
    s.apply(Command::Delete(old)).unwrap();
    let replacement = s
        .apply(Command::Place {
            track: owner,
            block: c.block,
            at: c.at,
        })
        .unwrap();
    assert_ne!(replacement, old);
    storage::save(&s.p, &path).unwrap();
    let mut restored = Session::from_project(storage::open(&path).unwrap());
    assert_eq!(restored.p.comp_draft(id).unwrap().action, a);
    assert!(restored.p.resume_comp(id).is_err());
    restored.apply(remove(id)).unwrap();
    assert!(restored.p.comp_drafts().is_empty());
    assert!(restored.p.clip(replacement).is_some());
    assert!(restored.undo());
    assert_eq!(restored.p.comp_draft(id).unwrap().action, a);
}

#[test]
fn batch_keeps_the_same_dry_anchor_as_separate_move_tempo_and_comp_edits() {
    for retain in [true, false] {
        let (mut combined, action) = example();
        let mut separate = Session::from_project(combined.p.clone());
        let clip = action.takes[1];
        let edits = vec![
            Command::Move {
                clip,
                track: combined.p.owner(clip).unwrap().id,
                at: 96,
            },
            Command::Tempo { at: 0, bpm: 200000 },
            if retain {
                add("Take", &action)
            } else {
                Command::Comp(action.clone())
            },
        ];
        for edit in edits.clone() {
            separate.apply(edit).unwrap();
        }
        let id = combined.apply(Command::Batch(edits)).unwrap();
        assert_eq!(combined.p.start(combined.p.clip(clip).unwrap()), 3000);
        assert_eq!(combined.p.tracks, separate.p.tracks);
        if retain {
            assert_eq!(combined.p.resume_comp(id).unwrap(), action);
        }
        assert!(combined.undo());
        assert_eq!(combined.p.start(combined.p.clip(clip).unwrap()), 0);
        assert!(combined.p.comp_drafts().is_empty());
    }
}

#[test]
fn a_fully_populated_draft_fits_its_storage_allowance() {
    let (mut s, mut a) = example();
    a.picks.clear();
    a.fade = 0;
    for k in 0..1024 {
        a.choose(a.takes[1 + k % 2], k as u64 * 40, k as u64 * 40 + 31)
            .unwrap();
    }
    let count = serde_json::to_vec(&s.p).unwrap().len();
    let id = s.apply(add(&"\"".repeat(256), &a)).unwrap();
    let bound = s.p.comp_draft(id).unwrap().maximum_bytes();
    assert!(serde_json::to_vec(&s.p).unwrap().len() - count <= bound);
    assert!(s.apply(add(&"a".repeat(257), &a)).is_err());
}

#[test]
fn a_plain_batch_honors_the_order_of_vocal_moves_and_tempo_changes() {
    for tempo_first in [false, true] {
        let (mut s, a) = example();
        let c = a.takes[2];
        let mut edits = vec![
            Command::Move {
                clip: c,
                track: s.p.owner(c).unwrap().id,
                at: 96,
            },
            Command::Tempo { at: 0, bpm: 200000 },
        ];
        if tempo_first {
            edits.reverse();
        }
        s.apply(Command::Batch(edits)).unwrap();
        assert_eq!(
            s.p.start(s.p.clip(c).unwrap()),
            if tempo_first { 1440 } else { 3000 }
        );
        assert!(s.undo());
        assert_eq!(s.p.start(s.p.clip(c).unwrap()), 0);
    }
}
