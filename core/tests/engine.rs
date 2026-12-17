mod common;
use common::voice;
use looproom_core::{quantize, suggest_chords, transcribe, Note};

#[test]
fn strong_second_harmonic_does_not_double_pitch() {
    for midi in [36, 43, 50, 57, 69, 78, 83] {
        let ns = transcribe(&voice(48000, &[(0., 0.44, midi)], 0.44, 0.), 48000);
        assert_eq!(
            ns.iter().map(|n| n.midi).collect::<Vec<_>>(),
            [midi],
            "{ns:?}"
        );
        assert!(ns[0].start < 0.045 && ns[0].end > 0.39);
        assert!((0.75..=1.).contains(&ns[0].confidence));
    }
}

#[test]
fn seconds_and_rearticulation_are_preserved_across_rates() {
    let parts = [(0.13, 0.37, 57), (0.37, 0.66, 60), (0.82, 1.08, 60)];
    for sr in [8000, 11025, 16000, 22050, 44100, 48000, 96000, 192000] {
        let ns = transcribe(&voice(sr, &parts, 1.25, 0.), sr);
        assert_eq!(ns.len(), 3, "{} Hz: {ns:?}", sr);
        for (&(on, off, pitch), n) in parts.iter().zip(ns.iter()) {
            assert_eq!(n.midi, pitch);
            assert!(
                (on - n.start).abs() < 0.055 && (off - n.end).abs() < 0.055,
                "{n:?}"
            );
        }
        assert!(ns[2].start - ns[1].end > 0.08 && ns[2].end <= 1.25);
    }
}

#[test]
fn moderate_vibrato_does_not_chop_a_sustained_note() {
    let ns = transcribe(&voice(44100, &[(0.10, 1.70, 61)], 1.9, 55.), 44100);
    assert_eq!(ns.len(), 1, "{ns:?}");
    assert_eq!(ns[0].midi, 61);
    assert!(ns[0].end - ns[0].start > 1.51);
}

#[test]
fn silence_noise_clicks_and_bad_inputs_are_not_notes() {
    let mut x = voice(24000, &[], 1., 0.);
    x[15500] = 0.88;
    x[842] = f32::NAN;
    x[926] = f32::INFINITY;
    assert!(transcribe(&x, 24000).is_empty());
    assert!(transcribe(&[0.0; 48000], 48000).is_empty());
    assert!(transcribe(&[0.1; 8000], 8000).is_empty());
    assert!(transcribe(&[], 48000).is_empty());
    for sr in [0, 1, 2000, u32::MAX] {
        assert!(transcribe(&x, sr).is_empty());
    }
}

#[test]
fn snapped_line_retains_a_leading_rest_and_never_zeros_note_lengths() {
    let notes = [
        Note {
            midi: 60,
            start: 0.23,
            end: 0.493,
            confidence: 0.95,
        },
        Note {
            midi: 63,
            start: 0.78,
            end: 0.794,
            confidence: 0.91,
        },
    ];
    let ns = quantize(&notes, 120., 4);
    assert_eq!((ns[0].step, ns[0].length, ns[0].midi), (2, 2, 60));
    assert_eq!((ns[1].step, ns[1].length, ns[1].confidence), (6, 1, 0.91));
    assert!(quantize(&notes, 0., 4).is_empty());
    assert!(quantize(&notes, 120., 0).is_empty());
    assert!(quantize(&notes, f32::NAN, 4).is_empty());
}

#[test]
fn diatonic_chords_are_hypotheses_in_the_selected_key() {
    for (pitches, tonic, minor, first) in [
        ([60, 64, 67], 0, false, "C"),
        ([66, 69, 73], 6, true, "F#m"),
        ([63, 67, 70], 3, false, "Eb"),
        ([57, 60, 64], 9, true, "Am"),
        ([67, 71, 74], 0, false, "G"),
    ] {
        let chords = suggest_chords(&pitches, tonic, minor);
        assert_eq!(chords[0].name, first);
        assert_eq!(chords[0].notes.map(|v| v % 12), pitches.map(|v| v % 12));
        assert!(chords
            .iter()
            .all(|c| c.notes[0] < c.notes[1] && c.notes[1] < c.notes[2]));
    }
    assert_eq!(suggest_chords(&[], 0, false)[0].name, "C");
    assert_eq!(suggest_chords(&[71, 74, 77], 0, false)[0].name, "Bdim");
}

#[test]
fn reuse_output_and_handle_decimator_extremes() {
    let mut notes = Vec::with_capacity(32);
    let addr = notes.as_ptr();
    for sr in [8000, 15999, 16000, 379000, 384000] {
        let take = voice(sr, &[(0.0, 0.2, 45), (0.22, 0.44, 46)], 0.5, 23.);
        looproom_core::transcribe_into(&take, sr, &mut notes);
        assert_eq!(
            notes.iter().map(|n| n.midi).collect::<Vec<_>>(),
            [45, 46],
            "{sr} Hz: {notes:?}"
        );
        assert_eq!(notes.as_ptr(), addr);
        assert_eq!(notes.capacity(), 32);
    }
    looproom_core::transcribe_into(&[], 44100, &mut notes);
    assert!(notes.is_empty());
    assert_eq!(notes.as_ptr(), addr);
}

#[test]
fn full_chromatic_run_avoids_persistent_octave_errors() {
    let parts: Vec<_> = (36u8..=83)
        .enumerate()
        .map(|(i, m)| {
            let time = i as f32 * 0.30;
            (time, time + 0.235, m)
        })
        .collect();
    for sr in [8000, 44100, 48000] {
        let notes = transcribe(&voice(sr, &parts, 14.4, 0.), sr);
        let got = notes.iter().map(|n| n.midi).collect::<Vec<_>>();
        assert_eq!(got, (36..=83).collect::<Vec<u8>>(), "{sr} Hz: {got:?}");
    }
}

#[test]
fn every_major_and_minor_key_yields_seven_unique_diatonic_triads() {
    for tonic in 0..12 {
        for minor in [true, false] {
            let options = suggest_chords(&[], tonic, minor);
            let scale = if minor {
                [0, 2, 3, 5, 7, 8, 10]
            } else {
                [0, 2, 4, 5, 7, 9, 11]
            };
            let mut roots = Vec::new();
            for c in options {
                for n in c.notes {
                    assert!(scale.contains(&((n - tonic) % 12)));
                }
                roots.push(c.notes[0] % 12);
            }
            roots.sort();
            roots.dedup();
            assert_eq!(roots.len(), 7);
        }
    }
}
