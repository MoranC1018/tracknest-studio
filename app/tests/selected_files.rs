use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tracknest::{
    commands::*,
    formats::{self, Excerpt, Output},
    project::*,
    storage,
};

struct Files(PathBuf);
impl Files {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("Tracknest-items-{}", Project::new().id));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn info(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path.join("manifest.json")).unwrap()).unwrap()
}
fn wave(dir: &Path, item: &Value) -> Vec<[f32; 2]> {
    let mut r = hound::WavReader::open(dir.join(item["file"].as_str().unwrap())).unwrap();
    let pcm = r.samples::<f32>().map(|v| v.unwrap()).collect::<Vec<_>>();
    pcm.as_chunks::<2>().0.to_vec()
}
fn take(s: &mut Session, start: u64, v: f32) -> Id {
    let a = Asset::pcm(vec![[v, -0.5 * v]; 9600], RATE, 2).unwrap();
    let b = s.transaction(|p| p.add_audio("Voice", a)).unwrap();
    s.apply(Command::PlaceAudio {
        block: b,
        frame: start,
        trim: 0,
    })
    .unwrap()
}
fn feed(s: &mut Session, id: Id, mute: bool) {
    let mut c = s.p.clip(id).unwrap().clone();
    c.mute = mute;
    c.offset = 1200;
    c.span = Some(4701);
    c.fade_in = 12;
    c.fade_out = 48;
    c.gain = -6.0206;
    c.pan = -1.;
    s.apply(Command::Adjust(c)).unwrap();
}
fn render(
    p: &Project,
    dest: &Path,
    mode: Output,
    paths: &[Vec<Id>],
    audible: bool,
) -> Result<formats::Report> {
    formats::export_selected(p, dest, mode, paths, audible, 0, &AtomicBool::new(false))
}

#[test]
fn selecting_a_muted_alternate_requires_a_deliberate_override_and_preserves_the_project() {
    let root = Files::new();
    let mut s = Session::new();
    let main = take(&mut s, 120017, 0.6);
    let alt = take(&mut s, 120017, 0.25);
    feed(&mut s, alt, true);
    let original = s.p.tracks.clone();
    let original_hash =
        s.p.media
            .values()
            .map(|a| a.hash().unwrap())
            .collect::<Vec<_>>();
    let all = root.path("Everything");
    formats::export(&s.p, &all, Output::Blocks, 0, &AtomicBool::new(false)).unwrap();
    let m = info(&all);
    assert_eq!(m["version"], 2);
    assert_eq!(m["files"][0]["placements"][0], main);
    assert!(wave(&all, &m["files"][1]).iter().all(|v| *v == [0.; 2]));
    for play in [false, true] {
        let folder = root.path(if play { "Alternate" } else { "Muted" });
        let report = render(&s.p, &folder, Output::Blocks, &[vec![alt]], play).unwrap();
        assert_eq!((report.files, report.frames), (1, 4701));
        let m = info(&folder);
        assert_eq!(m["version"], 3);
        assert_eq!(m["scope"]["include_muted"], play);
        assert_eq!(m["scope"]["paths"][0][0], alt);
        let v = &m["files"][0];
        assert_eq!(v["muted"], true);
        assert_eq!(v["rendered_muted"], !play);
        assert_eq!(v["placements"][0], alt);
        assert_eq!(v["placement_trim"]["offset"], 1200);
        assert_eq!(v["start_frame"], 120017);
        assert_eq!(v["frames"], 4701);
        assert_eq!(v["fade_in_frames"], 12);
        assert_eq!(v["fade_out_frames"], 48);
        let data = wave(&folder, v);
        for (i, x) in data.iter().enumerate() {
            let gain = if play { 0.125 } else { 0. };
            let want = gain * (i as f32 / 12.).min(1.) * ((4700 - i) as f32 / 48.).min(1.);
            assert!(
                (x[0] - want).abs() < 0.000001 && x[1].abs() < 0.000001,
                "Unexpected sample at {i} {x:?}"
            );
        }
        assert_eq!(s.p.tracks, original);
        assert_eq!(
            s.p.media
                .values()
                .map(|a| a.hash().unwrap())
                .collect::<Vec<_>>(),
            original_hash
        );
    }
}

