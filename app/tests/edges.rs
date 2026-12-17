//! Edit a placement without rewriting the source or moving the other end.
use serde_json::{json, Value};
use std::fs;
use tracknest::{commands::*, project::*, render::Renderer, storage};

fn edge(clip: Id, path: &[Id], change: Value) -> Command {
    serde_json::from_value(json!({"ClipEdge":{"clip":clip,"path":path,"change":change}}))
        .expect("version 1 must understand an edit at a clip boundary")
}
fn denied(s: &mut Session, edit: Command) {
    let before = (s.rev, serde_json::to_value(&s.p).unwrap());
    assert!(s.apply(edit).is_err());
    assert_eq!(before, (s.rev, serde_json::to_value(&s.p).unwrap()));
}
fn voice(start: u64) -> (Session, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let mut data = vec![[0.25, -0.125]; 48000];
    data[9011] = [0.8, -0.4];
    let block = p
        .add_audio("Dry", Asset::pcm(data, 48000, 2).unwrap())
        .unwrap();
    let mut s = Session::from_project(p);
    let clip = s
        .apply(Command::PlaceAudio {
            block,
            frame: start,
            trim: 0,
        })
        .unwrap();
    (s, clip)
}
fn repeat(s: &mut Session, clip: Id, at: u64, deep: bool) -> Id {
    s.apply(Command::Copy { clip, at, deep }).unwrap()
}
fn wrap(s: &mut Session, clip: Id) -> Id {
    s.apply(Command::Group {
        clips: vec![clip],
        name: "Phrase".into(),
    })
    .unwrap()
}
fn pos(p: &Project, root: Id, path: &[Id]) -> u64 {
    let key = path.iter().map(|id| format!("/{id}")).collect::<String>();
    p.clip(root).unwrap().locks[&key]
}
fn bounds(p: &Project, clip: Id) -> (u64, u64) {
    let c = p.clip(clip).unwrap();
    (
        c.offset,
        c.offset
            + c.span.unwrap_or_else(|| {
                let source = &p.blocks[&c.block];
                source.audio_frames(p).unwrap_or(source.length) - c.offset
            }),
    )
}

#[test]
fn a_trailing_trim_holds_the_start_and_a_leading_trim_holds_the_end() {
    let start = 119991;
    let (mut s, id) = voice(start);
    let src = s.p.blocks[&s.p.clip(id).unwrap().block].clone();
    let b = repeat(&mut s, id, 3 * BAR, false);
    let other = s.p.clip(b).unwrap().clone();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 721,
        command: edge(id, &[], json!({"AudioIn":9011})),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.rev, req.revision + 1);
    assert_eq!(pos(&s.p, id, &[]), start + 9011);
    assert_eq!(bounds(&s.p, id), (9011, 48000));
    assert_eq!(s.p.clip(id).unwrap().at, s.p.tick(start + 9011));
    assert_eq!(s.p.clip(b), Some(&other));
    assert_eq!(s.p.blocks[&src.id], src);
    assert!(s.undo());
    assert_eq!(pos(&s.p, id, &[]), start);
    assert!(s.redo());
    let mut stale = req.clone();
    stale.request += 1;
    assert!(s.dispatch(&stale, Grant::Edit).is_err());
    s.apply(edge(id, &[], json!({"AudioOut":12000}))).unwrap();
    assert_eq!(pos(&s.p, id, &[]), start + 9011);
    assert_eq!(bounds(&s.p, id), (9011, 12000));
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.seek_forward(start + 9010).unwrap();
    let mut data = vec![[0.; 2]; 2991];
    r.fill(&mut data).unwrap();
    assert_eq!(data[0], [0.; 2]);
    assert_eq!(data[1], [0.8, -0.4]);
    assert_eq!(data[2989], [0.25, -0.125]);
    assert_eq!(data[2990], [0.; 2]);
    s.apply(edge(id, &[], json!({"AudioIn":0}))).unwrap();
    s.apply(edge(id, &[], json!({"AudioOut":48000}))).unwrap();
    assert_eq!(s.p.clip(id).unwrap().span, None);
    assert_eq!(pos(&s.p, id, &[]), start);
    assert_eq!(s.p.blocks[&src.id], src);
}

