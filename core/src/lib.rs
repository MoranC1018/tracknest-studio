//! Offline monophonic note transcription for Tracknest Studio.
//!
//! Use `transcribe_into` on a worker, not inside the device callback. Keep
//! the original PCM and unsnapped notes when using `quantize`: both are
//! useful when correcting pitch or timing. Chords are suggestions, not the
//! detection of simultaneous pitches.
#![forbid(unsafe_code)]

mod pitch;
pub use pitch::{transcribe, transcribe_into};

/// One editable note in the recorded take. Times are seconds from sample zero.
/// Confidence is mean periodicity of the voiced frames, not a probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub midi: u8,
    pub start: f32,
    pub end: f32,
    pub confidence: f32,
}

/// A position and duration on an editable, zero-based pattern grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridNote {
    pub midi: u8,
    pub step: u32,
    pub length: u32,
    pub confidence: f32,
}

/// Snap onsets and releases independently. Four steps per quarter-note beat
/// gives sixteenths. Preserve short notes as one step and keep collisions as
/// separate events so the editor can decide which to move, stack, or delete.
pub fn quantize(notes: &[Note], bpm: f32, steps_per_beat: u8) -> Vec<GridNote> {
    let factor = bpm * f32::from(steps_per_beat) / 60.;
    if !factor.is_finite() || factor <= 0. {
        return Vec::new();
    }
    notes
        .iter()
        .filter(|n| {
            n.midi <= 127
                && n.start >= 0.
                && n.end > n.start
                && (n.end * factor).round() < u32::MAX as f32
        })
        .map(|n| {
            let step = (n.start * factor).round() as u32;
            let end = (n.end * factor).round() as u32;
            GridNote {
                midi: n.midi,
                step,
                length: end.saturating_sub(step).max(1),
                confidence: n.confidence,
            }
        })
        .collect()
}

/// Playable root-position triad for auditioning a possible accompaniment.
#[derive(Debug, Clone, PartialEq)]
pub struct Chord {
    pub name: String,
    pub notes: [u8; 3],
}

/// Rank diatonic triads by the number of input notes covered. `tonic` is a
/// pitch class (0 = C); `minor` selects natural minor. Enharmonic spellings
/// are simplified. Empty input yields key-only browsing in I,V,IV,... order.
pub fn suggest_chords(notes: &[u8], tonic: u8, minor: bool) -> [Chord; 7] {
    const SHARP: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    const FLAT: [&str; 12] = [
        "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
    ];
    let tonic = tonic % 12;
    let scale = if minor {
        [0, 2, 3, 5, 7, 8, 10]
    } else {
        [0, 2, 4, 5, 7, 9, 11]
    };
    let relative_major = (tonic + if minor { 3 } else { 0 }) % 12;
    let names = if matches!(relative_major, 1 | 3 | 5 | 8 | 10) {
        FLAT
    } else {
        SHARP
    };
    let mut hist = [0usize; 12];
    for n in notes.iter().copied().filter(|n| *n <= 127) {
        hist[(n % 12) as usize] += 1;
    }
    let mut ranked = [0, 4, 3, 5, 1, 2, 6].map(|i| {
        let root = (tonic + scale[i]) % 12;
        let chord = [i, i + 2, i + 4]
            .map(|j| 48 + root + scale[j % 7] + if j >= 7 { 12 } else { 0 } - scale[i]);
        let score = chord.iter().map(|n| hist[(n % 12) as usize]).sum::<usize>();
        (score, chord)
    });
    // Stable sort preserves the tonal preference order for tied candidates.
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked.map(|(_, notes)| {
        let root = names[(notes[0] % 12) as usize];
        let quality = match (notes[1] - notes[0], notes[2] - notes[0]) {
            (_, 6) => "dim",
            (3, _) => "m",
            _ => "",
        };
        Chord {
            name: format!("{root}{quality}"),
            notes,
        }
    })
}
