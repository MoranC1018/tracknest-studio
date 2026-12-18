//! Adding an intro must preserve a performance even after a tempo edit.
use crate::{
    automation::{Curve, Parameter, Point},
    commands::*,
    comp::{Choice, Comp},
    comp_drafts,
    project::*,
    regions::{Edit, Span},
    render::Renderer,
    scratch, storage,
};
use serde_json::json;
use std::sync::Arc;

fn insert(bars: u64) -> Command {
    serde_json::from_value(json!({"OpeningBars":{"bars":bars}}))
        .expect("Opening bars must be available on the versioned command surface")
}
fn setup() -> Session {
    let mut p = Project::new();
    let id = p.add(Block::notes(
        "Keys",
        "soft-keys",
        3 * BAR,
        vec![Note::new(64, 0, PPQ), Note::new(66, BAR + PPQ, PPQ / 2)],
    ));
    let t = p.add_track(0, "Piano").unwrap();
    p.place(t, id, 0).unwrap();
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120000,
    });
    Session::from_project(p)
}

fn curve(at: u64, gain: f32) -> Curve {
    Curve {
        points: Arc::new(vec![Point { at, gain }]),
        bypass: false,
    }
}

fn signal(p: &Project) -> Vec<[f32; 2]> {
    let mut player = Renderer::new(p, 0).unwrap();
    let mut out = vec![[0.; 2]; p.song_frames() as usize];
    player.fill(&mut out).unwrap();
    out
}

#[test]
fn opening_moves_the_score_tempo_automation_and_both_kinds_of_ranges_in_one_undo() {
    let mut s = setup();
    let t = s.p.tracks[0].id;
    let bus = s
        .apply(Command::Bus {
            name: "Band".into(),
            inputs: vec![t],
        })
        .unwrap();
    for (strip, parameter, at, gain) in [
        (t, Parameter::Volume, PPQ, 0.7),
        (bus, Parameter::Volume, 0, 0.8),
        (bus, Parameter::Pan, BAR, 0.2),
        (t, Parameter::Delay, BAR, 0.),
    ] {
        s.apply(Command::Automate {
            strip,
            parameter,
            curve: curve(at, gain),
        })
        .unwrap();
    }
    for (name, span) in [
        (
            "Beat",
            Span::Beats {
                start: BAR,
                end: BAR + 100,
            },
        ),
        (
            "Take",
            Span::Time {
                start: 78001,
                end: 92343,
            },
        ),
    ] {
        s.apply(Command::Region(Edit::Add {
            name: name.into(),
            span,
        }))
        .unwrap();
    }
    let before = s.p.clone();
    let dry = signal(&before);
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 221,
        command: insert(2),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    s.dispatch(&req, Grant::Edit).unwrap();
    s.dispatch(&req, Grant::Edit).unwrap();
    assert_eq!(s.rev, req.revision + 1);
    let p = &s.p;
    assert_eq!(p.tracks[0].clips[0].at, BAR * 2);
    assert_eq!(p.tracks[0].clips[0].id, before.tracks[0].clips[0].id);
    assert_eq!(p.frame(BAR * 3), 360000);
    assert_eq!(p.frame(BAR * 4), 456000);
    assert_eq!(
        p.tempos[1],
        Tempo {
            at: 2 * BAR,
            bpm: 96000
        }
    );
    assert_eq!(
        p.regions()[0].span,
        Span::Beats {
            start: 3 * BAR,
            end: 3 * BAR + 100
        }
    );
    assert_eq!(
        p.regions()[1].span,
        Span::Time {
            start: 318001,
            end: 332343
        }
    );
    assert_eq!(p.bus(bus).unwrap().motion.pan, curve(3 * BAR, 0.2));
    assert_eq!(p.bus(bus).unwrap().volume, curve(2 * BAR, 0.8));
    assert_eq!(p.tracks[0].motion.delay, curve(3 * BAR, 0.));
    for at in [0, 110, PPQ / 2, PPQ, 3 * BAR] {
        assert_eq!(
            p.tracks[0].volume.gain_at(2 * BAR + at),
            before.tracks[0].volume.gain_at(at)
        );
    }
    let played = signal(p);
    assert!(played[..240000].iter().all(|&v| v == [0.; 2]));
    assert_eq!(played.len(), dry.len() + 240000);
    let error = played[240000..]
        .iter()
        .flatten()
        .zip(dry.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max);
    assert!(error < 0.00001, "automation changed by {error}");
    assert!(s.undo());
    assert_eq!(s.p.tracks, before.tracks);
    assert_eq!(s.p.regions(), before.regions());
    assert!(s.redo());
    s.apply(Command::Tempo { at: 0, bpm: 100000 }).unwrap();
    assert_eq!(s.p.bpm(BAR * 2), 96.);
    assert_eq!(s.p.bpm(BAR * 3), 120.);
}

