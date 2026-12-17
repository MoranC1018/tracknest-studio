use crate::Note;

const MIN_HZ: f32 = 65.;
const MAX_HZ: f32 = 1000.;
const MIN_NOTE: f32 = 0.075;
const WINDOW_SEC: f32 = 0.046;
const HOP_SEC: f32 = 0.010;
const RMS_GATE: f32 = 0.003;
const YIN_GATE: f32 = 0.20;
const HOLD_SEMITONES: f32 = 0.70;

// The decimator gives 8 kHz <= analysis rate < 16 kHz, so at most 736
// samples in a 46-ms window.
const MAX_WINDOW: usize = 736;

#[inline]
fn square_diff(a: &[f32], b: &[f32]) -> f32 {
    // Independent accumulators avoid an order-dependent scalar reduction in
    // the inner loop. No assumption about a target's SIMD instruction set.
    let mut sums = [0.; 8];
    let (aa, rem_a) = a.as_chunks::<8>();
    let (bb, rem_b) = b.as_chunks::<8>();
    for (x, y) in aa.iter().zip(bb) {
        for j in 0..8 {
            let d = x[j] - y[j];
            sums[j] += d * d;
        }
    }
    let mut sum = sums.iter().sum::<f32>();
    for (&x, &y) in rem_a.iter().zip(rem_b) {
        let d = x - y;
        sum += d * d;
    }
    sum
}

fn estimate(wave: &[f32], rate: f32, min_lag: usize, max_lag: usize) -> Option<(f32, f32)> {
    let n = wave.len() as f32;
    let mean = wave.iter().sum::<f32>() / n;
    let energy = wave.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>();
    if energy < RMS_GATE * RMS_GATE * n {
        return None;
    }
    // YIN cumulative-mean normalised difference function. Use the same
    // comparison length at every lag. Stop at the first deep trough.
    let mut previous = (1., 1.);
    let count = wave.len() - max_lag;
    let mut cumulative = 0.;
    for lag in 1..=max_lag {
        let d = square_diff(&wave[..count], &wave[lag..lag + count]);
        cumulative += d;
        let c = if cumulative > 0. {
            d * lag as f32 / cumulative
        } else {
            1.
        };
        let (a, b) = previous;
        previous = (b, c);
        let k = lag - 1;
        if k < min_lag || b > a || b > c {
            continue;
        }
        // Quadratic interpolation corrects the integer-period estimate.
        let curvature = a - 2. * b + c;
        let correction = if curvature > 1e-12 {
            ((a - c) / (2. * curvature)).clamp(-0.5, 0.5)
        } else {
            0.
        };
        // Apply the voicing criterion at the refined trough, not the
        // integer lag: high notes around 8.5 samples/period otherwise
        // select the second trough, producing octave-down errors.
        let residual = b + 0.5 * correction * (c - a + curvature * correction);
        if residual >= YIN_GATE {
            continue;
        }
        let hz = rate / (k as f32 + correction);
        if (MIN_HZ..=MAX_HZ).contains(&hz) {
            return Some((
                69. + 12. * (hz / 440.).log2(),
                (1. - residual).clamp(0., 1.),
            ));
        }
        return None;
    }
    None
}

struct Run {
    midi: u8,
    start: f32,
    sum: f32,
    count: usize,
}

impl Run {
    fn finish(self, end: f32, out: &mut Vec<Note>) {
        if self.count >= 5 && end - self.start >= MIN_NOTE {
            out.push(Note {
                midi: self.midi,
                start: self.start,
                end,
                confidence: (self.sum / self.count as f32).clamp(0., 1.),
            });
        }
    }
}

/// Transcribe one mono PCM take (nominal ±1.0, 8–384 kHz) on a worker.
/// Invalid rates, unvoiced audio and very short inputs produce no notes.
/// For repeated takes, use [transcribe_into] to reuse output capacity.
pub fn transcribe(samples: &[f32], sample_rate: u32) -> Vec<Note> {
    let mut notes = Vec::new();
    transcribe_into(samples, sample_rate, &mut notes);
    notes
}

/// Replace `out` with transcription of the supplied take. The only possible
/// heap growth is in `out`. No frame table or second full-length PCM buffer.
pub fn transcribe_into(samples: &[f32], sample_rate: u32, out: &mut Vec<Note>) {
    out.clear();
    if !(8000..=384000).contains(&sample_rate) {
        return;
    }
    let length = samples.len() as f32 / sample_rate as f32;
    if length < MIN_NOTE {
        return;
    }
    let stride = (sample_rate / 8000) as usize;
    let rate = sample_rate as f32 / stride as f32;
    let width = (rate * WINDOW_SEC).round() as usize;
    let hop = (rate * HOP_SEC).round() as usize;
    let min_lag = (rate / MAX_HZ).floor() as usize;
    let max_lag = (rate / MIN_HZ).ceil() as usize + 1;
    let mut scratch = [0.; MAX_WINDOW];
    let wave = &mut scratch[..width];
    let mut input = samples.chunks_exact(stride).map(|block| {
        block
            .iter()
            .map(|x| if x.is_finite() { x.clamp(-1., 1.) } else { 0. })
            .sum::<f32>()
            / stride as f32
    });
    let mut current: Option<Run> = None;
    let mut at = 0;
    while at + width <= samples.len() / stride {
        let fill = if at == 0 {
            0
        } else {
            wave.copy_within(hop.., 0);
            width - hop
        };
        for (dst, sample) in wave[fill..].iter_mut().zip(input.by_ref()) {
            *dst = sample;
        }
        let boundary = if at == 0 {
            0.
        } else {
            (at as f32 + (width - hop) as f32 / 2.) / rate
        };
        match estimate(wave, rate, min_lag, max_lag) {
            Some((pitch, confidence)) => {
                // Schmitt-style pitch hysteresis prevents ordinary vibrato
                // near a half-semitone crossing from splitting held notes.
                if let Some(run) = &mut current {
                    if (pitch - f32::from(run.midi)).abs() <= HOLD_SEMITONES {
                        run.count += 1;
                        run.sum += confidence;
                        at += hop;
                        continue;
                    }
                }
                let next = Run {
                    midi: pitch.round() as u8,
                    start: boundary,
                    sum: confidence,
                    count: 1,
                };
                if let Some(run) = current.replace(next) {
                    run.finish(boundary, out);
                }
            }
            None => {
                if let Some(run) = current.take() {
                    run.finish(boundary, out);
                }
            }
        }
        at += hop;
    }
    if let Some(run) = current {
        run.finish(length, out);
    }
}
