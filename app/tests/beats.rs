//! A beat is an arrangement of normal editable drum blocks.
use serde_json::{json, Value};
use std::fs;
use tracknest::{commands::*, project::*, storage};

fn beat(command: Value) -> Command {
    serde_json::from_value(json!({"Beat":command}))
        .expect("the local edit contract must understand a Beat command")
}
fn start(s: &mut Session) -> Id {
    s.apply(beat(json!({"New":{"name":"Turnaround"}}))).unwrap()
}
fn hit(preset: &str, step: u16, velocity: u8) -> Value {
    json!({"sound":preset, "step":step, "velocity":velocity})
}
fn stroke(group: Id, cells: Vec<Value>) -> Command {
    beat(json!({"Paint":{"group":group,"cells":cells}}))
}
fn child(p: &Project, group: Id, sound: &str) -> Id {
    p.tracks_in(group)
        .unwrap()
        .iter()
        .map(|row| row.clips[0].block)
        .find(|id| matches!(&p.blocks[id].kind,Kind::Notes{preset,..} if preset==sound))
        .unwrap()
}
fn notes<'a>(p: &'a Project, group: Id, sound: &str) -> &'a [Note] {
    p.blocks[&child(p, group, sound)].notes_ref()
}
fn state(s: &Session) -> Value {
    serde_json::to_value(&s.p).unwrap()
}
fn blocked(s: &mut Session, edit: Command) {
    let before = (s.rev, state(s));
    assert!(s.apply(edit).is_err());
    assert_eq!(before, (s.rev, state(s)));
}
fn append(group: Id, repeat: Option<u8>) -> Command {
    beat(json!({"Append":{"group":group,"repeat":repeat}}))
}
fn swing(group: Id, percent: u8) -> Command {
    beat(json!({"Swing":{"group":group,"percent":percent}}))
}
fn trim(group: Id) -> Command {
    beat(json!({"Trim":{"group":group}}))
}

fn swap(group: Id, from: &str, to: &str) -> Command {
    beat(json!({"Replace":{"group":group,"from":from,"to":to}}))
}

#[test]
fn a_new_drum_keeps_the_performance_in_linked_repeats_and_leaves_the_fill_alone() {
    let mut s = Session::new();
    let g = start(&mut s);
    s.apply(stroke(
        g,
        vec![hit("room-snare", 4, 113), hit("room-snare", 8, 47)],
    ))
    .unwrap();
    let id = child(&s.p, g, "room-snare");
    let t = s.p.tracks_in(g).unwrap()[0].id;
    {
        let row = s.p.track_mut(t).unwrap();
        row.name = "My backbeat".into();
        row.mix.pan = 0.26;
        row.mix.db = -3.4;
    }
    let Kind::Notes {
        notes: written,
        playing,
        ..
    } = &mut s.p.blocks.get_mut(&id).unwrap().kind
    else {
        unreachable!()
    };
    written[1].at += 17;
    written[1].len += 73;
    written[1].playing.attack_db = Some(3);
    playing.cents = Some(-120);
    let original = written.clone();
    let lane = s.p.add_track(0, "Band").unwrap();
    let first = s.p.place(lane, g, 0).unwrap();
    let linked = s
        .apply(Command::Copy {
            clip: first,
            deep: false,
            at: BAR,
        })
        .unwrap();
    let fill = s
        .apply(Command::Copy {
            clip: first,
            deep: true,
            at: 2 * BAR,
        })
        .unwrap();
    let fork = s.p.clip(fill).unwrap().block;
    let prior = state(&s);
    s.apply(swap(g, "room-snare", "wire-snare")).unwrap();
    let after = state(&s);
    for c in [first, linked] {
        let beat = s.p.clip(c).unwrap().block;
        assert_eq!(child(&s.p, beat, "wire-snare"), id);
        assert_eq!(notes(&s.p, beat, "wire-snare"), original);
    }
    assert_eq!(s.p.blocks[&id].name, "Wire Snare");
    assert!(matches!(&s.p.blocks[&id].kind,Kind::Notes{playing,..} if playing.cents==Some(-120)));
    let row = s.p.track(t).unwrap();
    assert_eq!(
        (&*row.name, row.mix.pan, row.mix.db),
        ("My backbeat", 0.26, -3.4)
    );
    assert_ne!(child(&s.p, fork, "room-snare"), id);
    assert!(s.undo());
    assert_eq!(prior, state(&s));
    assert!(s.redo());
    assert_eq!(after, state(&s));
    let path = std::env::temp_dir().join(format!("Tracknest-replace-{}.nest", s.p.id));
    storage::save(&s.p, &path).unwrap();
    let p = storage::open(&path).unwrap();
    assert_eq!(p.blocks, s.p.blocks);
    assert_eq!(p.clip(linked).unwrap().block, g);
    assert_eq!(p.clip(fill).unwrap().block, fork);
    drop(p);
    fs::remove_file(path).unwrap();
}