#[test]
fn a_musical_edge_trims_ticks_and_follows_tempo() {
    let mut s = Session::new();
    let b = s
        .apply(Command::Create(Block::notes(
            "Line",
            "soft-keys",
            BAR,
            vec![Note::new(60, 0, BAR)],
        )))
        .unwrap();
    let t = s
        .apply(Command::Track {
            scope: 0,
            name: "Keys".into(),
        })
        .unwrap();
    let c = s
        .apply(Command::Place {
            track: t,
            block: b,
            at: BAR,
        })
        .unwrap();
    let linked = repeat(&mut s, c, 2 * BAR, false);
    s.apply(edge(c, &[], json!({"PatternIn":960}))).unwrap();
    s.apply(edge(c, &[], json!({"PatternOut":2880}))).unwrap();
    assert_eq!(bounds(&s.p, c), (PPQ, 3 * PPQ));
    assert_eq!(
        s.p.visible_ticks(s.p.clip(c).unwrap()),
        (BAR + PPQ, BAR + 3 * PPQ)
    );
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    assert_eq!(s.p.start(s.p.clip(c).unwrap()), 144000);
    assert_eq!(s.p.blocks[&b].notes_ref()[0].len, BAR);
    assert_eq!(bounds(&s.p, linked), (0, BAR));
    s.apply(edge(c, &[], json!({"PatternIn":0}))).unwrap();
    assert_eq!(bounds(&s.p, c), (0, 3 * PPQ));
    assert_eq!(s.p.clip(c).unwrap().at, BAR);
    denied(&mut s, edge(c, &[], json!({"AudioOut":120})));
    denied(&mut s, edge(c, &[], json!({"PatternOut":3841})));
}

#[test]
fn a_shared_vocal_keeps_each_sample_anchor_through_nested_trims_and_reopen() {
    let (mut s, clip) = voice(120007);
    let first = wrap(&mut s, clip);
    let a = wrap(&mut s, first);
    let b = repeat(&mut s, a, 3 * BAR, false);
    let c = repeat(&mut s, a, 4 * BAR, true);
    s.apply(Command::Tempo { at: 0, bpm: 110000 }).unwrap();
    s.apply(Command::Tempo {
        at: 2 * BAR,
        bpm: 135000,
    })
    .unwrap();
    let dry = s.p.clip(c).unwrap().clone();
    let path = [first, clip];
    let starts = [pos(&s.p, a, &path), pos(&s.p, b, &path)];
    assert_eq!(starts, [120007, 360000]);
    // The original and the later repeat now start at different tempi.
    s.apply(edge(clip, &[b, first], json!({"AudioIn":1463})))
        .unwrap();
    for (root, old) in [a, b].into_iter().zip(starts) {
        assert_eq!(pos(&s.p, root, &path), old + 1463);
        let (from, to) = bounds(&s.p, clip);
        assert_eq!(pos(&s.p, root, &path) + to - from, old + 48000);
    }
    assert_eq!(s.p.clip(c), Some(&dry));
    assert!(s.undo());
    assert_eq!(pos(&s.p, a, &path), starts[0]);
    assert!(s.redo());
    s.apply(edge(clip, &[a, first], json!({"AudioIn":1464})))
        .unwrap();
    assert_eq!(pos(&s.p, b, &path), starts[1] + 1464);
    let output = std::env::temp_dir().join(format!("Tracknest-edges-{}.nest", s.p.id));
    storage::save(&s.p, &output).unwrap();
    let p = storage::open(&output).unwrap();
    assert!(fs::read(&output).unwrap().starts_with(b"TRACKN02"));
    fs::remove_file(&output).unwrap();
    assert_eq!(pos(&p, a, &path), starts[0] + 1464);
    assert_eq!(pos(&p, b, &path), starts[1] + 1464);
    assert_eq!(p.clip(c), Some(&dry));
    assert_eq!(p.media.len(), 1);
    let mut s = Session::from_project(p);
    s.apply(edge(clip, &[b, first], json!({"AudioIn":0})))
        .unwrap();
    assert_eq!(pos(&s.p, b, &path), starts[1]);
    assert_eq!(pos(&s.p, a, &path), starts[0]);
    let track = s.p.owner(b).unwrap().id;
    let relative = s.p.clip(first).unwrap().at + s.p.clip(clip).unwrap().at;
    s.apply(Command::Move {
        clip: b,
        track,
        at: 5 * BAR,
    })
    .unwrap();
    assert_eq!(pos(&s.p, b, &path), s.p.frame(5 * BAR + relative));
    assert_eq!(pos(&s.p, a, &path), starts[0]);
}

