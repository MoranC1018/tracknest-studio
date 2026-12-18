use std::fs;
use tracknest::{commands::*, project::*, storage};

fn pair() -> (Session, Id, Id, Id, Id) {
    let mut p = Project::new();
    let b = p.add(Block::notes(
        "Line",
        "soft-keys",
        BAR,
        vec![Note::new(60, 0, PPQ)],
    ));
    let a = p.add_track(0, "High").unwrap();
    let d = p.add_track(0, "Low").unwrap();
    let x = p.place(a, b, 0).unwrap();
    let y = p.place(d, b, BAR).unwrap();
    (Session::from_project(p), a, d, x, y)
}
fn bus(inputs: &[Id]) -> Command {
    Command::Bus {
        name: "Voices".into(),
        inputs: inputs.to_vec(),
    }
}
fn route(strip: Id, bus: Option<Id>) -> Command {
    Command::Route { strip, bus }
}

#[test]
fn buses_have_stable_identity_and_transactional_routing() {
    let (mut s, a, b, _, _) = pair();
    let req = Request {
        version: 1,
        project: s.p.id,
        revision: s.rev,
        request: 1,
        command: bus(&[a, b]),
    };
    assert!(s.dispatch(&req, Grant::View).is_err());
    let id = s.dispatch(&req, Grant::Edit).unwrap();
    assert_eq!(s.dispatch(&req, Grant::Edit).unwrap(), id);
    assert_eq!(s.p.output(a), Some(id));
    assert_eq!(s.p.output(b), Some(id));
    assert_eq!(s.p.output(id), None);
    assert_eq!(s.p.buses().len(), 1);
    assert!(s.p.track(id).is_none());
    assert!(s.undo() && s.p.buses().is_empty());
    assert!(s.redo());
    let master = s.apply(bus(&[id])).unwrap();
    assert_eq!(s.p.output(id), Some(master));
    let settings = Mix {
        db: -7.,
        pan: -0.2,
        send: 0.4,
        ..Default::default()
    };
    let action = Command::Batch(vec![
        Command::TrackName {
            track: master,
            name: "Band".into(),
        },
        Command::Mix {
            track: master,
            value: settings,
        },
    ]);
    s.apply(action).unwrap();
    assert_eq!(s.p.bus(master).unwrap().mix, settings);
    assert!(s.undo());
    assert_eq!(s.p.bus(master).unwrap().name, "Voices");
    assert!(s.redo());
    assert_eq!(s.p.bus(master).unwrap().name, "Band");
    let b3 = s.apply(bus(&[a])).unwrap();
    assert_eq!(s.p.output(b3), Some(id));
    assert_eq!(s.p.output(a), Some(b3));
    s.apply(route(a, Some(id))).unwrap();
    s.apply(Command::RemoveBus(b3)).unwrap();
    assert!(s.p.bus(b3).is_none() && s.p.output(b3).is_none());
    assert!(s.undo());
    assert_eq!(s.p.output(b3), Some(id));
}

#[test]
fn no_silent_feedback_missing_inputs_or_partial_failure() {
    let (mut s, a, b, x, y) = pair();
    let up = s.apply(bus(&[a])).unwrap();
    let down = s.apply(bus(&[up])).unwrap();
    let block = s.p.clip(x).unwrap().block;
    let before = serde_json::to_vec(&s.p).unwrap();
    let rev = s.rev;
    for bad in [
        route(down, Some(up)),
        route(down, Some(down)),
        route(up, Some(a)),
        route(0, Some(up)),
        route(x, None),
        route(b, Some(0)),
        route(a, Some(9999)),
        route(9999, Some(down)),
        bus(&[a, a]),
        bus(&[a, b]),
        bus(&[x]),
        Command::RemoveBus(a),
        Command::RemoveBus(up),
        Command::RemoveTrack(up),
        Command::TrackName {
            track: up,
            name: "x".repeat(513),
        },
        Command::Mix {
            track: up,
            value: Mix {
                db: f32::NAN,
                ..Default::default()
            },
        },
        Command::Place {
            track: up,
            block,
            at: 0,
        },
        Command::Group {
            clips: vec![x, y],
            name: "Collision".into(),
        },
        Command::Batch(vec![route(b, Some(up)), route(down, Some(up))]),
    ] {
        let result = s.apply(bad.clone());
        assert!(result.is_err(), "unexpected {bad:?}");
        assert_eq!(rev, s.rev);
        assert_eq!(before, serde_json::to_vec(&s.p).unwrap());
    }
    s.apply(Command::RemoveTrack(a)).unwrap();
    assert_eq!(s.p.output(a), None);
    assert!(s.undo());
    assert_eq!(s.p.output(a), Some(up));
}