#[test]
fn swelling_claps_keep_the_groove_and_can_return_to_dry() {
    let mut s = Session::new();
    let g = start(&mut s);
    s.apply(stroke(
        g,
        vec![hit("hand-clap", 3, 106), hit("hand-clap", 7, 78)],
    ))
    .unwrap();
    let dry = notes(&s.p, g, "hand-clap").to_vec();
    s.apply(swap(g, "hand-clap", "air-clap")).unwrap();
    assert_eq!(notes(&s.p, g, "air-clap"), dry);
    assert!(s.undo());
    assert_eq!(notes(&s.p, g, "hand-clap"), dry);
}

#[test]
fn alternate_slots_allow_fresh_paint_and_reject_stale_edits() {
    let mut s = Session::new();
    let g = start(&mut s);
    blocked(
        &mut s,
        stroke(g, vec![hit("deep-kick", 0, 90), hit("punch-kick", 1, 90)]),
    );
    s.apply(swap(g, "deep-kick", "punch-kick")).unwrap();
    assert!(notes(&s.p, g, "punch-kick").is_empty());
    s.apply(stroke(
        g,
        vec![
            hit("punch-kick", 0, 108),
            hit("wire-snare", 1, 83),
            hit("pedal-hat", 2, 54),
        ],
    ))
    .unwrap();
    for (before, after, step, key) in [
        ("deep-kick", "punch-kick", 0, 35),
        ("room-snare", "wire-snare", 1, 38),
        ("metal-hat", "pedal-hat", 2, 42),
    ] {
        let b = child(&s.p, g, after);
        s.p.blocks.get_mut(&b).unwrap().name = "My sound".into();
        blocked(&mut s, swap(g, before, after));
        blocked(&mut s, swap(g, after, after));
        blocked(&mut s, swap(g, after, "hand-clap"));
        blocked(&mut s, stroke(g, vec![hit(before, step, 0)]));
        blocked(&mut s, stroke(g, vec![hit(before, step, 77)]));
        blocked(
            &mut s,
            beat(json!({"Timing":{"group":g,"sound":before,"step":step,"offset":19}})),
        );
        s.apply(beat(
            json!({"Timing":{"group":g,"sound":after,"step":step,"offset":19}}),
        ))
        .unwrap();
        s.apply(swap(g, after, before)).unwrap();
        assert_eq!(child(&s.p, g, before), b);
        assert_eq!(s.p.blocks[&b].name, "My sound");
        assert_eq!(notes(&s.p, g, before)[0].key, key);
        assert_eq!(notes(&s.p, g, before)[0].at % 240, 19);
    }
    assert_eq!(s.p.tracks_in(g).unwrap()[0].name, "Deep Kick");
    assert_eq!(storage::required_version(&s.p), 2);
}

#[test]
fn one_authorized_stroke_creates_only_the_used_rows_and_is_one_undo() {
    let mut s = Session::new();
    let g = start(&mut s);
    assert_eq!(s.p.blocks.len(), 1);
    assert!(s.p.tracks.is_empty() && s.p.tracks_in(g).unwrap().is_empty());
    let empty = state(&s);
    let stroke = stroke(
        g,
        vec![
            hit("tight-kick", 8, 79),
            hit("metal-hat", 0, 17),
            hit("tight-kick", 0, 127),
        ],
    );
    let r = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 10,
        command: stroke,
    };
    assert!(s.dispatch(&r, Grant::View).is_err());
    assert_eq!(empty, state(&s));
    assert_eq!(s.dispatch(&r, Grant::Edit).unwrap(), g);
    assert_eq!(s.dispatch(&r, Grant::Edit).unwrap(), g);
    assert_eq!(s.rev, r.revision + 1);
    assert_eq!((s.p.blocks.len(), s.p.tracks_in(g).unwrap().len()), (3, 2));
    let n = notes(&s.p, g, "tight-kick");
    assert_eq!(
        n.iter()
            .map(|n| (n.key, n.at, (n.velocity * 127.).round() as u8))
            .collect::<Vec<_>>(),
        [(36, 0, 127), (36, 1920, 79)]
    );
    assert_eq!(notes(&s.p, g, "metal-hat")[0].key, 42);
    let after = state(&s);
    let next = s.p.next;
    assert!(s.undo());
    assert_eq!(s.p.next, next);
    let mut restored = empty;
    restored["next"] = json!(next);
    assert_eq!(restored, state(&s));
    assert!(s.redo());
    assert_eq!(after, state(&s));
    s.p.validate().unwrap();
}

