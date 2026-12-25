use std::fs;

use std::sync::atomic::AtomicBool;
use tracknest::{commands::*, project::*, song, storage::*};

#[path = "../src/scratch.rs"]
mod scratch;
use scratch::{dir, Scratch};
mod scratch_contract {
    use super::*;

    #[test]
    fn only_the_finished_tests_own_outputs_are_reclaimed() {
        let root = dir("scratch-contract");
        let old = root.join("untouched");
        fs::create_dir(&old).unwrap();
        let existing = old.join("earlier.wav");
        fs::write(&existing, b"earlier").unwrap();
        assert!(Scratch::claim(old).is_err());

        let completed = root.join("pass");
        {
            let temp = Scratch::claim(completed.clone()).unwrap();
            fs::write(temp.join("generated.wav"), b"new").unwrap();
        }
        assert!(!completed.exists());
        let failed = root.join("failure");
        let result = std::panic::catch_unwind(|| {
            let temp = Scratch::claim(failed.clone()).unwrap();
            fs::write(temp.join("evidence"), b"keep").unwrap();
            panic!("simulate a failing test");
        });
        assert!(result.is_err());
        assert_eq!(fs::read(failed.join("evidence")).unwrap(), b"keep");
        assert_eq!(fs::read(existing).unwrap(), b"earlier");
    }
}

