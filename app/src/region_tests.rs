//! Named passages are inert project data. Rehearsal and punch-in remain opt-in.
use crate::{commands::*, project::*, scratch, storage};
use serde_json::{json, Value};
use std::fs;

fn make() -> Session {
    let mut p = Project::new();
    let melody = p.add(Block::notes(
        "Guide",
        "soft-keys",
        4 * BAR,
        vec![Note::new(64, 0, PPQ)],
    ));
    let track = p.add_track(0, "Keys").unwrap();
    p.place(track, melody, 0).unwrap();
    Session::from_project(p)
}
fn command(change: Value) -> Command {
    serde_json::from_value(json!({"Region":change})).expect("expected a named song range")
}
fn beats(start: u64, end: u64) -> Value {
    json!({"Beats":{"start":start,"end":end}})
}
fn time(start: u64, end: u64) -> Value {
    json!({"Time":{"start":start,"end":end}})
}
fn add(name: &str, span: Value) -> Command {
    command(json!({"Add":{"name":name,"span":span}}))
}
fn change(id: Id, name: &str, span: Value) -> Command {
    command(json!({"Update":{"id":id,"name":name,"span":span}}))
}
fn remove(id: Id) -> Command {
    command(json!({"Remove":id}))
}
fn regions(p: &Project) -> Value {
    serde_json::to_value(p).unwrap()["regions"].clone()
}

#[test]
fn a_repeatable_request_needs_the_edit_grant_and_can_be_undone() {
    let mut s = make();
    let before = s.p.next;
    let mut req = Request {
        version: 1,
        project: s.p.id,
        revision: 0,
        request: 51,
        command: add("Second voice", beats(BAR, 2 * BAR)),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    assert_eq!(s.p.next, before);
    let id = s.dispatch(&req, Grant::Edit).unwrap();
    assert_eq!(id, before);
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.rev, 1);
    req.command = remove(id);
    assert!(s.dispatch(&req, Grant::Edit).is_err());
    req.request += 1;
    assert!(s.dispatch(&req, Grant::Edit).is_err());
    let keep = regions(&s.p);
    assert_eq!(
        keep,
        json!([{"id":id,"name":"Second voice","span":beats(BAR,2*BAR)}])
    );
    assert_eq!(
        s.apply(change(id, "Early breath", time(8001, 91235)))
            .unwrap(),
        id
    );
    assert_eq!(regions(&s.p)[0]["span"], time(8001, 91235));
    assert!(s.undo());
    assert_eq!(regions(&s.p), keep);
    assert!(s.redo());
    s.apply(remove(id)).unwrap();
    assert_eq!(regions(&s.p), Value::Null);
    assert!(s.undo());
    assert_eq!(regions(&s.p)[0]["id"], id);
    assert!(s.undo() && s.undo());
    assert!(!s.dirty());
    assert!(s.apply(add("Different", time(100, 101))).unwrap() > id);
}