#[test]
fn edit_only_the_chosen_hit_and_never_destroy_last_row_settings() {
    let mut s = Session::new();
    let g = start(&mut s);
    s.apply(stroke(g, vec![hit("hand-clap", 3, 54)])).unwrap();
    let row = s.p.tracks_in(g).unwrap()[0].id;
    let id = child(&s.p, g, "hand-clap");
    let mut block = s.p.blocks[&id].clone();
    let n = &mut block.notes_mut().unwrap()[0];
    n.at += 32;
    n.key = 51;
    n.len = 341;
    n.performance = Some([0.1, 0.7, 0.4]);
    let original = n.clone();
    s.apply(Command::Edit(block)).unwrap();
    s.apply(Command::Mix {
        track: row,
        value: Mix {
            pan: 0.4,
            db: -14.,
            ..Mix::default()
        },
    })
    .unwrap();
    s.apply(stroke(g, vec![hit("hand-clap", 3, 120)])).unwrap();
    let mut expected = original;
    expected.velocity = 120. / 127.;
    assert_eq!(notes(&s.p, g, "hand-clap"), [expected.clone()]);
    s.apply(stroke(
        g,
        vec![json!({"sound":"hand-clap","step":3,"velocity":120,"offset":61})],
    ))
    .unwrap();
    expected.at = 781;
    assert_eq!(notes(&s.p, g, "hand-clap"), [expected]);
    s.apply(stroke(g, vec![hit("hand-clap", 3, 0)])).unwrap();
    assert!(notes(&s.p, g, "hand-clap").is_empty());
    s.apply(stroke(g, vec![hit("hand-clap", 5, 29)])).unwrap();
    assert_eq!(child(&s.p, g, "hand-clap"), id);
    assert_eq!(s.p.track(row).unwrap().mix.pan, 0.4);
}

#[test]
fn wrong_instrument_duplicate_shifted_and_stale_hits_are_atomic_errors() {
    let mut s = Session::new();
    let g = start(&mut s);
    let a = hit("deep-kick", 0, 91);
    for bad in [
        hit("soft-keys", 0, 100),
        a.clone(),
        hit("room-snare", 0, 128),
        hit("metal-hat", 16, 120),
        json!({"sound":"metal-hat","step":1,"velocity":80,"offset":240}),
        json!({"sound":"metal-hat","step":15,"velocity":80,"offset":190}),
    ] {
        blocked(&mut s, stroke(g, vec![a.clone(), bad]));
    }
    blocked(&mut s, stroke(0, vec![a.clone()]));
    blocked(&mut s, stroke(g, vec![]));
    blocked(&mut s, stroke(g, vec![hit("metal-hat", 0, 0)]));
    s.apply(stroke(g, vec![a.clone()])).unwrap();
    let drum = child(&s.p, g, "deep-kick");
    blocked(&mut s, stroke(drum, vec![a.clone()]));
    let mut row = s.p.blocks[&drum].clone();
    row.notes_mut().unwrap().push(Note::new(49, 100, 60));
    s.apply(Command::Edit(row)).unwrap();
    blocked(&mut s, stroke(g, vec![a]));
    blocked(&mut s, swing(g, 60));
    assert_eq!(s.p.blocks[&drum].notes_ref().len(), 2);
    let request = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 350,
        command: stroke(g, vec![hit("low-tom", 2, 33)]),
    };
    assert!(s.undo());
    assert!(s.dispatch(&request, Grant::Edit).is_err());
}

#[test]
fn swing_repeat_and_empty_trimming_preserve_existing_hit_ids_and_automation() {
    let mut s = Session::new();
    let g = start(&mut s);
    s.apply(stroke(
        g,
        vec![
            hit("low-tom", 0, 110),
            hit("low-tom", 1, 67),
            hit("low-tom", 15, 32),
        ],
    ))
    .unwrap();
    let ids = notes(&s.p, g, "low-tom")
        .iter()
        .map(|n| n.id)
        .collect::<Vec<_>>();
    blocked(&mut s, swing(g, 49));
    blocked(&mut s, swing(g, 76));
    s.apply(swing(g, 60)).unwrap();
    let n = notes(&s.p, g, "low-tom");
    assert_eq!(n.iter().map(|n| n.at).collect::<Vec<_>>(), [0, 288, 3648]);
    assert_eq!(n.iter().map(|n| n.id).collect::<Vec<_>>(), ids);
    let first = state(&s);
    blocked(&mut s, append(g, Some(1)));
    s.apply(append(g, Some(0))).unwrap();
    let n = notes(&s.p, g, "low-tom");
    assert_eq!(n.len(), 6);
    for (n, m) in n[..3].iter().zip(&n[3..]) {
        assert_ne!(n.id, m.id);
        assert_eq!(
            (n.at + BAR, n.key, n.velocity, n.len),
            (m.at, m.key, m.velocity, m.len)
        );
    }
    blocked(&mut s, trim(g));
    s.apply(append(g, None)).unwrap();
    s.apply(trim(g)).unwrap();
    assert_eq!(s.p.blocks[&g].length, 2 * BAR);
    for _ in 0..3 {
        assert!(s.undo());
    }
    let mut restored = first;
    assert!(s.p.next > restored["next"].as_u64().unwrap());
    restored["next"] = json!(s.p.next);
    assert_eq!(restored, state(&s));
    s.apply(swing(g, 50)).unwrap();
    assert_eq!(notes(&s.p, g, "low-tom")[1].at, 240);
    for _ in 1..8 {
        s.apply(append(g, None)).unwrap();
    }
    blocked(&mut s, append(g, None));
    let t = s.p.tracks_in(g).unwrap()[0].id;
    let later = serde_json::from_value(
        json!({"Volume":{"track":t,"value":{"points":[{"at":8*BAR,"gain":0.8}],"bypass":false}}}),
    )
    .unwrap();
    s.apply(later).unwrap();
    blocked(&mut s, trim(g));
}

