//! Move one mixer parameter without baking it into the source audio.
use serde_json::{json, Value};
use std::fs;
use tracknest::{commands::*, comp::Comp, project::*, storage};

fn curve(values: &[(u64, f32)], bypass: bool) -> Value {
    json!({"points":values.iter().map(|&(at,value)|json!({"at":at,"value":value})).collect::<Vec<_>>(),"bypass":bypass})
}
fn edit(strip: Id, parameter: &str, curve: Value) -> Command {
    let wire = json!({"Automate":{"strip":strip,"parameter":parameter,"curve":curve}});
    let value: Command =
        serde_json::from_value(wire.clone()).expect("A mix lane needs a validated command");
    assert_eq!(serde_json::to_value(&value).unwrap(), wire);
    value
}
fn moves(p: &Project, id: Id) -> Value {
    if let Some(t) = p.track(id) {
        serde_json::to_value(t).unwrap()["motion"].clone()
    } else {
        serde_json::to_value(p.bus(id).unwrap()).unwrap()["motion"].clone()
    }
}
fn pair() -> (Session, Id, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p.add_track(0, "Voice").unwrap();
    let b = p
        .add_audio(
            "Vowel",
            Asset::pcm(vec![[0.25, -0.125]; 60000], RATE, 2).unwrap(),
        )
        .unwrap();
    let c = p.place(id, b, PPQ).unwrap();
    p.refresh_locks(&Project::new());
    let mut s = Session::from_project(p);
    let bus = s
        .apply(Command::Bus {
            name: "Blend".into(),
            inputs: vec![id],
        })
        .unwrap();
    (s, id, c, bus)
}

#[test]
fn independent_controls_require_edit_access_and_only_raise_the_format_when_written() {
    let (mut s, t, _, b) = pair();
    let pan = curve(&[(0, -1.), (PPQ, 0.), (2 * PPQ, 1.)], false);
    let delay = curve(&[(PPQ, 0.), (2 * PPQ, 0.75)], true);
    let root = std::env::temp_dir().join(format!("Tracknest-motion-{}", s.p.id));
    fs::create_dir(&root).unwrap();
    let save = |p: &Project, name: &str, magic: &[u8; 8]| {
        let path = root.join(name);
        storage::save(p, &path).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], magic);
        let opened = storage::open(&path).unwrap();
        assert_eq!(opened.tracks, p.tracks);
        assert_eq!(opened.buses(), p.buses());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        drop(opened);
        fs::remove_file(&path).unwrap();
        bytes
    };
    save(&s.p, "Plain.nest", b"TRACKN10");
    let request = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 71,
        command: edit(t, "Pan", pan.clone()),
    };
    assert!(s.dispatch(&request, Grant::View).is_err());
    assert_eq!(s.dispatch(&request, Grant::Edit).unwrap(), t);
    assert_eq!(s.dispatch(&request, Grant::Edit).unwrap(), t);
    assert_eq!(s.rev, request.revision + 1);
    assert_eq!(moves(&s.p, t), json!({"pan":pan}));
    save(&s.p, "Pan.nest", b"TRACKN11");
    assert!(s.undo() && moves(&s.p, t).is_null());
    assert!(s.redo());
    s.apply(edit(t, "Delay", delay.clone())).unwrap();
    assert_eq!(moves(&s.p, t), json!({"pan":pan,"delay":delay}));
    let mut bytes = save(&s.p, "Motion.nest", b"TRACKN11");
    // A removed destination must stay protected by the previous save stamp.
    assert!(storage::save(&s.p, &root.join("Motion.nest")).is_err());
    let wrong = root.join("Older.nest");
    for header in [b"TRACKN10", b"TRACKN06", b"TRACKN02", b"LOOPRM02"] {
        bytes[..8].copy_from_slice(header);
        fs::write(&wrong, &bytes).unwrap();
        assert!(storage::open(&wrong).is_err());
        assert_eq!(fs::read(&wrong).unwrap(), bytes);
    }
    fs::remove_file(&wrong).unwrap();
    for name in ["Pan", "Delay"] {
        s.apply(edit(t, name, curve(&[], false))).unwrap();
    }
    assert!(moves(&s.p, t).is_null());
    save(&s.p, "Empty.nest", b"TRACKN10");
    for (param, values) in [
        ("Pan", pan),
        ("Delay", delay),
        ("Volume", curve(&[(0, 0.25), (PPQ, 2.)], false)),
    ] {
        s.apply(edit(b, param, values.clone())).unwrap();
        save(&s.p, &format!("Bus {param}.nest"), b"TRACKN11");
        if param == "Volume" {
            assert_eq!(
                serde_json::to_value(s.p.bus(b).unwrap()).unwrap()["volume"]["points"][0],
                json!({"at":0,"gain":0.25})
            );
        } else {
            assert_eq!(moves(&s.p, b)[param.to_lowercase()], values);
        }
        assert!(s.undo());
        save(&s.p, &format!("Empty {param}.nest"), b"TRACKN10");
    }
    s.apply(Command::Route {
        strip: t,
        bus: None,
    })
    .unwrap();
    s.apply(Command::RemoveBus(b)).unwrap();
    s.apply(edit(t, "Volume", curve(&[(0, 0.5)], false)))
        .unwrap();
    save(&s.p, "Level.nest", b"TRACKN06");
    s.apply(edit(t, "Delay", curve(&[(PPQ, 0.25)], true)))
        .unwrap();
    save(&s.p, "OnlyBypassed.nest", b"TRACKN11");
    fs::remove_dir(root).unwrap();
}

