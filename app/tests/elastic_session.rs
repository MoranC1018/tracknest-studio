use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
use tracknest::{
    capture,
    channels::Action,
    commands::*,
    elastic::{Plan, Settings},
    formats::{self, Output},
    project::*,
    render::Renderer,
    storage,
};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("Tracknest-pitch-{}", Project::new().id));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn song() -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let rate = 44100;
    let pcm = (0..rate * 2)
        .map(|i| {
            let x = (std::f64::consts::TAU * 220. * i as f64 / rate as f64).sin() as f32;
            [0.4 * x, 0.2 * x]
        })
        .collect();
    let id = p
        .add_audio("Vocal", Asset::pcm(pcm, rate, 2).unwrap())
        .unwrap();
    let mut s = Session::from_project(p);
    let clip = s
        .apply(Command::PlaceAudio {
            block: id,
            frame: 90017,
            trim: 0,
        })
        .unwrap();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    (s, id, clip)
}
fn change(s: &mut Session, id: Id, fx: Settings) -> Result<Id> {
    let cmd = Plan::new(s, id, fx)?
        .run(&AtomicBool::new(false))?
        .command(s)?;
    s.apply(cmd)
}
fn printed(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut dst = vec![[0.; 2]; r.end as usize];
    r.fill(&mut dst).unwrap();
    dst
}
#[test]
fn fit_four_beats_across_a_tempo_change_then_reopen_at_a_new_path() {
    let root = Folder::new();
    let (mut s, id, clip) = song();
    let origin = s.p.clone();
    let initial = printed(&s.p);
    let a = root.0.join("Source.nest");
    storage::save(&origin, &a).unwrap();
    let bytes = fs::read(&a).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN02");
    let settings = Settings::fit_beats(&s.p, id, PPQ * 3, 4, 300).unwrap();
    assert_eq!(settings.length, 1.0625);
    assert_eq!(settings.cents, 300);
    assert!(Settings::fit_beats(&s.p, id, PPQ * 3, 0, 0).is_err());
    assert!(Settings::fit_beats(&s.p, id, PPQ * 3, 24, 0).is_err());
    change(&mut s, id, settings).unwrap();
    assert_eq!(s.p.start(s.p.clip(clip).unwrap()), 90017);
    assert_eq!(s.p.song_frames(), 192017);
    let shifted = printed(&s.p);
    assert!(shifted != initial);
    let new = root.0.join("Tuned.nest");
    storage::save(&s.p, &new).unwrap();
    let dir = root.0.join("Elsewhere");
    fs::create_dir(&dir).unwrap();
    let moved = dir.join("Moved.nest");
    fs::rename(&new, &moved).unwrap();
    let raw = fs::read(&moved).unwrap();
    assert_eq!(&raw[..8], b"TRACKN08");
    assert!(raw.len() < bytes.len() + 4000);
    let loaded = storage::open(&moved).unwrap();
    assert_eq!(loaded.media.len(), 1);
    assert_eq!(loaded.media.keys().next(), origin.media.keys().next());
    assert_eq!(loaded.blocks, s.p.blocks);
    assert_eq!(loaded.tracks, s.p.tracks);
    assert!(shifted == printed(&loaded));
    let stop = AtomicBool::new(false);
    let dir = root.0.join("Clips");
    formats::export_selected(
        &loaded,
        &dir,
        Output::Blocks,
        &[vec![clip]],
        false,
        0,
        &stop,
    )
    .unwrap();
    let m: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let item = &m["files"][0];
    assert_eq!(
        item["source_region"]["time_pitch"],
        json!({"cents":300,"length":1.0625})
    );
    assert_eq!(item["start_frame"], 90017);
    assert_eq!(item["frames"], 102000);
    let mut again = Session::from_project(loaded);
    change(&mut again, id, Settings::default()).unwrap();
    assert!(printed(&again.p) == initial);
    storage::save(&again.p, &moved).unwrap();
    assert_eq!(&fs::read(&moved).unwrap()[..8], b"TRACKN02");
    assert!(fs::read(storage::backup_path(&moved)).unwrap() == raw);
    assert!(fs::read(a).unwrap() == bytes);
}
#[test]
fn linked_repeats_follow_edits_but_deep_group_copies_are_independent_after_reopen() {
    let root = Folder::new();
    let (mut s, id, clip) = song();
    let verse = s
        .apply(Command::Group {
            clips: vec![clip],
            name: "Verse".into(),
        })
        .unwrap();
    let linked = s
        .apply(Command::Copy {
            clip: verse,
            deep: false,
            at: 2 * BAR,
        })
        .unwrap();
    let a = Settings {
        length: 1.15,
        cents: 400,
    };
    change(&mut s, id, a).unwrap();
    let def = s.p.clip(verse).unwrap().block;
    assert_eq!(s.p.clip(linked).unwrap().block, def);
    let key = format!("/{clip}");
    let anchor = s.p.clip(linked).unwrap().locks[&key];
    let fork = s.isolate(linked).unwrap();
    let unique = s.p.clip(fork).unwrap();
    let forked = &s.p.tracks_in(unique.block).unwrap()[0].clips[0];
    assert_ne!(forked.block, id);
    assert_eq!(unique.locks[&format!("/{}", forked.id)], anchor);
    let forked_id = forked.block;
    let fresh = Settings {
        length: 0.9,
        cents: -255,
    };
    change(&mut s, forked_id, fresh).unwrap();
    s.undo();
    assert_eq!(s.p.blocks[&forked_id].time_pitch(), a);
    s.redo();
    let path = root.0.join("Verses.nest");
    storage::save(&s.p, &path).unwrap();
    let p = storage::open(&path).unwrap();
    assert_eq!(p.blocks[&id].time_pitch(), a);
    assert_eq!(p.blocks[&forked_id].time_pitch(), fresh);
    assert_eq!(p.media.len(), 1);
    assert_eq!(p.tracks, s.p.tracks);
    assert!(printed(&p) == printed(&s.p));
}
#[test]
fn an_edited_source_preserves_input_edits_and_transcription_hears_the_real_performance() {
    let (mut s, id, _) = song();
    let mut block = s.p.blocks[&id].clone();
    let r = block.route_mut().unwrap();
    r.inputs[0].mute = true;
    r.inputs[1].db = -3.;
    s.apply(Command::Edit(block)).unwrap();
    let transcribe = |p: &Project| {
        capture::analyse_block(p, id, 0, "soft-keys", 0, &AtomicBool::new(false)).unwrap()
    };
    let before = transcribe(&s.p);
    let settings = Settings {
        length: 1.2,
        cents: 600,
    };
    change(&mut s, id, settings).unwrap();
    assert_eq!(before, transcribe(&s.p));
    let original = printed(&s.p);
    assert!(original.iter().all(|v| v[0] == 0.) && original.iter().any(|v| v[1] > 0.08));
    let left = s
        .apply(Command::Channels {
            block: id,
            action: Action::Split,
        })
        .unwrap();
    let right = left + 1;
    assert!(s.p.blocks[&left].can_join(&s.p.blocks[&right]));
    change(
        &mut s,
        right,
        Settings {
            length: 1.2,
            cents: 470,
        },
    )
    .unwrap();
    assert!(s
        .apply(Command::Channels {
            block: left,
            action: Action::Join(right)
        })
        .is_err());
    s.undo();
    let joined = s
        .apply(Command::Channels {
            block: left,
            action: Action::Join(right),
        })
        .unwrap();
    assert_eq!(s.p.blocks[&joined].time_pitch(), settings);
    assert_eq!(s.p.blocks[&joined].source(), s.p.blocks[&id].source());
}
#[test]
fn edited_times_must_fit_the_existing_slice_and_work_from_unprocessed_duration() {
    let (mut s, id, clip) = song();
    let mut part = s.p.clip(clip).unwrap().clone();
    part.offset = 42420;
    part.span = Some(32109);
    s.apply(Command::Adjust(part)).unwrap();
    let rev = s.rev;
    let prior = s.p.blocks[&id].clone();
    let too_short = Settings::fit_frames(&s.p, id, 70123, 0).unwrap();
    assert!(change(&mut s, id, too_short)
        .unwrap_err()
        .contains("trimmed placement"));
    assert_eq!(s.rev, rev);
    assert_eq!(s.p.blocks[&id], prior);
    let target = Settings::fit_frames(&s.p, id, 81107, 22).unwrap();
    change(&mut s, id, target).unwrap();
    assert_eq!(s.p.blocks[&id].audio_frames(&s.p), Some(81107));
    let target = Settings::fit_frames(&s.p, id, 129911, 22).unwrap();
    change(&mut s, id, target).unwrap();
    assert_eq!(s.p.blocks[&id].audio_frames(&s.p), Some(129911));
    assert_eq!(s.p.song_frames(), 90017 + 32109);
}
#[test]
fn reject_older_header_or_mismatched_map_even_with_valid_manifest_digest() {
    let root = Folder::new();
    let (mut s, id, _) = song();
    change(
        &mut s,
        id,
        Settings {
            length: 1.5,
            cents: 700,
        },
    )
    .unwrap();
    let path = root.0.join("Vocal.nest");
    storage::save(&s.p, &path).unwrap();
    let raw = fs::read(&path).unwrap();
    let n = u64::from_le_bytes(raw[8..16].try_into().unwrap()) as usize;
    let v: serde_json::Value = serde_json::from_slice(&raw[48..48 + n]).unwrap();
    for (name, value) in [
        ("cents", json!(1201)),
        ("shifts", json!([1, 2, 3])),
        ("source", json!("missing")),
        ("length", json!(0)),
        ("attacks", json!([900, 119])),
        ("attacks", json!([188200])),
    ] {
        let mut corrupt = v.clone();
        let map = &mut corrupt["blocks"][id.to_string()]["kind"]["elastic"];
        assert!(map.is_object());
        map[name] = value;
        let body = serde_json::to_vec(&corrupt).unwrap();
        let file = root.0.join("Damaged.nest");
        let data = [
            b"TRACKN08".as_slice(),
            &(body.len() as u64).to_le_bytes(),
            &Sha256::digest(&body),
            &body,
            &raw[48 + n..],
        ]
        .concat();
        fs::write(&file, &data).unwrap();
        assert!(
            storage::open(&file).is_err(),
            "Unexpected acceptance for {name}"
        );
        assert!(data == fs::read(&file).unwrap());
    }
    let file = root.0.join("Older.nest");
    let mut inaccurate = raw.clone();
    inaccurate[..8].copy_from_slice(b"TRACKN07");
    fs::write(&file, &inaccurate).unwrap();
    assert!(storage::open(&file).unwrap_err().contains("header"));
    assert!(fs::read(&path).unwrap() == raw);
}