#[test]
fn deep_copy_and_group_keep_their_destination_but_route_independently() {
    let (mut s, a, b, x, y) = pair();
    let mixer = s.apply(bus(&[a, b])).unwrap();
    let new = s
        .apply(Command::Copy {
            clip: x,
            at: 0,
            deep: true,
        })
        .unwrap();
    let dest = s.p.owner(new).unwrap().id;
    assert_eq!(s.p.output(dest), Some(mixer));
    s.apply(route(dest, None)).unwrap();
    assert_eq!(s.p.output(a), Some(mixer));
    let grouped = s
        .apply(Command::Group {
            clips: vec![x, y],
            name: "Pair".into(),
        })
        .unwrap();
    let owner = s.p.owner(grouped).unwrap().id;
    assert_eq!(s.p.output(owner), Some(mixer));
    let internal = s.p.owner(x).unwrap().id;
    assert!(s.apply(route(internal, Some(mixer))).is_err());
    let copy = s
        .apply(Command::Copy {
            clip: grouped,
            at: BAR * 4,
            deep: true,
        })
        .unwrap();
    assert_eq!(s.p.output(s.p.owner(copy).unwrap().id), Some(mixer));
    let isolated = tracknest::formats::isolated_project(&s.p, s.p.clip(copy).unwrap()).unwrap();
    assert_eq!(isolated.tracks.len(), 1);
    assert!(isolated.buses().is_empty());
}

#[test]
fn portable_bus_graph_rejects_disguised_or_invalid_state() {
    let (mut s, a, b, _, _) = pair();
    let dir = std::env::temp_dir().join(format!("Tracknest-bus-{}", s.p.id));
    fs::create_dir(&dir).unwrap();
    let parent = s.apply(bus(&[a, b])).unwrap();
    let outer = s.apply(bus(&[parent])).unwrap();
    let path = dir.join("Chorus.nest");
    storage::save(&s.p, &path).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN10");
    let loaded = storage::open(&path).unwrap();
    assert_eq!(loaded.buses(), s.p.buses());
    assert_eq!(loaded.output(a), Some(parent));
    assert_eq!(loaded.output(parent), Some(outer));
    bytes[..8].copy_from_slice(b"TRACKN09");
    let false_version = dir.join("Disguised.nest");
    fs::write(&false_version, &bytes).unwrap();
    assert!(storage::open(&false_version).is_err());
    assert_eq!(bytes, fs::read(false_version).unwrap());
    let mut value = serde_json::to_value(&loaded).unwrap();
    value["routing"]["routes"][outer.to_string()] = serde_json::json!(parent);
    let cycle: Project = serde_json::from_value(value).unwrap();
    assert!(cycle.validate().is_err());
    let mut value = serde_json::to_value(&loaded).unwrap();
    value["routing"]["buses"][0]["id"] = serde_json::json!(a);
    assert!(serde_json::from_value::<Project>(value)
        .unwrap()
        .validate()
        .is_err());
    s.apply(Command::Batch(vec![
        route(a, None),
        route(b, None),
        Command::RemoveBus(parent),
        Command::RemoveBus(outer),
    ]))
    .unwrap();
    let plain = dir.join("Direct.nest");
    storage::save(&s.p, &plain).unwrap();
    assert_eq!(&fs::read(&plain).unwrap()[..8], b"TRACKN02");
    assert!(!String::from_utf8_lossy(&fs::read(&plain).unwrap()).contains("routing"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn even_the_longest_supported_chain_must_have_an_exit() {
    let (mut s, a, b, _, _) = pair();
    let mut last = a;
    for _ in 0..tracknest::bus::MAX_BUSES {
        last = s.apply(bus(&[last])).unwrap();
    }
    let first = s.p.output(a).unwrap();
    assert!(s.p.can_route_to(b, first));
    assert!(s.apply(route(last, Some(first))).is_err());
    assert!(s.apply(bus(&[])).is_err());
    s.apply(route(b, Some(first))).unwrap();
    assert_eq!(s.p.inputs(first).collect::<Vec<_>>(), vec![a, b]);
    assert_eq!(s.p.output(last), None);
}