#[test]
fn reject_invalid_moves_before_recording_undo_or_batch_effects() {
    let (mut s, t, _, b) = pair();
    let version = s.rev;
    let snapshot = serde_json::to_value(&s.p).unwrap();
    for strip in [t, b] {
        for (name, values) in [
            ("Pan", curve(&[(0, -1.01)], false)),
            ("Pan", curve(&[(0, 1.01)], true)),
            ("Delay", curve(&[(0, -0.01)], false)),
            ("Delay", curve(&[(0, 1.01)], true)),
            ("Volume", curve(&[(0, -0.01)], false)),
            ("Volume", curve(&[(0, 4.01)], false)),
            ("Pan", curve(&[(0, 1.), (0, 1.)], false)),
            ("Delay", curve(&[(4, 1.), (3, 0.)], false)),
            ("Delay", curve(&[(END + 1, 0.)], true)),
            ("Pan", curve(&[], true)),
            (
                "Delay",
                curve(&(0..4097).map(|n| (n, 1.)).collect::<Vec<_>>(), false),
            ),
        ] {
            assert!(s
                .apply(Command::Batch(vec![
                    Command::Name("discard".into()),
                    edit(strip, name, values)
                ]))
                .is_err());
            assert_eq!(version, s.rev);
            assert_eq!(serde_json::to_value(&s.p).unwrap(), snapshot);
        }
    }
    assert!(s.apply(edit(0, "Pan", curve(&[(0, 0.)], false))).is_err());
    assert!(s.undo() && s.p.bus(b).is_none());
}
#[test]
fn grouping_slices_both_controls_at_boundaries_and_deep_copy_isolates_the_full_lane() {
    let (mut s, t, c, b) = pair();
    let original = curve(&[(0, -1.), (4 * PPQ, 1.)], false);
    let delay = curve(&[(2 * PPQ, 0.625)], true);
    s.apply(edit(t, "Pan", original.clone())).unwrap();
    s.apply(edit(t, "Delay", delay.clone())).unwrap();
    let w = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Word".into(),
        })
        .unwrap();
    let root = s.p.owner(w).unwrap().id;
    let group = s.p.clip(w).unwrap().block;
    let child = s.p.tracks_in(group).unwrap()[0].id;
    assert_eq!(s.p.output(root), Some(b));
    assert_eq!(moves(&s.p, t), json!({"pan":original,"delay":delay}));
    assert!(moves(&s.p, root).is_null());
    let expected = moves(&s.p, child);
    assert_eq!(expected["pan"], curve(&[(0, -0.5), (2 * PPQ, 0.5)], false));
    assert_eq!(expected["delay"]["bypass"], true);
    assert!(expected["delay"]["points"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["value"] == 0.625));
    let linked = s
        .apply(Command::Copy {
            clip: w,
            deep: false,
            at: 4 * PPQ,
        })
        .unwrap();
    assert_eq!(s.p.clip(linked).unwrap().block, group);
    s.apply(edit(root, "Pan", original.clone())).unwrap();
    let unique = s.isolate(linked).unwrap();
    let copied = s.p.owner(unique).unwrap().id;
    assert_ne!(copied, root);
    assert_eq!(moves(&s.p, copied), moves(&s.p, root));
    let fresh = s.p.tracks_in(s.p.clip(unique).unwrap().block).unwrap()[0].id;
    assert_ne!(child, fresh);
    s.apply(edit(child, "Pan", curve(&[(0, 1.)], false)))
        .unwrap();
    s.apply(edit(root, "Pan", curve(&[], false))).unwrap();
    assert_eq!(moves(&s.p, fresh), expected);
    assert_eq!(moves(&s.p, copied)["pan"], original);
    let copy = s
        .apply(Command::Copy {
            clip: c,
            at: 0,
            deep: true,
        })
        .unwrap();
    assert_eq!(moves(&s.p, s.p.owner(copy).unwrap().id), moves(&s.p, child));
    assert_eq!(s.p.media.len(), 1);
}