#[test]
fn fades_reach_the_group_and_leave_the_dry_recording_unchanged() {
    let (mut s, voice) = voice(0);
    let g = wrap(&mut s, voice);
    let fork = repeat(&mut s, g, 2 * BAR, false);
    let unaltered = s.p.clip(fork).unwrap().clone();
    let before = s.p.clip(voice).unwrap().clone();
    s.apply(Command::Batch(vec![
        edge(g, &[], json!({"FadeIn":128})),
        edge(g, &[], json!({"FadeOut":256})),
    ]))
    .unwrap();
    assert_eq!(s.p.clip(fork), Some(&unaltered));
    assert_eq!(s.p.clip(voice), Some(&before));
    let mut r = Renderer::new(&s.p, 0).unwrap();
    let mut data = vec![[0.; 2]; 48000];
    r.fill(&mut data).unwrap();
    for (i, gain) in [
        (0, 0.),
        (64, 0.5),
        (128, 1.),
        (47743, 1.),
        (47871, 0.5),
        (47999, 0.),
    ] {
        assert_eq!(data[i], [0.25 * gain, -0.125 * gain]);
    }
    assert!(s.undo());
    assert_eq!(s.p.clip(g).unwrap().fade_in, 0);
    assert_eq!(s.p.clip(g).unwrap().fade_out, 0);
    assert!(s.redo());
    assert_eq!(s.p.clip(g).unwrap().fade_out, 256);
    // A short audio region may have both linear ramps active simultaneously.
    s.apply(Command::Batch(vec![
        edge(voice, &[g], json!({"FadeIn":48000})),
        edge(voice, &[g], json!({"FadeOut":48000})),
    ]))
    .unwrap();
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.seek_forward(24000).unwrap();
    let mut frame = [[0.; 2]];
    r.fill(&mut frame).unwrap();
    assert!((frame[0][0] - 0.25 * 0.5 * (23999. / 48000.)).abs() < 1e-7);
}

#[test]
fn reject_missing_ancestors_wrong_units_empty_slices_and_incomplete_transactions() {
    let (mut s, id) = voice(17);
    for change in [
        json!({"PatternIn":1}),
        json!({"AudioIn":48000}),
        json!({"AudioOut":0}),
        json!({"AudioOut":u64::MAX}),
        json!({"AudioIn":0}),
        json!({"FadeOut":1440001}),
    ] {
        denied(&mut s, edge(id, &[], change));
    }
    let g = wrap(&mut s, id);
    let other = repeat(&mut s, g, BAR, true);
    denied(&mut s, edge(g, &[], json!({"PatternOut":12})));
    denied(&mut s, edge(id, &[other], json!({"AudioIn":1})));
    denied(&mut s, edge(id, &[g, g], json!({"AudioOut":1})));
    denied(&mut s, edge(id, &[g], json!({"AudioOut":48001})));
    denied(
        &mut s,
        Command::Batch(vec![
            edge(id, &[g], json!({"AudioIn":301})),
            edge(id, &[g], json!({"AudioOut":301})),
        ]),
    );
    s.apply(edge(id, &[g], json!({"AudioIn":47999}))).unwrap();
    assert_eq!(bounds(&s.p, id), (47999, 48000));
    assert_eq!(pos(&s.p, g, &[id]), 48016);
}

#[test]
fn moving_and_trimming_a_nested_take_together_matches_the_two_individual_edits() {
    for lead in [true, false] {
        let (mut s, id) = voice(377);
        let g = wrap(&mut s, id);
        let t = s.p.owner(id).unwrap().id;
        let mut other = Session::from_project(s.p.clone());
        let mut changes = vec![
            Command::Move {
                clip: id,
                track: t,
                at: PPQ,
            },
            edge(id, &[g], json!({"AudioIn":109})),
        ];
        if lead {
            changes.reverse();
        }
        for next in &changes {
            other.apply(next.clone()).unwrap();
        }
        let before = s.p.clone();
        s.apply(Command::Batch(changes)).unwrap();
        assert_eq!(s.p.tracks, other.p.tracks, "trim first {lead}");
        assert_eq!(s.p.blocks, other.p.blocks);
        assert!(s.undo());
        assert_eq!(s.p.tracks, before.tracks);
    }
}

#[test]
fn leading_trim_cannot_move_a_linked_occurrence_before_frame_zero() {
    let (mut s, id) = voice(2400);
    let mut c = s.p.clip(id).unwrap().clone();
    c.offset = 1000;
    s.apply(Command::Adjust(c)).unwrap();
    let g = wrap(&mut s, id);
    let early = repeat(&mut s, g, 0, false);
    assert_eq!(pos(&s.p, early, &[id]), 0);
    denied(&mut s, edge(id, &[g], json!({"AudioIn":997})));
    assert_eq!(pos(&s.p, g, &[id]), 2400);
}
