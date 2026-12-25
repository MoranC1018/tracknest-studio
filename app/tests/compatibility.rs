//! Portable session contract. Keep the old writer independent of current serde defaults.
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::atomic::AtomicBool};
use tracknest::{
    formats::{self, Output},
    project::*,
    render::Renderer,
    storage,
};
#[path = "../src/scratch.rs"]
mod scratch;

fn archive(path: &Path) {
    use serde_json::json;
    let mut samples = vec![0u8; 4800 * 4];
    samples[..4].copy_from_slice(&0.25f32.to_le_bytes());
    let mut hash = Sha256::new();
    hash.update(48000u32.to_le_bytes());
    hash.update(1u16.to_le_bytes());
    hash.update(4800u64.to_le_bytes());
    hash.update(&samples);
    let id = format!("{:x}", hash.finalize());
    let audio = |n| {
        json!({"id":n,"name":"Tap","length":960,"kind":
        {"type":"Audio","source":id,"from":0,"to":4800,"speed":1.0}})
    };
    let clip = |i, b, t, f| {
        json!({"id":i,"block":b,"at":t,"offset":0,"span":null,
        "gain":0.0,"pan":0.0,"mute":false,"fade_in":0,"fade_out":0,"locks":{"":f}})
    };
    let manifest = json!({
        "id":88,"next":7,"name":"Paper rhythm",
        "tempos":[{"at":0,"bpm":96000},{"at":3840,"bpm":120000}],
        "blocks":{"1":audio(1),"2":audio(2)},
        "tracks":[{"id":3,"name":"Drum","mix":{"db":0.0,"pan":0.0,"mute":false,
          "solo":false,"send":0.25,"polarity":false,"eq":[0.,0.,0.],"compression":false,
          "threshold":-18.0},"clips":[clip(4,1,0,0),clip(5,1,3840,120000),clip(6,2,5760,180000)]}],
        "media":{(id):{"frames":4800,"rate":48000,"channels":1}},
        "master_db":-6.0,"return_db":-6.0,"tonic":0,"minor":false,"legacy":false
    });
    let data = serde_json::to_vec(&manifest).unwrap();
    let mut bytes = b"TRACKN02".to_vec();
    bytes.extend((data.len() as u64).to_le_bytes());
    bytes.extend(Sha256::digest(&data));
    bytes.extend(data);
    bytes.extend(samples);
    fs::write(path, bytes).unwrap();
}
fn compare(path: &Path, root: &Path) {
    let original = fs::read(path).unwrap();
    let mut p = storage::open(path).unwrap();
    assert_eq!(p.offline_count(), 0);
    let mut before = Renderer::new(&p, 96000).unwrap();
    let n = before.end;
    assert!(p.all_tracks().all(|t| t.mix.reverb == 0.));
    // No reverb sends in the archive. Changing the room should upgrade the
    // portable representation while preserving every audible sample.
    p.effects.damping = 0.7;
    let new = root.join("Copy.nest");
    storage::save(&p, &new).unwrap();
    assert_eq!(&fs::read(&new).unwrap()[..8], b"TRACKN15");
    let folder = root.join("Moved");
    fs::create_dir(&folder).unwrap();
    let moved = folder.join("Recovered.nest");
    fs::rename(new, &moved).unwrap();
    let q = storage::open(&moved).unwrap();
    assert_eq!(q.offline_count(), 0);
    assert_eq!(
        serde_json::to_value(&p).unwrap(),
        serde_json::to_value(&q).unwrap()
    );
    let output = folder.join("Mix.wav");
    formats::export(&q, &output, Output::Float, 96000, &AtomicBool::new(false)).unwrap();
    let mut file = hound::WavReader::open(output).unwrap();
    assert_eq!(u64::from(file.duration()), n);
    let mut after = file.samples::<f32>();
    for i in 0..n {
        let v = before.next_frame().unwrap();
        assert_eq!(
            v,
            [
                after.next().unwrap().unwrap(),
                after.next().unwrap().unwrap()
            ],
            "sample {i}"
        );
    }
    assert!(after.next().is_none());
    assert_eq!(fs::read(path).unwrap(), original);
}
#[test]
fn older_embedded_media_keeps_linkage_and_absolute_locks_across_save_as_move_and_export() {
    let folder = scratch::dir("old-format");
    let path = folder.join("Older.nest");
    archive(&path);
    let mut p = storage::open(&path).unwrap();
    assert_eq!(p.media.len(), 1);
    let clips = &p.tracks[0].clips;
    assert_eq!(clips[0].block, clips[1].block);
    assert_ne!(clips[1].block, clips[2].block);
    assert_eq!(clips[2].locks[""], 180000);
    assert_eq!(p.frame(5760), 168000);
    compare(&path, &folder);
    let bytes = fs::read(&path).unwrap();
    p.effects.decay = 2.8;
    assert!(storage::save(&p, &path).unwrap_err().contains("Save As"));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(!storage::backup_path(&path).exists());
}
#[test]
fn future_formats_are_refused_before_manifest_decode_or_replacement() {
    let root = scratch::dir("future");
    let path = root.join("Example.nest");
    let p = Project::new();
    storage::save(&p, &path).unwrap();
    let b = b"TRACKN79unknown session body";
    fs::write(&path, b).unwrap();
    let error = storage::open(&path).unwrap_err();
    for text in [
        "79",
        &format!("up to {}", storage::LATEST),
        "lose",
        "unchanged",
    ] {
        assert!(error.contains(text), "{error}")
    }
    assert!(storage::save(&p, &path).is_err());
    assert!(storage::save(&p, &storage::autosave_path(&path)).is_err());
    assert!(!storage::backup_path(&path).exists());
    assert_eq!(fs::read(path).unwrap(), b);
}
#[test]
#[ignore = "Optional archives made by earlier Tracknest binaries"]
fn compare_archived_candidate_examples() {
    let base = std::env::var_os("TRACKNEST_OLD_EXAMPLES")
        .expect("Provide a directory of original synthetic .nest examples");
    let mut seen = std::collections::BTreeSet::new();
    for item in fs::read_dir(base).unwrap() {
        let p = item.unwrap().path();
        if p.extension().is_some_and(|x| x == "nest") {
            let tmp = scratch::dir("candidate-archive");
            let b = fs::read(&p).unwrap();
            let header = std::str::from_utf8(&b[..8]).unwrap();
            seen.insert(header.to_string());
            compare(&p, &tmp);
            println!("Matched {header} and all exported samples");
        }
    }
    for i in 2..=13 {
        assert!(seen.contains(&format!("TRACKN{i:02}")));
    }
}
