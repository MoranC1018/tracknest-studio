use tracknest::{commands::*, project::*};

#[test]
fn blank_and_tempo_boundaries() {
    let mut s = Session::new();
    assert!(s.p.tracks.is_empty() && s.p.blocks.is_empty());
    assert_eq!(s.p.frame(960), 30000);
    s.apply(Command::Tempo {
        at: 15360,
        bpm: 120000,
    })
    .unwrap();
    assert_eq!((s.p.frame(15360), s.p.frame(30720)), (480000, 864000));
    assert_eq!(s.p.frame(15840) - s.p.frame(14880), 27000);
    for t in [1, 37, 600, 15359, 15360, 20000, 30720, 3_000_000] {
        assert_eq!(s.p.tick(s.p.frame(t)), t);
    }
    let before = s.rev;
    assert!(s.apply(Command::Tempo { at: 0, bpm: 0 }).is_err());
    assert_eq!(s.rev, before);
    assert_eq!(s.p.tempos.len(), 2);
}

fn phrase(s: &mut Session) -> Id {
    s.apply(Command::Create(Block::notes(
        "Motif",
        "soft-keys",
        BAR,
        vec![Note::new(60, 0, 480)],
    )))
    .unwrap()
}
fn track(s: &mut Session, scope: Id) -> Id {
    s.apply(Command::Track {
        scope,
        name: "Voice".to_owned(),
    })
    .unwrap()
}
fn place(s: &mut Session, track: Id, block: Id, at: u64) -> Id {
    s.apply(Command::Place { track, block, at }).unwrap()
}
fn key(s: &Session, b: Id) -> u8 {
    s.p.blocks[&b].notes_ref()[0].key
}

#[test]
fn independent_placement_and_content_undo() {
    let mut s = Session::new();
    let t = track(&mut s, 0);
    let b = phrase(&mut s);
    let a = place(&mut s, t, b, 0);
    let linked = s
        .apply(Command::Copy {
            clip: a,
            deep: false,
            at: BAR,
        })
        .unwrap();
    let deep = s
        .apply(Command::Copy {
            clip: a,
            deep: true,
            at: BAR * 2,
        })
        .unwrap();
    assert_ne!(s.p.clip(deep).unwrap().block, b);
    assert_eq!(s.p.tracks.len(), 2);
    let mut edit = s.p.blocks[&b].clone();
    edit.notes_mut().unwrap()[0].key = 64;
    s.apply(Command::Edit(edit)).unwrap();
    assert_eq!(key(&s, s.p.clip(linked).unwrap().block), 64);
    assert_eq!(key(&s, s.p.clip(deep).unwrap().block), 60);
    s.apply(Command::Move {
        clip: linked,
        track: t,
        at: BAR * 4,
    })
    .unwrap();
    assert_eq!(s.p.clip(a).unwrap().at, 0);
    s.apply(Command::Delete(linked)).unwrap();
    assert!(s.p.clip(linked).is_none());
    assert!(s.undo());
    assert_eq!(s.p.clip(linked).unwrap().at, BAR * 4);
    assert!(s.redo());
    assert!(s.p.clip(linked).is_none());
    assert_eq!(key(&s, b), 64);
}

