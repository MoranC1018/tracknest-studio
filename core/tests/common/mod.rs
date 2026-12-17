//! Deterministic generated test audio. Not a recording or a model of any one singer.
use std::f32::consts::TAU;

pub fn voice(sr: u32, parts: &[(f32, f32, u8)], seconds: f32, vibrato: f32) -> Vec<f32> {
    let rate = sr as f32;
    let mut seed = 0xa92f5ab9u32;
    let mut x = vec![0.0; (seconds * rate).round() as usize];
    for v in x.iter_mut() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *v = seed as i32 as f32 * (0.008 / i32::MAX as f32) + 0.015;
    }
    for &(on, off, midi) in parts {
        let fundamental = 440.0 * 2.0_f32.powf((midi as f32 - 69.) / 12.);
        let first = (on * rate).round() as usize;
        let last = (off * rate).round() as usize;
        let mut p: f32 = 0.;
        for (i, v) in x[first..last].iter_mut().enumerate() {
            let time = (i as f32) / rate;
            let env = (time * 90.).min(1.0).min((off - on - time) * 90.);
            let cents = vibrato * (TAU * 5.2 * time).sin();
            p += TAU * fundamental * 2.0_f32.powf(cents / 1200.) / rate;
            p %= TAU;
            // Deliberately stronger second harmonic to test octave errors.
            *v += env * (0.085 * p.sin() + 0.23 * (2. * p).sin() + 0.095 * (3. * p).sin());
        }
    }
    x
}
