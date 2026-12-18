//! An original one-bar synthetic hum for testing WAV import and transcription.
//! Run with an unused path to write the fixture. No microphone or sample pack.
use looproom_core::{quantize, transcribe};
use std::f32::consts::TAU;
use std::io::{self, Write};

const HZ: u32 = 48_000;
const TEMPO: f32 = 96.;
const SIXTEENTH: f32 = 15. / TEMPO;
const LINE: [(u8, u32, u32); 6] = [
    (57, 0, 2),
    (60, 3, 1),
    (64, 5, 2),
    (62, 8, 1),
    (60, 10, 1),
    (57, 12, 3),
];

fn hum() -> Vec<i16> {
    let mut pcm = vec![0i16; (HZ as f32 * SIXTEENTH * 16.) as usize];
    for (i, (midi, step, len)) in LINE.iter().copied().enumerate() {
        let start = step as f32 * SIXTEENTH + [0.010, 0.008, -0.009, 0.011, 0.016, -0.005][i];
        let first = (start * HZ as f32).round() as usize;
        let duration = SIXTEENTH * len as f32;
        let n = (duration * HZ as f32).round() as usize;
        let f = 440. * 2f32.powf((midi as f32 - 69.) / 12.);
        let level = [0.75, 0.62, 0.92, 0.70, 0.63, 0.83][i];
        let mut p: f32 = 0.;
        for (k, v) in pcm[first..first + n].iter_mut().enumerate() {
            let t = k as f32 / HZ as f32;
            let u = t / duration;
            let env = (1. - (-t / 0.013).exp())
                * (1. - (-(duration - t) / 0.022).exp())
                * (1. - 0.21 * u);
            let cents = -23. * (-t / 0.018).exp() + 16. * (TAU * 5.2 * t).sin();
            p += TAU * f * 2f32.powf(cents / 1200.) / HZ as f32;
            p %= TAU;
            let sound = 0.62 * p.sin()
                + (0.25 - 0.09 * u) * (p * 2.).sin()
                + 0.11 * (p * 3.).sin()
                + 0.03 * (p * 4.).sin();
            *v = (32767. * env * level * sound) as i16;
        }
    }
    pcm
}

fn main() -> io::Result<()> {
    let pcm = hum();
    let samples: Vec<_> = pcm.iter().map(|&v| v as f32 / 32768.).collect();
    let line = quantize(&transcribe(&samples, HZ), TEMPO, 4);
    let events: Vec<_> = line.iter().map(|n| (n.midi, n.step, n.length)).collect();
    assert_eq!(events, LINE);
    println!("Recovered (MIDI, step, length) at {TEMPO} BPM: {events:?}");
    if let Some(path) = std::env::args_os().nth(1) {
        let size = pcm.len() as u32 * 2;
        let mut file = io::BufWriter::new(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?,
        );
        file.write_all(b"RIFF")?;
        file.write_all(&(36 + size).to_le_bytes())?;
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
        file.write_all(&HZ.to_le_bytes())?;
        file.write_all(&(2 * HZ).to_le_bytes())?;
        file.write_all(b"\x02\0\x10\0data")?;
        file.write_all(&size.to_le_bytes())?;
        for sample in pcm {
            file.write_all(&sample.to_le_bytes())?;
        }
        file.flush()?;
    }
    Ok(())
}