#[test]
fn resizing_never_changes_an_external_row_or_clips_a_performance() {
    let mut s = Session::new();
    let g = start(&mut s);
    s.apply(stroke(g, vec![hit("dry-shaker", 15, 100)]))
        .unwrap();
    let drum = child(&s.p, g, "dry-shaker");
    let mut row = s.p.blocks[&drum].clone();
    row.notes_mut().unwrap()[0].len = 225;
    s.apply(Command::Edit(row)).unwrap();
    blocked(&mut s, swing(g, 75));
    let t = s
        .apply(Command::Track {
            scope: 0,
            name: "Shaker alone".into(),
        })
        .unwrap();
    s.apply(Command::Place {
        track: t,
        block: drum,
        at: 0,
    })
    .unwrap();
    blocked(&mut s, append(g, None));
    let track = s.p.tracks_in(g).unwrap()[0].id;
    let mut c = s.p.track(track).unwrap().clips[0].clone();
    c.at = PPQ;
    s.apply(Command::Adjust(c)).unwrap();
    blocked(&mut s, stroke(g, vec![hit("dry-shaker", 2, 90)]));
}

#[test]
fn nested_groups_link_or_fork_all_drums_and_reopen_without_a_new_session_format() {
    let mut s = Session::new();
    let g = start(&mut s);
    let all = [
        "deep-kick",
        "tight-kick",
        "room-snare",
        "hand-clap",
        "metal-hat",
        "low-tom",
        "dry-shaker",
    ];
    s.apply(stroke(
        g,
        all.iter()
            .enumerate()
            .map(|(i, t)| hit(t, i as u16, 70 + i as u8))
            .collect(),
    ))
    .unwrap();
    let t = s
        .apply(Command::Track {
            scope: 0,
            name: "Beat".into(),
        })
        .unwrap();
    let clip = s
        .apply(Command::Place {
            track: t,
            block: g,
            at: 0,
        })
        .unwrap();
    let wrapper = s
        .apply(Command::Group {
            clips: vec![clip],
            name: "Verse".into(),
        })
        .unwrap();
    let linked = s
        .apply(Command::Copy {
            clip: wrapper,
            deep: false,
            at: BAR,
        })
        .unwrap();
    let inner =
        |p: &Project, clip| p.tracks_in(p.clip(clip).unwrap().block).unwrap()[0].clips[0].block;
    assert_eq!(g, inner(&s.p, linked));
    s.apply(stroke(g, vec![hit("deep-kick", 1, 88)])).unwrap();
    let unique = s
        .apply(Command::Copy {
            clip: linked,
            deep: true,
            at: 2 * BAR,
        })
        .unwrap();
    let fork = inner(&s.p, unique);
    assert_ne!(g, fork);
    for sound in all {
        assert_ne!(child(&s.p, g, sound), child(&s.p, fork, sound));
        assert_ne!(notes(&s.p, g, sound)[0].id, notes(&s.p, fork, sound)[0].id);
    }
    s.apply(stroke(fork, vec![hit("deep-kick", 1, 0)])).unwrap();
    assert_eq!(notes(&s.p, g, "deep-kick").len(), 2);
    assert_eq!(notes(&s.p, fork, "deep-kick").len(), 1);
    assert!(s.undo() && s.redo());
    let path = std::env::temp_dir().join(format!("Tracknest-beat-{}.nest", s.p.id));
    storage::save(&s.p, &path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN02");
    let p = storage::open(&path).unwrap();
    assert_eq!(p.blocks, s.p.blocks);
    assert_eq!(inner(&p, linked), g);
    assert_eq!(inner(&p, unique), fork);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(p);
    fs::remove_file(path).unwrap();
}
