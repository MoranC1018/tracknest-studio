use super::*;
use crate::{commands::Session, render::Renderer, scratch, storage};
use std::path::Path;

fn note(path: &Path, frequency: f32, right: bool) {
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for n in 0..24000 {
        let v = ((n as f32 * frequency * std::f32::consts::TAU / 24000.).sin() * 16000.) as i16;
        w.write_sample(if right { 0 } else { v }).unwrap();
        w.write_sample(if right { v } else { 0 }).unwrap();
    }
    w.finalize().unwrap();
}
fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    (0..32000).map(|_| r.next_frame().unwrap()).collect()
}
fn route(spread_ms: i16) -> Project {
    let dir = scratch::dir("sample-keys");
    let files = [dir.join("Bell 60.wav"), dir.join("Bell 76.wav")];
    note(&files[0], 261.626, false);
    note(&files[1], 659.255, true);
    let mut p = Project::new();
    let sound = load(&mut p, &files, &AtomicBool::new(false)).unwrap();
    let mut b = Block::notes(
        "Keys",
        sound,
        BAR,
        vec![Note::new(76, 0, PPQ / 2), Note::new(60, 0, PPQ / 2)],
    );
    if let Kind::Notes { strum_ms, .. } = &mut b.kind {
        *strum_ms = spread_ms;
    }
    let id = p.add(b);
    let t = p.add_track(0, "Melody").unwrap();
    p.place(t, id, 0).unwrap();
    p
}

#[test]
fn pitch_and_colour_can_change_on_one_string_of_a_stereo_instrument() {
    let mut p = route(0);
    let dry = render(&p);
    let block = p.blocks.values_mut().next().unwrap();
    let settings = &mut block.notes_mut().unwrap()[1].playing;
    settings.cents = Some(500);
    settings.tone_db = Some(8);
    let heard = render(&p);
    assert!(heard.iter().zip(&dry).all(|(a, b)| a[1] == b[1]));
    let count = heard[..12000]
        .windows(2)
        .filter(|s| s[0][0] <= 0. && s[1][0] > 0.)
        .count();
    assert!(
        (86..=88).contains(&count),
        "{count} cycles in a quarter second"
    );
    let dir = scratch::dir("tuned-string");
    let path = dir.join("Chord.nest");
    storage::save(&p, &path).unwrap();
    assert!(render(&storage::open(&path).unwrap()) == heard);
    let playing = &mut p.tracks[0].clips[0].playing;
    playing.cents = Some(0);
    playing.tone_db = Some(0);
    assert!(render(&p) == dry);
}

#[test]
fn native_key_reads_exact_frames_including_silence_and_independent_attacks() {
    let mut data = vec![[0.; 2]; 33280];
    data[7][0] = 0.75;
    data[16385][1] = -0.55;
    data[32811] = [0.8, -0.3];
    let a = Asset::pcm(data.clone(), RATE, 2).unwrap();
    let mut source = SampleReader::new(&a, 1.).unwrap();
    for frame in [6, 7, 8, 16384, 16385, 16386, 32811, 9, 32810, 0] {
        assert_eq!(
            source.read(frame).unwrap(),
            data[frame as usize],
            "native frame {frame}"
        );
    }
    let mut pitched = SampleReader::new(&a, 0.5).unwrap();
    assert!(pitched.read(13).unwrap()[0].abs() > 0.2);
    assert_eq!(pitched.read(13).unwrap()[1], 0.);
}

#[test]
fn stereo_samples_strum_in_pitch_order_and_round_trip_without_source_files() {
    let p = route(30);
    let frames = render(&p);
    assert!(frames[10..1400].iter().any(|x| x[0].abs() > 0.05));
    assert!(frames[..1440].iter().all(|x| x[1] == 0.));
    assert!(frames[1440..2000].iter().any(|x| x[1].abs() > 0.05));
    let reversed = render(&route(-30));
    assert!(reversed[..1440].iter().all(|x| x[0] == 0.));
    assert!(reversed[..1440].iter().any(|x| x[1].abs() > 0.05));
    let dir = scratch::dir("sample-portable");
    let dest = dir.join("session.nest");
    storage::save(&p, &dest).unwrap();
    let mut bytes = std::fs::read(&dest).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN14");
    bytes[..8].copy_from_slice(b"TRACKN13");
    let wrong = dir.join("wrong.nest");
    std::fs::write(&wrong, bytes).unwrap();
    assert!(storage::open(&wrong).is_err());
    let loaded = storage::open(&dest).unwrap();
    assert_eq!(render(&loaded), frames);
    assert_eq!(loaded.media.len(), 2);
    let mut missing = loaded.clone();
    missing.media.clear();
    assert!(missing.validate().is_err());
}

#[test]
fn nearest_root_preserves_pitch_at_other_rates_and_releases_without_a_step() {
    let mut p = route(0);
    let notes = p.blocks.values_mut().next().unwrap().notes_mut().unwrap();
    notes.remove(0);
    notes[0].key = 64;
    let frames = render(&p);
    let crossings = frames[0..12000]
        .windows(2)
        .filter(|s| s[0][0] <= 0. && s[1][0] > 0.)
        .count();
    assert!((81..=84).contains(&crossings), "{crossings} crossings");
    assert!(frames.iter().all(|s| s[1] == 0.));
    assert!(frames[15000..15400].iter().any(|s| s[0].abs() > 0.01));
    assert!(frames[30000..].iter().all(|s| s[0].abs() < 0.001));
    p.blocks.values_mut().next().unwrap().notes_mut().unwrap()[0].velocity = 0.;
    assert!(render(&p).iter().all(|s| s == &[0., 0.]));
}

#[test]
fn importing_mapped_wavs_is_one_undoable_edit_and_fails_closed() {
    let dir = scratch::dir("sample-load");
    let a = dir.join("Keys 60.wav");
    let b = dir.join("Keys 63.wav");
    let c = dir.join("Keys 128.wav");
    let d = dir.join("Other 61.wav");
    for path in [&a, &b, &c, &d] {
        note(path, 440., false)
    }
    let mut session = Session::new();
    let mut read = |files: &[PathBuf], cancel| {
        session.transaction(|p| {
            load(p, files, &AtomicBool::new(cancel))?;
            Ok(0)
        })
    };
    assert!(read(&[a.clone(), a.clone()], false).is_err());
    assert!(read(&[a.clone(), d], false).is_err());
    assert!(read(&[c], false).is_err());
    assert!(read(std::slice::from_ref(&a), true).is_err());
    assert!(read(&[a, b], false).is_ok());
    assert_eq!(session.p.media.len(), 1);
    assert_eq!(session.p.sampled.len(), 1);
    assert!(session.undo());
    assert!(session.p.media.is_empty() && session.p.sampled.is_empty());
    assert!(!session.can_undo());
    assert!(session.redo());
    assert_eq!(session.p.sampled.len(), 1);
}