#[test]
fn recursive_fork_remaps_every_editable_id_and_keeps_internal_links() {
    let mut s = Session::new();
    let a = track(&mut s, 0);
    let b = track(&mut s, 0);
    let n = phrase(&mut s);
    let x = place(&mut s, a, n, BAR);
    let y = place(&mut s, b, n, BAR + 960);
    let g = s
        .apply(Command::Group {
            clips: vec![x, y],
            name: "Verse".into(),
        })
        .unwrap();
    let orig = s.p.clip(g).unwrap().block;
    let linked = s
        .apply(Command::Copy {
            clip: g,
            deep: false,
            at: 4 * BAR,
        })
        .unwrap();
    let deep = s
        .apply(Command::Copy {
            clip: g,
            deep: true,
            at: 8 * BAR,
        })
        .unwrap();
    let new = s.p.clip(deep).unwrap().block;
    assert_eq!(orig, s.p.clip(linked).unwrap().block);
    assert_ne!(orig, new);
    let o = s.p.tracks_in(orig).unwrap();
    let d = s.p.tracks_in(new).unwrap();
    assert_eq!(o.len(), 2);
    assert_eq!(o[1].clips[0].at, 960);
    assert_ne!(o[0].id, d[0].id);
    assert_ne!(o[0].clips[0].id, d[0].clips[0].id);
    assert_eq!(d[0].clips[0].block, d[1].clips[0].block);
    let clone = d[0].clips[0].block;
    assert_ne!(clone, n);
    assert_ne!(
        s.p.blocks[&clone].notes_ref()[0].id,
        s.p.blocks[&n].notes_ref()[0].id
    );
    let original_track = o[0].id;
    let before = s.rev;
    assert!(s
        .apply(Command::Place {
            track: original_track,
            block: orig,
            at: 0
        })
        .is_err());
    assert_eq!(before, s.rev);
    let mut edit = s.p.blocks[&n].clone();
    edit.notes_mut().unwrap()[0].key = 62;
    s.apply(Command::Edit(edit)).unwrap();
    assert_eq!(key(&s, clone), 60);
    assert_eq!(key(&s, n), 62);
    s.apply(Command::Delete(x)).unwrap();
    assert_eq!(s.p.tracks_in(orig).unwrap()[0].clips.len(), 0);
    assert!(s.undo());
    assert_eq!(s.p.tracks_in(orig).unwrap()[0].clips[0].id, x);
    assert_eq!(s.p.tracks_in(new).unwrap()[0].clips.len(), 1);
}

#[test]
fn permission_revision_and_idempotency() {
    let mut s = Session::new();
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 7,
        command: Command::Track {
            scope: 0,
            name: "Bass".into(),
        },
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    let t = s.dispatch(&req, Grant::Edit).unwrap();
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), t);
    let mut stale = req.clone();
    stale.request += 1;
    assert!(s.dispatch(&stale, Grant::Edit).is_err());
    stale.revision = s.rev;
    stale.version = 2;
    assert!(s.dispatch(&stale, Grant::Edit).is_err());
    assert_eq!(s.p.tracks.len(), 1);
    let before = s.rev;
    assert!(s
        .apply(Command::Batch(vec![
            Command::Track {
                scope: 0,
                name: "Temp".into()
            },
            Command::Delete(999999)
        ]))
        .is_err());
    assert_eq!(s.rev, before);
    assert_eq!(s.p.tracks.len(), 1);
}

#[test]
fn undo_restores_clean_status_without_reusing_a_command_revision() {
    let mut s = Session::new();
    s.apply(Command::Name("Verse".into())).unwrap();
    assert!(s.dirty());
    let before = s.rev;
    assert!(s.undo());
    assert!(s.rev > before);
    assert!(
        !s.dirty(),
        "Undo to blank should clear the unsaved indicator"
    );
    assert!(s.redo());
    assert!(s.dirty());
    s.apply(Command::Name("Chorus".into())).unwrap();
    s.saved = Some(s.rev);
    s.apply(Command::Name("Alternative".into())).unwrap();
    assert!(s.undo());
    assert!(!s.dirty());
    assert!(s.redo() && s.dirty());
    assert!(s.undo() && !s.dirty());
    let request = Request {
        version: 1,
        project: s.p.id,
        revision: s.saved.unwrap(),
        request: 1,
        command: Command::Name("Old automation".into()),
    };
    assert!(s.dispatch(&request, Grant::Edit).is_err());
    assert_eq!(s.p.name, "Chorus");
    s.apply(Command::Name("Bridge".into())).unwrap();
    assert!(s.dirty() && !s.can_redo());
}
