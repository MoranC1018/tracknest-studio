//! Check the complete byte stream, tail and cancellation on generated audio.
use super::*;

#[test]
fn entire_track_passes_the_device_free_sink_without_copying_any_audio_or_path() {
    let dir = crate::scratch::dir("silent-delivery");
    let file = dir.join("Unpublished vocal.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&file, spec).unwrap();
    for i in 0..4411 {
        w.write_sample(if i == 0 || i == 4410 {
            20000_i16
        } else {
            (i % 4096) as i16
        })
        .unwrap();
        w.write_sample(-(i as i16)).unwrap();
    }
    w.finalize().unwrap();
    let original = fs::read(&file).unwrap();
    let report = dir.join("Playback.json");
    let started = std::time::Instant::now();
    verify_playback(&file, &report).unwrap();
    let text = fs::read_to_string(&report).unwrap();
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(d["clocked"], true);
    assert_eq!(d["devices_opened"], false);
    assert_eq!(d["undo_redo"], true);
    assert_eq!(d["source_rate"], 44100);
    assert_eq!(d["source_frames"], 4411);
    assert!(started.elapsed() >= std::time::Duration::from_secs(1));
    let r = &d["delivery"];
    assert_eq!(r["sample_rate"], 48000);
    assert_eq!(r["channels"], 2);
    assert_eq!(r["largest_buffer"], 480);
    let frames = r["delivered_frames"].as_u64().unwrap();
    assert_eq!(frames, d["arrangement_frames"].as_u64().unwrap() + 48000);
    assert_eq!(d["tail_frames"], 48000);
    let gaps = r["missing_frames"].as_u64().unwrap();
    assert_eq!(
        r["callbacks"].as_u64().unwrap() * 480,
        frames + r["end_padding"].as_u64().unwrap() + r["startup_silence"].as_u64().unwrap() + gaps
    );
    assert_eq!(d["stream_matches_offline"], gaps == 0);
    assert!(d["max_lateness_us"].is_number() && d["late_callbacks"].is_number());
    assert_eq!(d["period_us"], 10000);
    let late = d["late_callbacks"].as_u64().unwrap();
    let runs = d["late_runs"].as_u64().unwrap();
    let longest = d["longest_late_run"].as_u64().unwrap();
    if late == 0 {
        assert_eq!((runs, longest), (0, 0));
        assert!(d["first_late_callback"].is_null());
    } else {
        assert!((1..=late).contains(&runs) && (1..=late).contains(&longest));
        assert!(runs * longest >= late);
        let first = d["first_late_callback"].as_u64().unwrap();
        assert!((1..=r["callbacks"].as_u64().unwrap()).contains(&first));
    }
    assert!(d["clocked_ms"].as_u64().unwrap() >= 1000);
    for term in [
        "Unpublished",
        "wav",
        "sha256",
        "digest",
        "hash",
        "path",
        "filename",
    ] {
        assert!(!text.contains(term));
    }
    assert_eq!(original, fs::read(&file).unwrap());
    assert!(verify_playback(&file, &report).is_err());
    assert_eq!(text, fs::read_to_string(&report).unwrap());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
}
#[test]
fn bad_input_or_an_unsafe_destination_never_leaves_a_report() {
    let dir = crate::scratch::dir("silent-reject");
    let file = dir.join("Broken.wav");
    fs::write(&file, b"RIFF").unwrap();
    let path = dir.join("Empty.json");
    let wrong = dir.join("Report.mp3");
    assert!(verify_playback(&file, &path).is_err());
    assert!(verify_playback(&file, &wrong).is_err());
    assert!(verify_playback(&file, &file).is_err());
    assert!(!wrong.exists() && !path.exists());
    assert_eq!(b"RIFF", fs::read(file).unwrap().as_slice());
}