fn vocal() -> (Session, Id, Id) {
    let mut s = Session::new();
    let id = s
        .transaction(|p| {
            let b = p.add_audio("Original", Asset::mono(vec![0.4; 44100], 44100)?)?;
            let t = p.add_track(0, "Vocal")?;
            p.place(t, b, BAR)
        })
        .unwrap();
    let copy = s
        .apply(Command::Copy {
            clip: id,
            deep: true,
            at: 2 * BAR,
        })
        .unwrap();
    (s, id, copy)
}
#[test]
fn portable_groups_audio_anchors_and_deep_copy() {
    let (mut s, a, c) = vocal();
    let link = s
        .apply(Command::Copy {
            clip: a,
            deep: false,
            at: 3 * BAR,
        })
        .unwrap();
    let group = s
        .apply(Command::Group {
            clips: vec![a, c],
            name: "Voices".into(),
        })
        .unwrap();
    let dupe = s
        .apply(Command::Copy {
            clip: group,
            deep: true,
            at: 5 * BAR,
        })
        .unwrap();
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();
    assert_eq!(s.p.clip(group).unwrap().locks[&format!("/{a}")], 120000);
    assert_eq!(s.p.start(s.p.clip(link).unwrap()), 360000);
    let original = s.p.clip(group).unwrap().block;
    let fork = s.p.clip(dupe).unwrap().block;
    let d = dir("portable");
    let first = d.join("old.nest");
    let second = d.join("moved").join("New song.nest");
    save(&s.p, &first).unwrap();
    assert!(
        fs::metadata(&first).unwrap().len() < 390000,
        "One embedded copy only"
    );
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::rename(&first, &second).unwrap();
    let p = open(&second).unwrap();
    assert_eq!(p.tracks, s.p.tracks);
    assert_eq!(p.blocks, s.p.blocks);
    assert_eq!(p.clip(link).unwrap().block, p.clip(a).unwrap().block);
    assert_ne!(p.clip(a).unwrap().block, p.clip(c).unwrap().block);
    assert_ne!(
        p.tracks_in(original).unwrap()[0].clips[0].block,
        p.tracks_in(fork).unwrap()[0].clips[0].block
    );
    assert_eq!(p.media.len(), 1);
    let asset = p.media.values().next().unwrap();
    assert!(matches!(&asset.data, Content::Indexed { .. }));
    let mut reader = asset.reader().unwrap();
    assert_eq!(reader.get(40000).unwrap(), [0.4, 0.4]);
    assert_eq!(reader.get(2).unwrap(), [0.4, 0.4]);
}
#[test]
fn save_backup_cancel_and_damaged_sources() {
    let (mut s, _, _) = vocal();
    let temp = dir("save");
    let file = temp.join("A.nest");
    save(&s.p, &file).unwrap();
    let original = fs::read(&file).unwrap();
    s.apply(Command::Name("Changed".into())).unwrap();
    assert!(save_checked(&s.p, &file, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read(&file).unwrap(), original);
    save(&s.p, &file).unwrap();
    assert_eq!(fs::read(backup_path(&file)).unwrap(), original);
    assert_eq!(open(&file).unwrap().name, "Changed");
    let mut bytes = fs::read(&file).unwrap();
    let i = bytes.len() - 4;
    bytes[i] ^= 1;
    fs::write(&file, &bytes).unwrap();
    let offline = open(&file).unwrap();
    assert_eq!(offline.offline_count(), 1);
    assert!(save(&offline, &file).is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    fs::write(&file, &bytes[..80]).unwrap();
    assert!(open(&file).is_err());
    let mut bad = original.clone();
    bad[50] ^= 64;
    fs::write(&file, bad).unwrap();
    assert!(open(&file).is_err());
    assert_eq!(open(&backup_path(&file)).unwrap().name, "Untitled");
}
#[test]
fn legacy_open_save_as_is_non_destructive() {
    let d = dir("legacy");
    let first = d.join("song.looproom");
    let converted = d.join("converted.nest");
    let mut old = song::Song::demo();
    old.parts[0].voice = Some(song::Clip::new(vec![0.2; 48000], 48000));
    let bytes = old.encode().unwrap();
    fs::write(&first, &bytes).unwrap();
    let p = open(&first).unwrap();
    assert!(p.legacy);
    assert_eq!(p.tracks.len(), 6);
    assert_eq!(p.tracks[5].clips.len(), 2);
    assert_eq!(p.tracks[5].clips[0].block, p.tracks[5].clips[1].block);
    assert!(save(&p, &first).is_err());
    assert_eq!(fs::read(&first).unwrap(), bytes);
    save(&p, &converted).unwrap();
    let v = open(&converted).unwrap();
    assert_eq!(v.blocks, p.blocks);
    assert_eq!(v.frame(v.length(0)), 480000);
}
#[test]
fn wav_stereo_and_invalid_input() {
    let temp = dir("wave");
    let path = temp.join("two.wav");
    let mut w = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..4410 {
        w.write_sample(16384i16).unwrap();
        w.write_sample(-8192i16).unwrap();
    }
    w.finalize().unwrap();
    let a = Asset::wav(&path).unwrap();
    assert_eq!(a.rate, 44100);
    assert_eq!(a.channels, 2);
    assert_eq!(a.reader().unwrap().get(4300).unwrap(), [0.5, -0.25]);
    assert!(Asset::mono(vec![f32::NAN], 48000).is_err());
    assert!(Asset::mono(vec![], 48000).is_err());
}

#[test]
fn nest_must_be_identified_by_content_and_interim_tracknest_is_import_only() {
    let d = dir("nest");
    let p = Project::new();
    let song = d.join("First song.nest");
    save(&p, &song).unwrap();
    let interim = d.join("First song.tracknest");
    fs::copy(&song, &interim).unwrap();
    let bytes = fs::read(&interim).unwrap();
    let read = open(&interim).unwrap();
    assert_eq!(read.id, p.id);
    assert!(save(&read, &interim).is_err());
    assert_eq!(fs::read(&interim).unwrap(), bytes);
    let foreign = d.join("Slabsmith.nest");
    for original in [
        b"Independent application document".as_slice(),
        b"ABC".as_slice(),
        b"".as_slice(),
    ] {
        fs::write(&foreign, original).unwrap();
        let m = open(&foreign).unwrap_err();
        assert!(
            m.contains("Tracknest") && m.contains("another application"),
            "{m}"
        );
        assert!(save(&p, &foreign).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), original);
    }
}

#[test]
fn conversion_keeps_untriggered_hums_and_chops_without_playing_them() {
    let mut old = song::Song::blank();
    old.parts[0].source[1] = Some(song::Clip::new(vec![0.13; 8000], 8000));
    old.parts[0].source[2] = Some(song::Clip::new(vec![0.23; 8000], 8000));
    old.parts[0].chop = Some(song::Clip::new(vec![0.33; 8000], 8000));
    let temp = dir("unplaced-legacy");
    let legacy = temp.join("Original.looproom");
    let bytes = old.encode().unwrap();
    fs::write(&legacy, &bytes).unwrap();
    let p = open(&legacy).unwrap();
    assert_eq!(p.media.len(), 3);
    assert_eq!(
        p.blocks
            .values()
            .filter(|b| b.is_audio() && p.uses(b.id) == 0)
            .count(),
        3
    );
    assert!(
        p.tracks[1].clips.is_empty()
            && p.tracks[2].clips.is_empty()
            && p.tracks[4].clips.is_empty()
    );
    let temp = dir("unused");
    let doc = temp.join("Keep.nest");
    save(&p, &doc).unwrap();
    let reopened = open(&doc).unwrap();
    assert_eq!(reopened.blocks, p.blocks);
    assert_eq!(reopened.offline_count(), 0);
    assert_eq!(fs::read(&legacy).unwrap(), bytes);
    let mut peaks = vec![];
    for b in reopened.blocks.values().filter(|b| b.is_audio()) {
        let asset = &reopened.media[b.source().unwrap()];
        assert_eq!(asset.hash().unwrap(), b.source().unwrap());
        let q =
            tracknest::formats::isolated_project(&reopened, &Placement::new(1, b.id, 0)).unwrap();
        let mut r = tracknest::render::Renderer::isolated(&q, 0).unwrap();
        let pair = r.next_frame().unwrap();
        assert!(pair[0] > 0.01);
        peaks.push((asset.reader().unwrap().get(500).unwrap()[0] * 100.).round() as usize);
    }
    peaks.sort();
    assert_eq!(peaks, vec![13, 23, 33]);
}
#[test]
fn stale_saves_recoveries_and_deleted_originals_are_protected() {
    let root = dir("writers");
    let doc = root.join("Two windows.nest");
    save(&Project::new(), &doc).unwrap();
    let mut a = open(&doc).unwrap();
    let mut b = open(&doc).unwrap();
    a.name = "Window A".into();
    b.name = "Window B".into();
    save(&a, &doc).unwrap();
    let good = fs::read(&doc).unwrap();
    let previous = fs::read(backup_path(&doc)).unwrap();
    assert!(
        save(&b, &doc).is_err(),
        "A stale window overwrote a newer project"
    );
    assert_eq!(good, fs::read(&doc).unwrap());
    assert_eq!(previous, fs::read(backup_path(&doc)).unwrap());
    let auto = autosave_path(&doc);
    save(&a, &auto).unwrap();
    assert!(
        save(&b, &auto).is_err(),
        "A stale autosave replaced the other window's recovery"
    );
    let recovery = fs::read(&auto).unwrap();
    let mut reopened = open(&doc).unwrap();
    assert!(
        save(&reopened, &auto).is_err(),
        "Opening the normal file must not overwrite an unseen recovery"
    );
    assert_eq!(recovery, fs::read(&auto).unwrap());
    reopened.name = "Manual edit".into();
    save(&reopened, &doc).unwrap();
    assert!(
        save(&reopened, &auto).is_err(),
        "An ordinary save silently became consent to discard a protected recovery"
    );
    assert_eq!(recovery, fs::read(&auto).unwrap());
    fs::rename(&doc, root.join("Moved.nest")).unwrap();
    assert!(
        save(&a, &doc).is_err(),
        "A moved document was silently re-created"
    );
    assert!(!doc.exists());
    save(&b, &root.join("Keep B.nest")).unwrap();
}
#[test]
fn concurrent_new_saves_never_replace_another_project() {
    let temp = dir("parallel");
    let doc = std::sync::Arc::new(temp.join("Same name.nest"));
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let jobs = (0..4)
        .map(|i| {
            let barrier = barrier.clone();
            let doc = doc.clone();
            std::thread::spawn(move || {
                let mut p = Project::new();
                p.name = format!("Song {i}");
                barrier.wait();
                save(&p, &doc).is_ok()
            })
        })
        .collect::<Vec<_>>();
    let wins = jobs
        .into_iter()
        .map(|j| usize::from(j.join().unwrap()))
        .sum::<usize>();
    assert_eq!(wins, 1);
    open(&doc).unwrap();
}

#[cfg(windows)]
#[test]
fn indexed_audio_is_read_only_until_closed_and_still_allows_safe_save() {
    use std::os::windows::fs::OpenOptionsExt;
    let (s, _, _) = vocal();
    let temp = dir("readonly");
    let doc = temp.join("Held.nest");
    save(&s.p, &doc).unwrap();
    let mut loaded = open(&doc).unwrap();
    let prior = fs::read(&doc).unwrap();
    assert!(
        fs::OpenOptions::new().write(true).open(&doc).is_err(),
        "An in-place writer could alter already verified samples"
    );
    let locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&doc)
        .unwrap();
    loaded.name = "New name".into();
    assert!(save(&loaded, &doc).is_err());
    assert_eq!(fs::read(&doc).unwrap(), prior);
    drop(locked);
    save(&loaded, &doc).unwrap();
    assert_eq!(open(&doc).unwrap().name, "New name");
    assert_eq!(fs::read(backup_path(&doc)).unwrap(), prior);
    let mut r = loaded.media.values().next().unwrap().reader().unwrap();
    assert_eq!(r.get(30000).unwrap(), [0.4, 0.4]);
}

