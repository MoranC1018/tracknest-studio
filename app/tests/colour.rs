use std::fs;
use tracknest::{project::*, render::Renderer, storage};
#[path = "../src/scratch.rs"]
mod scratch;

fn session(sound: &str, notes: Vec<Note>) -> Project {
    let mut p = Project::new();
    let b = p.add(Block::notes("Line", sound, BAR, notes));
    let t = p.add_track(0, "Instrument").unwrap();
    p.place(t, b, 0).unwrap();
    p
}
fn play(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut x = vec![[0.; 2]; r.end as usize];
    r.fill(&mut x).unwrap();
    x
}

#[test]
fn touching_solo_notes_slide_but_rests_and_chords_keep_separate_attacks() {
    let line = |len, extra: Option<Note>| {
        let mut notes = vec![Note::new(69, PPQ, PPQ), Note::new(57, 0, len)];
        notes.extend(extra);
        session("air-lead", notes)
    };
    let p = line(PPQ, None);
    let x = play(&p);
    let at = p.frame(PPQ) as usize;
    let rate = |start: usize| {
        x[start..start + 2400]
            .windows(2)
            .filter(|s| s[0][0] < 0. && s[1][0] >= 0.)
            .count()
    };
    assert!((10..=12).contains(&rate(at - 3600)));
    assert!((14..=19).contains(&rate(at + 8800)));
    assert!((21..=23).contains(&rate(at + 21000)));
    let energy = |z: &[[f32; 2]]| z.iter().map(|y| y[0] * y[0]).sum::<f32>();
    assert!(energy(&x[at..at + 500]) > energy(&x[at - 500..at]) * 0.30);
    let y = play(&line(PPQ / 4, None));
    let alone = play(&session("air-lead", vec![Note::new(69, PPQ, PPQ)]));
    assert!(y[at..] == alone[at..]);
    let first = play(&session("air-lead", vec![Note::new(57, 0, PPQ)]));
    for note in [
        Note::new(60, 0, PPQ),
        Note::new(65, PPQ, PPQ),
        Note::new(55, PPQ / 2, PPQ),
    ] {
        let poly = play(&line(PPQ, Some(note.clone())));
        // Render each contribution separately. Omitting just one member
        // of a chord could make the other two form a legitimate solo line.
        let third = play(&session("air-lead", vec![note]));
        for ch in 0..2 {
            let error = (0..poly.len())
                .map(|i| (poly[i][ch] - first[i][ch] - third[i][ch] - alone[i][ch]).abs())
                .fold(0., f32::max);
            assert!(error < 1e-5, "unwanted glide in a chord ({error})");
        }
    }
}
#[test]
fn legato_cut_releases_the_included_voice_and_the_next_note_stays_out() {
    use tracknest::{
        device::rehearse_excerpt,
        formats::{export_range, Excerpt, Output},
    };
    let p = session(
        "air-lead",
        vec![
            Note::new(57, 0, PPQ),
            Note::new(69, PPQ, PPQ),
            Note::new(66, PPQ * 2, PPQ),
        ],
    );
    let solo = session("air-lead", vec![Note::new(57, 0, PPQ)]);
    let span = Excerpt {
        start: 173,
        end: p.frame(PPQ),
    };
    let tail = 12000;
    let x = rehearse_excerpt(&p, span, tail, RATE, 173).unwrap();
    assert!(x == play(&solo)[span.start as usize..(span.end + tail) as usize]);
    let offset = (span.end - span.start) as usize;
    assert!(x[offset..offset + 120].iter().any(|s| s[0].abs() > 0.01));
    let root = scratch::dir("held");
    let path = root.join("Take.wav");
    export_range(
        &p,
        &path,
        Output::Float,
        span,
        tail,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    let samples = hound::WavReader::open(path)
        .unwrap()
        .samples::<f32>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert!(samples == x.as_flattened());
    let middle = Excerpt {
        start: p.frame(PPQ) + 1017,
        end: p.frame(PPQ * 2) + 437,
    };
    let mid = rehearse_excerpt(&p, middle, 0, RATE, 514).unwrap();
    assert!(mid == play(&p)[middle.start as usize..middle.end as usize]);
}
#[test]
fn picked_bass_and_live_drums_reopen_exactly_and_cannot_downgrade() {
    let dir = scratch::dir("new-kit");
    for id in [
        "live-snare",
        "loose-hat",
        "picked-bass",
        "stage-kick",
        "rim-click",
    ] {
        let original = dir.join(format!("old-{id}.nest"));
        let mut p = session(
            "air-lead",
            vec![Note::new(33, 0, PPQ), Note::new(37, PPQ, PPQ)],
        );
        storage::save(&p, &original).unwrap();
        let bytes = fs::read(&original).unwrap();
        assert_eq!(&bytes[..8], b"TRACKN21");
        p = storage::open(&original).unwrap();
        let b = p.add(Block::notes("Palette", id, BAR, vec![]));
        assert_eq!(storage::required_version(&p), 22);
        p.blocks.remove(&b);
        let block = p.tracks[0].clips[0].block;
        let Kind::Notes { preset, .. } = &mut p.blocks.get_mut(&block).unwrap().kind else {
            unreachable!()
        };
        *preset = id.into();
        assert!(storage::save(&p, &original).is_err());
        assert_eq!(fs::read(&original).unwrap(), bytes);
        let path = dir.join(format!("new-{id}.nest"));
        storage::save(&p, &path).unwrap();
        let restored = storage::open(&path).unwrap();
        let x = play(&p);
        assert!(x == play(&restored));
        assert!(x.iter().any(|s| s[0].abs() > 0.01));
        assert_eq!(
            x.iter().any(|s| (s[0] - s[1]).abs() > 0.001),
            matches!(id, "live-snare" | "loose-hat")
        );
        let mut data = fs::read(&path).unwrap();
        assert_eq!(&data[..8], b"TRACKN22");
        data[..8].copy_from_slice(b"TRACKN21");
        let wrong = dir.join(format!("wrong-{id}.nest"));
        fs::write(&wrong, data).unwrap();
        assert!(storage::open(&wrong).is_err());
    }
}

/// Exercise the built-in demo as an artist hears it and keep a disposable
/// float render when checking articulation by ear.
#[test]
fn live_demos_play_and_export_identically_after_a_seek_and_reopen() {
    use tracknest::{
        capture::audition_block,
        device::rehearse_window,
        formats::{export, Output},
    };
    let dir = scratch::dir("sound-check");
    for id in [
        "brass-saw",
        "drift-lead",
        "picked-bass",
        "live-snare",
        "loose-hat",
        "stage-kick",
        "rim-click",
    ] {
        let mut p = Project::new();
        let mut demo = audition_block(id).unwrap();
        let notes = demo.notes_mut().unwrap();
        if id == "picked-bass" {
            assert!(notes[0].key < 40 && notes[0].len == notes[1].at);
        } else {
            notes[0].velocity = 0.97;
            notes[1].velocity = 0.42;
        }
        let block = p.add(demo);
        let t = p.add_track(0, "Try it").unwrap();
        p.place(t, block, 0).unwrap();
        let path = dir.join(format!("{id}.nest"));
        storage::save(&p, &path).unwrap();
        let q = storage::open(&path).unwrap();
        let x = play(&q);
        let start = q.frame(PPQ + PPQ / 2) + 1657;
        let end = start + RATE as u64 / 3;
        let player = rehearse_window(&q, start..end, RATE, 367).unwrap();
        assert!(player == x[start as usize..end as usize]);
        let wav = dir.join(format!("{id}.wav"));
        export(
            &q,
            &wav,
            Output::Float,
            0,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
        let data = hound::WavReader::open(&wav)
            .unwrap()
            .samples::<f32>()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert!(data == x.as_flattened());
        if let Some(out) = std::env::var_os("TRACKNEST_LIVE_DEMOS") {
            let dest = std::path::PathBuf::from(out).join(format!("{id}.wav"));
            use std::io::Write;
            let mut f = std::fs::File::create_new(dest).unwrap();
            f.write_all(&fs::read(wav).unwrap()).unwrap();
        }
    }
}

#[test]
fn stereo_patches_keep_their_image_and_minimum_format_after_reopen() {
    let root = scratch::dir("colour");
    for sound in ["bright-upright", "air-clap", "unison-saw", "air-lead"] {
        let mut p = session(
            "paired-strings",
            vec![Note::new(62, 0, PPQ), Note::new(70, PPQ, PPQ)],
        );
        let source = root.join(format!("base-{sound}.nest"));
        storage::save(&p, &source).unwrap();
        let old = fs::read(&source).unwrap();
        p = storage::open(&source).unwrap();
        assert_eq!(storage::required_version(&p), 20);
        let b = p.add(Block::notes("Unplaced", sound, BAR, vec![]));
        assert_eq!(storage::required_version(&p), 21, "{sound}");
        p.blocks.remove(&b);
        let id = p.tracks[0].clips[0].block;
        let Kind::Notes { preset, .. } = &mut p.blocks.get_mut(&id).unwrap().kind else {
            unreachable!()
        };
        *preset = sound.into();
        assert!(storage::save(&p, &source).is_err());
        assert_eq!(fs::read(&source).unwrap(), old);
        let changed = root.join(format!("{sound}.nest"));
        storage::save(&p, &changed).unwrap();
        let q = storage::open(&changed).unwrap();
        let x = play(&q);
        assert!(x == play(&p));
        assert!(x.iter().any(|z| (z[0] - z[1]).abs() > 0.001));
        assert!(q.media.is_empty());
        let mut data = fs::read(&changed).unwrap();
        assert_eq!(&data[..8], b"TRACKN21");
        data[..8].copy_from_slice(b"TRACKN20");
        let wrong = root.join(format!("wrong-{sound}.nest"));
        fs::write(&wrong, data).unwrap();
        assert!(storage::open(&wrong).is_err());
    }
}

#[test]
fn filtered_leads_require_a_separate_compatible_save_even_in_the_bin() {
    let dir = scratch::dir("filtered");
    for id in ["brass-saw", "drift-lead"] {
        let old = dir.join(format!("previous-{id}.nest"));
        let line = vec![
            Note::new(60, 0, PPQ),
            Note::new(65, PPQ, PPQ),
            Note::new(62, PPQ * 2, PPQ),
        ];
        storage::save(&session("air-lead", line), &old).unwrap();
        let before = fs::read(&old).unwrap();
        let mut p = storage::open(&old).unwrap();
        let palette = p.add(Block::notes("Spare", id, BAR, vec![]));
        assert_eq!(storage::required_version(&p), 26);
        p.blocks.remove(&palette);
        assert_eq!(storage::required_version(&p), 21);
        let block = p.tracks[0].clips[0].block;
        let Kind::Notes { preset, notes, .. } = &mut p.blocks.get_mut(&block).unwrap().kind else {
            unreachable!()
        };
        *preset = id.into();
        notes[0].velocity = 0.38;
        notes[1].velocity = 0.93;
        notes[2].velocity = 0.58;
        assert!(storage::save(&p, &old).is_err());
        assert_eq!(fs::read(&old).unwrap(), before);
        let next = dir.join(format!("{id}.nest"));
        storage::save(&p, &next).unwrap();
        let restored = storage::open(&next).unwrap();
        let audio = play(&p);
        assert!(audio == play(&restored));
        let start = p.frame(PPQ) + 3193;
        let stop = start + 12481;
        let excerpt =
            tracknest::device::rehearse_window(&restored, start..stop, RATE, 227).unwrap();
        assert!(excerpt == audio[start as usize..stop as usize]);
        let mut data = fs::read(&next).unwrap();
        assert_eq!(&data[..8], b"TRACKN26");
        data[..8].copy_from_slice(b"TRACKN25");
        let wrong = dir.join(format!("mislabeled-{id}.nest"));
        fs::write(&wrong, data).unwrap();
        assert!(storage::open(&wrong).is_err());
    }
}