fn take(s: &mut Session, frame: u64) -> Id {
    let b =
        s.p.add_audio("Guide", Asset::mono(vec![0.2; 48000], RATE).unwrap())
            .unwrap();
    s.apply(Command::PlaceAudio {
        block: b,
        frame,
        trim: 0,
    })
    .unwrap()
}

#[test]
fn opening_shifts_each_real_time_anchor_once_including_shared_groups_unplaced_takes_and_comps() {
    let mut s = setup();
    let a = take(&mut s, 161023);
    let b = take(&mut s, 161101);
    let draft = s
        .apply(Command::CompDraft(comp_drafts::Edit::Add {
            name: "Cut".into(),
            action: Comp {
                takes: vec![a, b],
                picks: vec![Choice {
                    clip: b,
                    from: 168125,
                    to: 184456,
                }],
                fade: 120,
                mute_originals: true,
                deep: false,
            },
        }))
        .unwrap();
    let c = take(&mut s, 171115);
    let group = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Room".into(),
        })
        .unwrap();
    let repeat = s
        .apply(Command::Copy {
            clip: group,
            deep: false,
            at: 3 * BAR,
        })
        .unwrap();
    let unplaced =
        s.p.add_audio("Last", Asset::mono(vec![0.1; 4800], RATE).unwrap())
            .unwrap();
    let source = s.p.blocks[&unplaced].source().unwrap().to_owned();
    s.p.pending_takes.insert(
        unplaced,
        TakeOrigin {
            frame: 154676,
            source,
        },
    );
    s.apply(Command::Tempo { at: 0, bpm: 101000 }).unwrap();
    let prev = s.p.clone();
    let revision = s.rev;
    s.apply(insert(4)).unwrap();
    let shift = 456238;
    assert_eq!(s.p.frame(BAR * 4), shift);
    assert_eq!(s.p.pending_takes[&unplaced].frame, 154676 + shift);
    assert_eq!(
        s.p.resume_comp(draft).unwrap().picks[0].from,
        168125 + shift
    );
    assert_eq!(s.p.resume_comp(draft).unwrap().picks[0].to, 184456 + shift);
    for id in [a, b, group, repeat] {
        let old = prev.clip(id).unwrap();
        let new = s.p.clip(id).unwrap();
        assert!(!old.locks.is_empty());
        assert_eq!(new.at, old.at + BAR * 4);
        assert_eq!(new.block, old.block);
        for (k, v) in &old.locks {
            assert_eq!(new.locks[k], *v + shift);
        }
    }
    assert_eq!(s.p.clip(c), prev.clip(c));
    assert_eq!(s.rev, revision + 1);
    let tmp = scratch::dir("opening-save");
    let path = tmp.join("Later.nest");
    storage::save(&s.p, &path).unwrap();
    let q = storage::open(&path).unwrap();
    assert_eq!(
        q.resume_comp(draft).unwrap(),
        s.p.resume_comp(draft).unwrap()
    );
    assert_eq!(q.tracks, s.p.tracks);
    assert!(s.undo());
    assert_eq!(s.p.tracks, prev.tracks);
    assert_eq!(s.p.resume_comp(draft).unwrap().picks[0].to, 184456);
    assert!(s.redo());
    assert_eq!(s.p.tracks, q.tracks);
    s.apply(Command::AudioStart {
        clip: a,
        frame: shift + 161024,
    })
    .unwrap();
    assert!(s.p.resume_comp(draft).is_err());
    s.apply(insert(1)).unwrap();
    assert!(
        s.p.resume_comp(draft).is_err(),
        "a changed take must not silently replace a saved take"
    );
}

#[test]
fn opening_in_a_batch_respects_earlier_moves_and_a_later_tempo_change() {
    let mut s = setup();
    let clip = take(&mut s, 5);
    let track = s.p.owner(clip).unwrap().id;
    let carry = Command::Batch(vec![
        Command::Move {
            clip,
            track,
            at: 2 * BAR,
        },
        insert(2),
        Command::Tempo { at: 0, bpm: 80000 },
    ]);
    s.apply(carry).unwrap();
    let item = s.p.clip(clip).unwrap();
    assert_eq!(item.at, 4 * BAR);
    assert_eq!(s.p.start(item), 216000 + 240000);
    assert_eq!(s.p.frame(4 * BAR), 216000 + 288000);
    assert!(s.undo());
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 5);
}

#[test]
fn opening_rejects_invalid_lengths_and_overflow_without_touching_existing_anchors() {
    let mut s = setup();
    let initial = serde_json::to_vec(&s.p).unwrap();
    for count in [0, END / BAR, u64::MAX] {
        assert!(s.apply(insert(count)).is_err());
        assert_eq!(serde_json::to_vec(&s.p).unwrap(), initial);
        assert!(!s.can_undo());
    }
    s.p.tracks[0].motion.pan = curve(END - 4, 0.5);
    assert!(s.apply(insert(1)).is_err());
    assert_eq!(s.p.tracks[0].motion.pan.points[0].at, END - 4);
    assert_eq!(s.rev, 0);
    assert!(Session::new().apply(insert(1)).is_err());
}
