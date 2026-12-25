//! Independent source identity and media checks for reversible room cleanup.
use std::{f64::consts::TAU, fs, sync::atomic::AtomicBool};
use tracknest::{
    commands::{Command, Session},
    noise::{Plan, Profile, Signal},
    project::*,
    storage,
};
fn source() -> (Session, Id) {
    let mut s = Session::new();
    s.p.master_db = 0.;
    let data = (0..48017)
        .map(|i| {
            let t = i as f64 / 48000.;
            let a = if i >= 16000 {
                0.26 * (TAU * 200. * t).sin()
            } else {
                0.
            };
            [
                (a + 0.014 * (TAU * 60. * t).sin()) as f32,
                (0.78 * a + 0.011 * (TAU * 130. * t).sin()) as f32,
            ]
        })
        .collect();
    let b =
        s.p.add_audio("Room test", Asset::pcm(data, RATE, 2).unwrap())
            .unwrap();
    let t = s.p.add_track(0, "Voice").unwrap();
    s.p.place(t, b, 0).unwrap();
    s.p.refresh_locks(&Project::new());
    (s, b)
}
fn room(db: u8) -> Option<Profile> {
    Some(Profile {
        from: 13,
        to: 12013,
        db,
    })
}
fn edit(s: &mut Session, b: Id, side: Option<usize>, p: Option<Profile>) -> Result<Id> {
    Plan::new(s, b, side, p)?
        .run(&AtomicBool::new(false))?
        .apply(s)
}
fn data(a: &Asset) -> Vec<[f32; 2]> {
    let mut r = a.reader().unwrap();
    (0..a.frames).map(|i| r.get(i).unwrap()).collect()
}
fn audio(p: &Project, b: Id) -> Vec<[f32; 2]> {
    data(&p.media[p.blocks[&b].input_source().unwrap()])
}
#[test]
fn independent_settings_always_use_the_original_and_keep_one_reusable_print() {
    let (mut s, b) = source();
    let key = s.p.blocks[&b].source().unwrap().to_owned();
    let dry = audio(&s.p, b);
    let plan = Plan::new(&s, b, Some(0), room(12)).unwrap();
    let hear = plan
        .preview(15800..20801, Signal::Reduced, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(s.p.media.len(), 1);
    edit(&mut s, b, Some(0), room(12)).unwrap();
    let left = audio(&s.p, b);
    assert!(data(&hear)
        .iter()
        .enumerate()
        .all(|(i, x)| *x == [left[i + 15800][0], 0.]));
    assert!(left[6000][0].abs() < 0.01);
    assert!(left
        .iter()
        .zip(&dry)
        .all(|(x, y)| x[1].to_bits() == y[1].to_bits()));
    assert!(left != dry);
    edit(&mut s, b, Some(1), room(8)).unwrap();
    assert_eq!(s.p.media.len(), 2);
    let both = audio(&s.p, b);
    assert!(both.iter().zip(&left).all(|(x, y)| x[0] == y[0]));
    assert!(both != left);
    assert_eq!(
        s.p.blocks[&b].noise().unwrap().profiles,
        [room(12), room(8)]
    );
    edit(&mut s, b, Some(0), room(6)).unwrap();
    edit(&mut s, b, Some(0), room(12)).unwrap();
    assert!(audio(&s.p, b) == both);
    assert_eq!(s.p.media.len(), 2);
    assert_eq!(s.p.media[&key].hash().unwrap(), key);
    edit(&mut s, b, Some(1), None).unwrap();
    assert!(audio(&s.p, b) == left);
    edit(&mut s, b, None, None).unwrap();
    assert!(audio(&s.p, b) == dry);
    assert_eq!(s.p.media.len(), 1);
    assert!(s.undo());
    assert!(audio(&s.p, b) == left);
    assert!(s.redo());
    assert!(audio(&s.p, b) == dry);
}
#[test]
fn shared_uses_fork_and_reopen_without_dropping_the_voice_or_double_storing_audio() {
    let (mut s, b) = source();
    let a = s.p.tracks[0].clips[0].id;
    let next = s
        .apply(Command::Copy {
            clip: a,
            deep: false,
            at: BAR,
        })
        .unwrap();
    let original = audio(&s.p, b);
    edit(&mut s, b, None, room(12)).unwrap();
    let first = audio(&s.p, b);
    let independent = s
        .apply(Command::Copy {
            clip: a,
            deep: true,
            at: BAR,
        })
        .unwrap();
    let other = s.p.clip(independent).unwrap().block;
    assert_ne!(other, b);
    assert_eq!(s.p.media.len(), 2);
    edit(&mut s, other, Some(1), room(20)).unwrap();
    let changed = audio(&s.p, other);
    assert!(first != changed);
    assert_eq!(s.p.media.len(), 3);
    assert!(audio(&s.p, b) == first);
    assert_eq!(s.p.clip(next).unwrap().block, b);
    let dir = std::env::temp_dir().join(format!("Tracknest-tone-{}", s.p.id));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("Phrase.nest");
    storage::save(&s.p, &file).unwrap();
    let bytes = fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"TRACKN09"));
    let mut loaded = Session::from_project(storage::open(&file).unwrap());
    assert_eq!(loaded.p.blocks, s.p.blocks);
    assert_eq!(loaded.p.uses(b), 2);
    assert!(audio(&loaded.p, b) == first && audio(&loaded.p, other) == changed);
    assert!(data(&loaded.p.media[loaded.p.blocks[&b].source().unwrap()]) == original);
    edit(&mut loaded, other, Some(1), room(12)).unwrap();
    assert_eq!(loaded.p.media.len(), 2);
    assert!(audio(&loaded.p, other) == first);
    edit(&mut loaded, b, None, None).unwrap();
    assert!(audio(&loaded.p, b) == original && audio(&loaded.p, other) == first);
    assert_eq!(loaded.p.media.len(), 2);
    edit(&mut loaded, other, None, None).unwrap();
    assert_eq!(loaded.p.media.len(), 1);
    let back = dir.join("Bypass.nest");
    storage::save(&loaded.p, &back).unwrap();
    assert!(fs::read(back).unwrap().starts_with(b"TRACKN02"));
    let mut bad = bytes.clone();
    bad[..8].copy_from_slice(b"TRACKN08");
    let older = dir.join("Bad header.nest");
    fs::write(&older, bad).unwrap();
    assert!(storage::open(&older).is_err());
    assert!(fs::read(&file).unwrap() == bytes);
    drop(loaded);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn cancellation_invalid_selection_and_changed_song_leave_no_partial_edits() {
    let (mut s, b) = source();
    let plan = || Plan::new(&s, b, None, room(12)).unwrap();
    assert!(plan().run(&AtomicBool::new(true)).is_err());
    assert!(plan()
        .preview(1..1, Signal::Removed, &AtomicBool::new(false))
        .is_err());
    assert!(Plan::new(&s, b, Some(2), room(8)).is_err());
    assert!(Plan::new(&s, b, None, None).is_err());
    let work = plan().run(&AtomicBool::new(false)).unwrap();
    s.apply(Command::Name("Something else".into())).unwrap();
    assert!(work.apply(&mut s).is_err());
    assert_eq!(s.p.media.len(), 1);
    assert!(s.p.blocks[&b].noise().is_none());
    assert_eq!(s.rev, 1);
}