#[test]
fn opened_session_can_autosave_after_a_prior_clean_save_and_reopen() {
    let temp = dir("rolling");
    let doc = temp.join("Autosave.nest");
    let mut s = Session::new();
    save(&s.p, &doc).unwrap();
    let auto = autosave_path(&doc);
    s.apply(Command::Name("Take one".into())).unwrap();
    save(&s.p, &auto).unwrap();
    save(&s.p, &doc).unwrap();
    let mut b = Session::from_project(open(&doc).unwrap());
    b.apply(Command::Name("Take two".into())).unwrap();
    save(&b.p, &auto).unwrap();
    save(&b.p, &doc).unwrap();
    b.undo();
    save(&b.p, &doc).unwrap();
    assert_eq!(open(&doc).unwrap().name, "Take one");
}

#[test]
fn regrouping_inside_a_repeated_verse_preserves_each_dry_take_sample() {
    let (mut s, a, b) = vocal();
    let group = |s: &mut Session, clips: Vec<Id>| {
        s.apply(Command::Group {
            clips,
            name: "Section".into(),
        })
        .unwrap()
    };
    let first = group(&mut s, vec![a, b]);
    let last = s
        .apply(Command::Copy {
            clip: first,
            at: 4 * BAR,
            deep: false,
        })
        .unwrap();
    s.apply(Command::Tempo { at: 0, bpm: 120000 }).unwrap();

    let verify = |p: &Project, path: &str| {
        for (root, frame) in [(first, 120000), (last, 480000)] {
            let anchors = &p.clip(root).unwrap().locks;
            assert_eq!(anchors.len(), 2);
            assert_eq!(
                anchors[path], frame,
                "nested take moved in occurrence {root}"
            );
            assert_eq!(anchors[&format!("/{b}")], frame + 120000);
        }
    };
    verify(&s.p, &format!("/{a}"));
    let inner = group(&mut s, vec![a]);
    let subpath = format!("/{inner}/{a}");
    verify(&s.p, &subpath);
    let outer = group(&mut s, vec![inner]);
    let path = format!("/{outer}{subpath}");
    verify(&s.p, &path);
    assert!(s.undo());
    verify(&s.p, &subpath);
    assert!(s.redo());
    verify(&s.p, &path);
    let temp = dir("regroup");
    let doc = temp.join("Refrain.nest");
    save(&s.p, &doc).unwrap();
    let reopened = open(&doc).unwrap();
    verify(&reopened, &path);
    let mut r = tracknest::render::Renderer::new(&reopened, 0).unwrap();
    let mut audio = vec![[0.; 2]; 648000];
    r.fill(&mut audio).unwrap();
    for at in [120000, 240000, 480000, 600000] {
        assert_eq!(audio[at - 1], [0.; 2]);
        assert!(audio[at][0] > 0.01);
        assert!(audio[at + 47998][1] > 0.01);
    }
    let mut restored = Session::from_project(reopened);
    restored
        .apply(Command::Move {
            track: restored.p.owner(last).unwrap().id,
            clip: last,
            at: 8 * BAR,
        })
        .unwrap();
    assert_eq!(restored.p.clip(first).unwrap().locks[&path], 120000);
    assert_eq!(restored.p.clip(last).unwrap().locks[&path], 768000);
    assert_eq!(
        restored.p.clip(last).unwrap().locks[&format!("/{b}")],
        864000
    );
}
