//! Reproducible, offline microbenchmark; no microphone, audio I/O, or UI.
#[path = "../tests/common/mod.rs"]
mod common;
use looproom_core::transcribe_into;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    const SR: u32 = 48_000;
    const SECONDS: f32 = 30.;
    let phrase = [50u8, 53, 57, 55, 60, 57, 53, 50, 45, 50, 52, 57];
    let parts: Vec<_> = (0..60)
        .map(|i| {
            let time = (i as f32 * 0.5) + 0.03;
            (time, time + 0.38, phrase[i % phrase.len()])
        })
        .collect();
    let pcm = common::voice(SR, &parts, SECONDS, 32.);
    let mut notes = Vec::with_capacity(parts.len());
    transcribe_into(&pcm, SR, &mut notes);
    assert_eq!(notes.len(), parts.len(), "Unexpected segmentation");
    let mut max_edge_ms = 0f32;
    for (note, &(on, off, midi)) in notes.iter().zip(&parts) {
        assert_eq!(note.midi, midi, "Pitch disagreement");
        max_edge_ms = max_edge_ms.max(1000. * (note.start - on).abs().max((note.end - off).abs()));
    }
    let storage = notes.as_ptr();
    let mut times = [0f64; 21];
    for ms in &mut times {
        let start = Instant::now();
        transcribe_into(black_box(&pcm), SR, &mut notes);
        black_box(&notes);
        *ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(storage, notes.as_ptr());
        assert_eq!(notes.capacity(), parts.len());
    }
    times.sort_by(f64::total_cmp);
    println!("Generated {SECONDS} s mono PCM at {SR} Hz, 32-cent vibrato, DC bias, noise, strong second harmonic.");
    println!(
        "{} expected notes matched. Max onset/release deviation {max_edge_ms:.1} ms.",
        notes.len()
    );
    println!(
        "Transcription only, 1 warmup + {} timed trials: median {:.2} ms, min {:.2}, max {:.2}.",
        times.len(),
        times[10],
        times[0],
        times[20]
    );
    println!(
        "PCM {} bytes. Reused {} bytes of output capacity; no output growth.",
        std::mem::size_of_val(pcm.as_slice()),
        notes.capacity() * std::mem::size_of::<looproom_core::Note>()
    );
}