#[test]
fn a_corrupt_derived_stream_is_offline_until_regenerated_from_the_embedded_original() {
    let (mut s, b) = source();
    edit(&mut s, b, None, room(12)).unwrap();
    let expected = audio(&s.p, b);
    let wet = s.p.blocks[&b].input_source().unwrap().to_owned();
    let raw = s.p.blocks[&b].source().unwrap().to_owned();
    let dir = std::env::temp_dir().join(format!("Tracknest-check-media-{}", s.p.id));
    fs::create_dir(&dir).unwrap();
    let intact = dir.join("Intact.nest");
    storage::save(&s.p, &intact).unwrap();
    let mut bytes = fs::read(&intact).unwrap();
    let start = 48 + u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
    let index = s.p.media.keys().position(|k| k == &wet).unwrap();
    bytes[start + index * 48017 * 8 + 124] ^= 1;
    let bad = dir.join("Damaged copy.nest");
    fs::write(&bad, &bytes).unwrap();
    let mut loaded = Session::from_project(storage::open(&bad).unwrap());
    assert_eq!(loaded.p.offline_count(), 1);
    assert!(matches!(loaded.p.media[&wet].data, Content::Offline));
    assert_eq!(loaded.p.media[&raw].hash().unwrap(), raw);
    assert!(tracknest::render::Renderer::new(&loaded.p, 0).is_err());
    edit(&mut loaded, b, None, room(12)).unwrap();
    assert_eq!(loaded.p.offline_count(), 0);
    assert!(audio(&loaded.p, b) == expected);
    storage::save(&loaded.p, &dir.join("Recovered.nest")).unwrap();
    assert!(fs::read(&bad).unwrap() == bytes);
    drop(loaded);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn refuse_stale_or_inconsistent_noise_layer_manifests() {
    let (mut s, b) = source();
    edit(&mut s, b, None, room(12)).unwrap();
    let block = serde_json::to_value(&s.p.blocks[&b]).unwrap();
    for (field, value) in [
        ("algorithm", serde_json::json!(77)),
        ("output", serde_json::json!("unknown")),
        ("original", serde_json::json!("different original")),
        ("profiles", serde_json::json!([null, null])),
        ("profiles", serde_json::json!([room(0), null])),
    ] {
        let mut x = block.clone();
        x["kind"]["reduction"][field] = value;
        let before = s.rev;
        let replacement = serde_json::from_value(x).unwrap();
        assert!(s.apply(Command::Edit(replacement)).is_err(), "{field}");
        assert_eq!(s.rev, before);
    }
    let wet = s.p.blocks[&b].input_source().unwrap().to_owned();
    s.p.media.get_mut(&wet).unwrap().frames += 1;
    assert!(s.p.validate().is_err());
}

#[test]
fn normalization_reaches_its_target_on_the_cleaned_input_and_only_inside_the_range() {
    use tracknest::repair::{Action, Plan as Fix};
    let (mut s, b) = source();
    edit(&mut s, b, Some(0), room(12)).unwrap();
    let wet = audio(&s.p, b);
    let command = Fix::new(&s, b, Some(0), 503..12603, Action::Normalize(-24.))
        .unwrap()
        .run(&AtomicBool::new(false))
        .unwrap()
        .command(&s)
        .unwrap();
    s.apply(command).unwrap();
    let actual = tracknest::device::rehearse(&s.p, RATE, 199).unwrap();
    let mut peak = 0_f32;
    for (i, x) in actual.iter().enumerate() {
        if (503..12603).contains(&i) {
            peak = peak.max(x[0].abs());
        } else {
            assert_eq!(x[0], wet[i][0]);
        }
        assert_eq!(x[1], wet[i][1]);
    }
    assert!(
        (peak - 10_f32.powf(-24. / 20.)).abs() < 1e-6,
        "measured {peak}"
    );
}
#[test]
fn transcription_analyses_the_cleaned_take_and_keeps_the_original_source_reference() {
    use tracknest::capture::analyse_block;
    let (mut s, b) = source();
    edit(&mut s, b, None, room(18)).unwrap();
    let wet = s.p.media[s.p.blocks[&b].input_source().unwrap()].clone();
    let other = s.p.add_audio("Reference", wet).unwrap();
    let analyse =
        |id| analyse_block(&s.p, id, 0, "classic-keys", 1, &AtomicBool::new(false)).unwrap();
    let actual = analyse(b);
    let expected = analyse(other);
    assert_eq!(actual.source(), s.p.blocks[&b].source());
    let Kind::Notes { notes, .. } = actual.kind else {
        panic!()
    };
    let Kind::Notes { notes: truth, .. } = expected.kind else {
        panic!()
    };
    assert!(!truth.is_empty());
    assert!(notes == truth, "Transcription measured the dry recording");
    edit(&mut s, b, None, None).unwrap();
    assert_eq!(s.p.media.len(), 2);
    assert!(audio(&s.p, other) != audio(&s.p, b));
}
#[test]
fn extraction_and_matching_split_rejoin_keep_reduction_but_reject_an_incompatible_pair() {
    use tracknest::channels::Action;
    let (mut s, b) = source();
    edit(&mut s, b, Some(0), room(12)).unwrap();
    let left = s
        .apply(Command::Channels {
            block: b,
            action: Action::Split,
        })
        .unwrap();
    let right = *s.p.blocks.keys().find(|k| **k != b && **k != left).unwrap();
    let joined = s
        .apply(Command::Channels {
            block: left,
            action: Action::Join(right),
        })
        .unwrap();
    assert!(audio(&s.p, b) == audio(&s.p, joined));
    edit(&mut s, right, Some(1), room(9)).unwrap();
    assert!(s
        .apply(Command::Channels {
            block: left,
            action: Action::Join(right)
        })
        .is_err());
    assert!(edit(&mut s, left, Some(1), room(8)).is_err());
    assert!(audio(&s.p, b) == audio(&s.p, joined));
}
