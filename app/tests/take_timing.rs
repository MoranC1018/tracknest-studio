use serde_json::json;
use std::fs;
use tracknest::{commands::*, project::*, render::Renderer, storage};
fn timed(block: Id, frame: u64, trim: u64) -> Command {
    serde_json::from_value(json!({"PlaceAudio":{"block":block,"frame":frame,"trim":trim}})).unwrap()
}
fn align(clip: Id, frame: u64) -> Command {
    serde_json::from_value(json!({"AudioStart":{"clip":clip,"frame":frame}})).unwrap()
}
fn input() -> (Session, Id) {
    let mut p = Project::new();
    let mut samples = vec![[0.; 2]; 4800];
    samples[93] = [0.5, -0.25];
    let block = p
        .add_audio("Stereo input", Asset::pcm(samples, 48000, 2).unwrap())
        .unwrap();
    (Session::from_project(p), block)
}
fn start(p: &Project, id: Id) -> u64 {
    p.start(p.clip(id).unwrap())
}
#[test]
fn correct_a_take_on_the_exact_frame_then_group_and_fork_it() {
    let (mut s, block) = input();
    let hash = s.p.blocks[&block].source().unwrap().to_string();
    let begin = s.p.frame(4 * PPQ) - 93;
    let request = Request {
        version: 1,
        project: s.p.id,
        revision: 0,
        request: 56,
        command: timed(block, begin, 0),
    };
    assert!(s.dispatch(&request, Grant::View).is_err());
    let clip = s.dispatch(&request, Grant::Edit).unwrap();
    assert_eq!(s.dispatch(&request, Grant::Edit).unwrap(), clip);
    assert_eq!(start(&s.p, clip), begin);
    assert!(s.undo() && s.p.tracks.is_empty() && s.p.media[&hash].frames == 4800);
    assert!(s.redo() && s.p.tracks.len() == 1);
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
    assert_eq!(start(&s.p, clip), begin);
    let adjusted = begin + 49;
    s.apply(align(clip, adjusted)).unwrap();
    assert_eq!(start(&s.p, clip), adjusted);
    assert!(s.undo() && start(&s.p, clip) == begin && s.redo() && start(&s.p, clip) == adjusted);
    let mut audio = Renderer::new(&s.p, 0).unwrap();
    audio.seek_forward(adjusted + 92).unwrap();
    audio.next_frame().unwrap();
    assert_eq!(audio.direct[0], [0.; 2]);
    audio.next_frame().unwrap();
    assert_eq!(audio.direct[0], [0.5, -0.25]);
    let group = s
        .apply(Command::Group {
            clips: vec![clip],
            name: "Takes".into(),
        })
        .unwrap();
    let at = s.p.clip(group).unwrap().at;
    let second = s
        .apply(Command::Copy {
            clip: group,
            deep: true,
            at,
        })
        .unwrap();
    assert!(
        s.apply(align(clip, 0)).is_err(),
        "Cannot silently move every occurrence"
    );
    let file = std::env::temp_dir().join(format!("Tracknest-frame-{}.nest", s.p.id));
    storage::save(&s.p, &file).unwrap();
    assert!(fs::read(&file).unwrap().starts_with(b"TRACKN02"));
    let q = storage::open(&file).unwrap();
    for x in [group, second] {
        assert_eq!(
            q.clip(x)
                .unwrap()
                .locks
                .values()
                .copied()
                .collect::<Vec<_>>(),
            [adjusted]
        );
    }
    assert_eq!(q.media[&hash].hash().unwrap(), hash);
    drop(q);
    fs::remove_file(file).unwrap();
}
#[test]
fn a_pre_zero_correction_must_explicitly_trim_the_placement_only() {
    let (mut s, b) = input();
    let c = s.apply(timed(b, 0, 93)).unwrap();
    assert_eq!(
        (
            s.p.clip(c).unwrap().offset,
            s.p.media.values().next().unwrap().frames
        ),
        (93, 4800)
    );
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.next_frame().unwrap();
    assert_eq!(r.direct[0], [0.5, -0.25]);
    assert_eq!(r.end, 4707);
    let t = s.p.owner(c).unwrap().id;
    s.apply(align(c, 9)).unwrap();
    assert_eq!(start(&s.p, c), 9);
    s.apply(Command::Move {
        clip: c,
        track: t,
        at: PPQ,
    })
    .unwrap();
    assert_eq!(start(&s.p, c), 30000);
}
#[test]
fn invalid_timing_and_non_audio_roll_back_without_touching_history() {
    let (mut s, b) = input();
    let key = s.p.add(Block::notes(
        "Keys",
        "tine-keys",
        BAR,
        vec![Note::new(60, 0, PPQ)],
    ));
    for invalid in [
        timed(b, u64::MAX, 0),
        timed(b, 0, 4800),
        timed(key, 0, 0),
        timed(u64::MAX, 0, 0),
        align(u64::MAX, 0),
    ] {
        assert!(s.apply(invalid).is_err() && !s.can_undo() && s.p.tracks.is_empty());
    }
    let c = s.apply(timed(b, 120, 0)).unwrap();
    assert!(s
        .apply(Command::Batch(vec![align(c, 122), align(c, u64::MAX)]))
        .is_err());
    assert_eq!((s.rev, start(&s.p, c)), (1, 120));
}
#[test]
fn replace_audio_retains_its_pinned_time_and_explicit_move_wins_over_a_shift() {
    let (mut s, b) = input();
    let other =
        s.p.add_audio("Other", Asset::mono(vec![0.2; 1000], RATE).unwrap())
            .unwrap();
    let c = s.apply(timed(b, 5467, 0)).unwrap();
    let t = s.p.owner(c).unwrap().id;
    s.apply(Command::Tempo { at: 0, bpm: 138000 }).unwrap();
    s.apply(Command::Replace {
        clip: c,
        block: other,
    })
    .unwrap();
    assert_eq!(start(&s.p, c), 5467, "Replacing an absolute take moved it");
    s.apply(Command::Batch(vec![
        align(c, 4982),
        Command::Move {
            clip: c,
            track: t,
            at: BAR,
        },
    ]))
    .unwrap();
    assert_eq!(start(&s.p, c), s.p.frame(BAR));
}
