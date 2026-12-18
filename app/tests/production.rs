use std::fs;
use std::sync::atomic::AtomicBool;
use tracknest::{commands::*, fixture, formats::*, project::*, render::*, storage};
#[path = "../src/scratch.rs"]
mod scratch;
fn scratch() -> scratch::Scratch {
    scratch::dir("production")
}
fn signal() -> Project {
    let mut p = Project::new();
    p.master_db = 0.;
    p.return_db = 0.;
    let b = p
        .add_audio("Signal", Asset::mono(vec![0.4; 44100], 44100).unwrap())
        .unwrap();
    let t = p.add_track(0, "Take").unwrap();
    p.place(t, b, 0).unwrap();
    p.tracks[0].mix.pan = -1.;
    p.tracks[0].mix.send = 0.25;
    p.refresh_locks(&Project::new());
    p
}
#[test]
fn musical_export_reopen_and_midi() {
    let p = fixture::ode().unwrap();
    let dir = scratch();
    let file = dir.join("Joy.nest");
    storage::save(&p, &file).unwrap();
    let p = storage::open(&file).unwrap();
    let mut r = Renderer::new(&p, 0).unwrap();
    assert_eq!(r.end, 864000);
    let mut small = vec![[0.; 2]; 48001];
    r.fill(&mut small).unwrap();
    let mut second = Renderer::new(&p, 0).unwrap();
    let mut other = vec![[0.; 2]; 48001];
    for block in other.chunks_mut(131) {
        second.fill(block).unwrap();
    }
    assert_eq!(small, other);
    assert!(small.iter().flatten().any(|x| x.abs() > 0.005));
    let master = dir.join("Joy.wav");
    let report = export(&p, &master, Output::Master, 0, &AtomicBool::new(false)).unwrap();
    assert_eq!(report.frames, 864000);
    assert!(report.peak > 0.02 && report.peak < 0.92);
    let reader = hound::WavReader::open(master).unwrap();
    assert_eq!(
        (
            reader.duration(),
            reader.spec().channels,
            reader.spec().bits_per_sample
        ),
        (864000, 2, 24)
    );
    let midi = dir.join("Joy.mid");
    write_midi(&p, &midi).unwrap();
    let q = read_midi(&midi).unwrap();
    assert_eq!(q.tempos, p.tempos);
    assert!(q.blocks.values().any(|b| b.notes_ref().len() == 30));
    assert!(q.media.is_empty());
}
#[test]
fn aligned_files_recombine_exactly_once_and_cancel_never_truncates() {
    let p = signal();
    let root = scratch();
    let folder = root.join("stems");
    let cancel = AtomicBool::new(false);
    export(&p, &folder, Output::Stems, 0, &cancel).unwrap();
    let mut readers: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .filter_map(|e| {
            let f = e.unwrap().path();
            (f.extension()?.to_str()? == "wav").then(|| hound::WavReader::open(f).unwrap())
        })
        .collect();
    assert_eq!(readers.len(), 2);
    assert!(readers.iter().all(|r| r.duration() == 48000));
    let mut r = Renderer::new(&p, 0).unwrap();
    for _ in 0..48000 {
        let f = r.next_frame().unwrap();
        for x in f {
            let sum = readers
                .iter_mut()
                .map(|w| w.samples::<f32>().next().unwrap().unwrap())
                .sum::<f32>();
            assert!((x - sum).abs() < 1e-6);
        }
    }
    let f = root.join("keep.wav");
    fs::write(&f, b"original").unwrap();
    assert!(export(&p, &f, Output::Master, 0, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read(f).unwrap(), b"original");
}
#[test]
fn group_as_file_or_exploded_with_manifest() {
    let mut s = Session::from_project(signal());
    let a = s.p.tracks[0].clips[0].id;
    let b = s
        .apply(Command::Copy {
            clip: a,
            deep: false,
            at: BAR,
        })
        .unwrap();
    s.apply(Command::Group {
        clips: vec![a, b],
        name: "Two takes".into(),
    })
    .unwrap();
    let root = scratch();
    let cancel = AtomicBool::new(false);
    for (fmt, n, name) in [(Output::Blocks, 1, "groups"), (Output::Explode, 2, "parts")] {
        let path = root.join(name);
        export(&s.p, &path, fmt, 0, &cancel).unwrap();
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(path.join("manifest.json")).unwrap()).unwrap();
        let files = data["files"].as_array().unwrap();
        assert_eq!(files.len(), n);
        if n == 2 {
            assert_eq!(files[1]["start_frame"], 120000);
            assert_eq!(files[0]["frames"], 48000);
        }
        for x in files {
            assert!(path.join(x["file"].as_str().unwrap()).exists())
        }
    }
}

#[test]
fn block_manifest_distinguishes_source_region_from_placement_trim() {
    let mut p = tracknest::fixture::ode().unwrap();
    let tmp = scratch();
    let root = tmp.join("pickup");
    let voice = p
        .tracks
        .iter_mut()
        .flat_map(|t| &mut t.clips)
        .find(|c| p.blocks[&c.block].name == "Dry pickup")
        .unwrap();
    voice.fade_in = 15000;
    voice.fade_out = 12000;
    export(&p, &root, Output::Blocks, 0, &AtomicBool::new(false)).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let c = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "Dry pickup")
        .unwrap();
    assert_eq!(c["source_region"]["start_frame"], 456000);
    assert_eq!(c["source_region"]["end_frame_exclusive"], 540000);
    assert_eq!(c["source_region"]["sample_rate"], 48000);
    assert_eq!(c["source_region"]["speed"], 1.0);
    assert_eq!(c["placement_trim"]["offset"], 0);
    assert_eq!(c["placement_trim"]["unit"], "project_frames");
    assert_eq!(c["fade_in_frames"], 15000);
    assert_eq!(c["fade_out_frames"], 12000);
}