#[test]
fn take_comparison_and_completed_comp_keep_the_main_performance_moves() {
    let (mut s, t, c, b) = pair();
    let x =
        s.p.add_audio(
            "Alternative",
            Asset::pcm(vec![[-0.25, 0.125]; 60000], RATE, 2).unwrap(),
        )
        .unwrap();
    let alt = s
        .apply(Command::PlaceAudio {
            block: x,
            frame: 30000,
            trim: 0,
        })
        .unwrap();
    let mut comp = Comp::new(vec![c, alt]);
    comp.choose(alt, 40000, 60000).unwrap();
    s.apply(edit(t, "Pan", curve(&[(0, 1.), (BAR, -1.)], false)))
        .unwrap();
    s.apply(edit(t, "Delay", curve(&[(PPQ, 0.1)], true)))
        .unwrap();
    for use_comp in [false, true] {
        for band in [false, true] {
            let mix = comp.audition(&s.p, use_comp, band).unwrap();
            let id = mix.tracks.last().unwrap().id;
            assert_eq!(moves(&mix, id), moves(&s.p, t));
            assert_eq!(mix.output(id), band.then_some(b));
        }
    }
    let row = s.apply(Command::Comp(comp)).unwrap();
    assert_eq!(moves(&s.p, row), moves(&s.p, t));
}

#[test]
fn grouping_a_full_lane_inside_the_selection_does_not_invent_a_4097th_point() {
    let (mut s, t, c, _) = pair();
    // The full span is 60000 frames (two beats). Extend it with a later placement.
    let second = s
        .apply(Command::Copy {
            clip: c,
            deep: false,
            at: 6 * PPQ,
        })
        .unwrap();
    let keys = (1..=4096)
        .map(|n| (n + PPQ, (n % 2) as f32))
        .collect::<Vec<_>>();
    s.apply(edit(t, "Pan", curve(&keys, false))).unwrap();
    let group = s
        .apply(Command::Group {
            clips: vec![c, second],
            name: "Full lane".into(),
        })
        .unwrap();
    let child = &s.p.tracks_in(s.p.clip(group).unwrap().block).unwrap()[0];
    assert_eq!(child.motion.pan.points.len(), 4096);
    assert_eq!(child.motion.pan.points[0].at, 1);
    assert_eq!(child.motion.pan.points.last().unwrap().at, 4096);
}