#[test]
fn the_same_nested_clip_from_two_linked_verses_keeps_separate_paths_and_audio_anchors() {
    let root = Files::new();
    let mut s = Session::new();
    let a = take(&mut s, 30_007, 0.5);
    let b = take(&mut s, 60_015, 0.3);
    let inner = s
        .apply(Command::Group {
            clips: vec![a, b],
            name: "Harmony".into(),
        })
        .unwrap();
    let first = s
        .apply(Command::Group {
            clips: vec![inner],
            name: "Verse".into(),
        })
        .unwrap();
    let second = s
        .apply(Command::Copy {
            clip: first,
            deep: false,
            at: 2 * BAR,
        })
        .unwrap();
    let lock = format!("/{inner}/{a}");
    let at = s.p.clip(second).unwrap().locks[&lock];
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    let save = root.path("Two sections.nest");
    storage::save(&s.p, &save).unwrap();
    let p = storage::open(&save).unwrap();
    let one = vec![second, inner, a];
    let span = formats::selected_bounds(&p, std::slice::from_ref(&one)).unwrap();
    assert_eq!(
        span,
        Excerpt {
            start: at,
            end: at + 9600
        }
    );
    let dir = root.path("Only the second voice");
    let output = render(&p, &dir, Output::Blocks, std::slice::from_ref(&one), false).unwrap();
    assert_eq!(output.files, 1);
    let m = info(&dir);
    let chosen = &m["files"][0];
    assert_eq!(chosen["placements"], serde_json::json!(one));
    assert_eq!(chosen["start_frame"], at);
    assert!(chosen["file"]
        .as_str()
        .unwrap()
        .starts_with(&format!("item-{second}-{inner}-{a}-block-")));
    assert_eq!(wave(&dir, chosen)[1], [0.5, -0.25]);
    let together = root.path("Both");
    let paths = vec![one.clone(), vec![first, inner, a]];
    assert_eq!(
        render(&p, &together, Output::Explode, &paths, false)
            .unwrap()
            .files,
        2
    );
    let m = info(&together);
    let files = m["files"].as_array().unwrap();
    assert_eq!(files[0]["start_frame"], 30007);
    assert_eq!(files[1]["start_frame"], at);
    assert_ne!(files[0]["file"], files[1]["file"]);
    assert_eq!(
        formats::selected_bounds(&p, &paths).unwrap(),
        Excerpt {
            start: 30007,
            end: at + 9600
        }
    );
    for (kind, name, count) in [
        (Output::Blocks, "Together", 1),
        (Output::Explode, "Children", 2),
    ] {
        let dir = root.path(name);
        assert_eq!(
            render(&p, &dir, kind, &[vec![second, inner]], false)
                .unwrap()
                .files,
            count
        );
        assert!(info(&dir)["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["placements"][0] == second && x["placements"][1] == inner));
    }
}

#[test]
fn group_render_preserves_muted_children_and_exploded_override_is_explicit() {
    let root = Files::new();
    let mut s = Session::new();
    let a = take(&mut s, 0, 0.2);
    let b = take(&mut s, 0, 0.6);
    let mut c = s.p.clip(b).unwrap().clone();
    c.mute = true;
    s.apply(Command::Adjust(c)).unwrap();
    let g = s
        .apply(Command::Group {
            clips: vec![a, b],
            name: "Main and safety".into(),
        })
        .unwrap();
    let mut group = s.p.clip(g).unwrap().clone();
    group.mute = true;
    s.apply(Command::Adjust(group)).unwrap();
    let dir = root.path("Group");
    assert_eq!(
        render(&s.p, &dir, Output::Blocks, &[vec![g]], true)
            .unwrap()
            .files,
        1
    );
    let item = &info(&dir)["files"][0];
    assert_eq!(wave(&dir, item)[0], [0.2, -0.1]);
    for (name, selection) in [
        ("Skip muted group", vec![g]),
        ("Skip muted parent", vec![g, a]),
    ] {
        let selected = root.path(name);
        render(&s.p, &selected, Output::Explode, &[selection], false).unwrap();
        let m = info(&selected);
        let first = &m["files"][0];
        assert!(
            wave(&selected, first).iter().all(|f| *f == [0.; 2]),
            "Explicitly muted group leaked its child"
        );
        assert_eq!(first["parent_muted"], true);
    }
    let all = root.path("All constituents");
    formats::export(&s.p, &all, Output::Explode, 0, &AtomicBool::new(false)).unwrap();
    assert!(wave(&all, &info(&all)["files"][0])
        .iter()
        .all(|f| *f == [0.; 2]));
    let parts = root.path("Parts");
    render(&s.p, &parts, Output::Explode, &[vec![g]], true).unwrap();
    let m = info(&parts);
    assert_eq!(wave(&parts, &m["files"][1])[0], [0.6, -0.3]);
    assert!(s.p.clip(g).unwrap().mute && s.p.clip(b).unwrap().mute);
}
#[test]
fn stale_or_ambiguous_selections_never_fall_back_to_everything_or_replace_a_destination() {
    let root = Files::new();
    let mut s = Session::new();
    let id = take(&mut s, 0, 0.1);
    let group = s
        .apply(Command::Group {
            clips: vec![id],
            name: "Solo".into(),
        })
        .unwrap();
    let new = root.path("Selected");
    for paths in [
        vec![],
        vec![vec![]],
        vec![vec![id]],
        vec![vec![group, 0]],
        vec![vec![group], vec![group]],
        vec![vec![group], vec![group, id]],
        vec![vec![group, id], vec![group, id, group]],
        vec![vec![group], vec![0]],
    ] {
        assert!(render(&s.p, &new, Output::Explode, &paths, true).is_err());
        assert!(!new.exists());
        assert!(formats::selected_bounds(&s.p, &paths).is_err());
    }
    assert!(render(&s.p, &new, Output::Stems, &[vec![group]], true).is_err());
    assert!(formats::export_selected(
        &s.p,
        &new,
        Output::Blocks,
        &[vec![group]],
        true,
        0,
        &AtomicBool::new(true)
    )
    .is_err());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    fs::create_dir(&new).unwrap();
    fs::write(new.join("keep"), b"test").unwrap();
    assert!(render(&s.p, &new, Output::Blocks, &[vec![group]], true).is_err());
    assert_eq!(fs::read(new.join("keep")).unwrap(), b"test");
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn a_muted_verse_keeps_the_same_early_locked_start_and_duration_as_its_active_file() {
    let root = Files::new();
    let mut s = Session::new();
    let a = take(&mut s, 240007, 0.35);
    let verse = s
        .apply(Command::Group {
            clips: vec![a],
            name: "Verse".into(),
        })
        .unwrap();
    let mut c = s.p.clip(verse).unwrap().clone();
    c.mute = true;
    s.apply(Command::Adjust(c)).unwrap();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 60000,
    })
    .unwrap();
    let paths = [vec![verse]];
    let span = formats::selected_bounds(&s.p, &paths).unwrap();
    assert_eq!(span.start, 240007);
    assert!(s.p.frame(s.p.clip(verse).unwrap().at) > span.start);
    for active in [false, true] {
        let dir = root.path(if active { "Dry" } else { "Muted" });
        let report = render(&s.p, &dir, Output::Blocks, &paths, active).unwrap();
        let entry = &info(&dir)["files"][0];
        assert_eq!(entry["start_frame"], span.start);
        assert_eq!(report.frames, span.end - span.start);
        assert_eq!(wave(&dir, entry)[1][0] > 0., active);
    }
}
