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