#[test]
fn invalid_endpoints_names_and_missing_targets_cannot_change_a_project() {
    let mut s = make();
    let before = serde_json::to_value(&s.p).unwrap();
    for edit in [
        add("", beats(0, BAR)),
        add("   ", beats(0, BAR)),
        add("two\nlines", beats(0, BAR)),
        add(&"x".repeat(513), beats(0, BAR)),
        add("Zero", time(1, 1)),
        add("Backwards", beats(8, 7)),
        add("Outside", beats(0, 4 * BAR + 1)),
        add("Long", time(0, 480001)),
        add("Overflow", time(0, u64::MAX)),
        add("Bad", beats(0, u64::MAX)),
        remove(0),
        remove(11111),
        change(2, "Track", time(25, 64)),
        Command::Batch(vec![add("Intro", beats(0, BAR)), remove(11111)]),
    ] {
        assert!(s.apply(edit).is_err());
        assert_eq!(s.rev, 0);
        assert_eq!(serde_json::to_value(&s.p).unwrap(), before);
    }
}
#[test]
fn naming_a_range_is_versioned_and_recovery_keeps_the_prior_edit() {
    let dir = scratch::dir("regions");
    let path = dir.join("Line.nest");
    let mut s = make();
    storage::save(&s.p, &path).unwrap();
    let original = fs::read(&path).unwrap();
    assert_eq!(&original[..8], b"TRACKN02");
    let id = s.apply(add("Vérse 1", beats(BAR, 2 * BAR))).unwrap();
    storage::save(&s.p, &path).unwrap();
    let new = fs::read(&path).unwrap();
    assert_eq!(&new[..8], b"TRACKN12");
    assert_eq!(fs::read(storage::backup_path(&path)).unwrap(), original);
    let loaded = storage::open(&path).unwrap();
    assert_eq!(regions(&loaded), regions(&s.p));
    let mut older = new.clone();
    older[..8].copy_from_slice(b"TRACKN11");
    let invalid = dir.join("Bad header.nest");
    fs::write(&invalid, &older).unwrap();
    assert!(storage::open(&invalid).is_err());
    assert_eq!(fs::read(invalid).unwrap(), older);
    let mut s = Session::from_project(loaded);
    s.apply(change(id, "Vocal", time(49, 50147))).unwrap();
    let recovery = storage::autosave_path(&path);
    storage::save(&s.p, &recovery).unwrap();
    assert_eq!(regions(&storage::open(&recovery).unwrap()), regions(&s.p));
    assert_eq!(fs::read(&path).unwrap(), new);
    s.apply(remove(id)).unwrap();
    let plain = dir.join("Plain.nest");
    storage::save(&s.p, &plain).unwrap();
    assert_eq!(&fs::read(plain).unwrap()[..8], b"TRACKN02");
}
#[test]
fn bad_loaded_project_data_includes_reused_ids_unbounded_lists_and_invalid_ranges() {
    let s = make();
    let mut data = serde_json::to_value(&s.p).unwrap();
    let id = s.p.next;
    data["next"] = json!(id + 1026);
    let good = json!({"id":id,"name":"Pick up","span":time(1,500)});
    let mut huge = vec![];
    for i in 0..1025 {
        huge.push(json!({"id":id+i,"name":format!("Part {i}"),"span":time(1,2)}));
    }
    for bad in [
        json!([good, good]),
        json!([{"id":1,"name":"Existing","span":time(1,2)}]),
        json!([{"id":id,"name":"Empty","span":time(19,19)}]),
        json!([{"id":id,"name":"Late","span":beats(19,END+1)}]),
        json!(huge),
    ] {
        data["regions"] = bad;
        let p: Project = serde_json::from_value(data.clone()).unwrap();
        assert!(p.validate().is_err());
    }
}

#[test]
fn beats_follow_tempo_and_an_audio_range_remains_on_exact_samples() {
    use crate::render::Excerpt;
    let mut s = make();
    let first = s
        .apply(add("Motif", beats(BAR + 2 * PPQ, 2 * BAR)))
        .unwrap();
    let second = s.apply(add("Breath", time(180000, 228000))).unwrap();
    let at = |p: &Project, id| p.region(id).unwrap().span.playable(p).unwrap();
    let before = Excerpt {
        start: 180000,
        end: 240000,
    };
    assert_eq!(at(&s.p, first), before);
    let dry = at(&s.p, second);
    assert_eq!(dry.end - dry.start, 48000);
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    assert_eq!(
        at(&s.p, first),
        Excerpt {
            start: 168000,
            end: 216000
        }
    );
    assert_eq!(at(&s.p, second), dry);
    let track = s.p.tracks[0].id;
    s.apply(Command::RemoveTrack(track)).unwrap();
    assert_eq!(s.p.song_frames(), 0);
    assert_eq!(s.p.regions().len(), 2);
    assert!(s.p.region(first).unwrap().span.playable(&s.p).is_err());
    assert!(s.undo());
    assert_eq!(at(&s.p, second), dry);
    assert!(s.undo());
    assert_eq!(at(&s.p, first), before);
}
