//! Reproducible, device-free Windows exercise. Beethoven's melody only.
//! All backing, tone sources and performance variations here are original.
use crate::{
    capture::{analyse, Capture},
    commands::*,
    project::*,
};
use std::f32::consts::TAU;

pub fn take() -> Result<Asset> {
    let capture = Capture::new(RATE, 120_000, 864_000)?;
    let mut pcm = vec![0f32; 984_000];
    for beat in 0..4 {
        pcm[beat * 30000] = 0.75;
    }
    let notes = [
        64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62, 64, 64, 65, 67, 67, 65, 64, 62,
        60, 60, 62, 64, 62, 60, 60,
    ];
    let mut cursor = 120_000usize;
    for (i, key) in notes.into_iter().enumerate() {
        let q = if i < 15 { 30000 } else { 24000 };
        let duration = match i % 15 {
            12 => q * 3 / 2,
            13 => q / 2,
            14 => 2 * q,
            _ => q,
        };
        let onset = cursor + 240 + i % 5 * 61;
        let end = cursor + duration - 3000;
        let mut phase = 0f32;
        let f = 440. * 2f32.powf((key as f32 - 69.) / 12.);
        for (j, s) in pcm[onset..end].iter_mut().enumerate() {
            let t = j as f32 / RATE as f32;
            let env = (t * 80.).min(1.) * ((end - onset - j) as f32 / 700.).min(1.);
            phase = (phase + TAU * f / RATE as f32 * (1. + 0.006 * (TAU * t * 5.2).sin())) % TAU;
            *s = env * (0.39 * phase.sin() + 0.13 * (phase * 2.).sin() + 0.06 * (phase * 3.).sin());
        }
        cursor += duration;
    }
    capture.arm();
    for b in pcm.chunks(257) {
        capture.push(b, 1);
    }
    capture.finish()
}
pub fn ode() -> Result<Project> {
    let mut s = Session::new();
    s.apply(Command::Name("Ode to Joy".into()))?;
    s.apply(Command::Tempo {
        at: 4 * BAR,
        bpm: 120000,
    })?;
    let input = take()?;
    let dry = s.transaction(|p| p.add_audio("Original synthetic take", input))?;
    let source = s.p.blocks[&dry].source().unwrap().to_owned();
    let mut melody = analyse(&s.p, &source, 0, 864000, 0, "soft-keys", 240)?;
    melody.name = "Joy melody".into();
    let md = s.apply(Command::Create(melody))?;
    let t = s.apply(Command::Track {
        scope: 0,
        name: "Melody".into(),
    })?;
    s.apply(Command::Place {
        track: t,
        block: md,
        at: 0,
    })?;
    s.apply(Command::Mix {
        track: t,
        value: Mix {
            pan: -0.12,
            send: 0.14,
            db: -1.5,
            ..Mix::default()
        },
    })?;
    let mut bass = Vec::new();
    for (bar, k) in [36, 43, 41, 43, 36, 43, 41, 36].into_iter().enumerate() {
        bass.push(Note::new(k, bar as u64 * BAR, 1600));
        bass.push(Note::new(
            k + if bar == 3 { 7 } else { 12 },
            bar as u64 * BAR + 2 * PPQ,
            1120,
        ));
    }
    let bass = s.apply(Command::Create(Block::notes(
        "Bass answer",
        "round-bass",
        BAR * 8,
        bass,
    )))?;
    let bt = s.apply(Command::Track {
        scope: 0,
        name: "Bass".into(),
    })?;
    s.apply(Command::Place {
        track: bt,
        block: bass,
        at: 0,
    })?;
    s.apply(Command::Mix {
        track: bt,
        value: Mix {
            db: -6.,
            ..Mix::default()
        },
    })?;
    let mut hits = vec![];
    for i in [0, 2, 4, 5, 6, 7] {
        hits.push(Note::new(48, i * 480, 180));
    }
    let h = s.apply(Command::Create(Block::notes(
        "Lift into section B",
        "dry-shaker",
        BAR,
        hits,
    )))?;
    let drums = s.apply(Command::Track {
        scope: 0,
        name: "Percussion".into(),
    })?;
    s.apply(Command::Mix {
        track: drums,
        value: Mix {
            db: -7.,
            pan: 0.25,
            ..Mix::default()
        },
    })?;
    for i in 3..8 {
        s.apply(Command::Place {
            track: drums,
            block: h,
            at: i * BAR,
        })?;
    }
    let chord = Block::notes(
        "Chosen C major",
        "string-pad",
        BAR,
        [60, 64, 67]
            .into_iter()
            .map(|k| Note::new(k, 0, 3400))
            .collect(),
    );
    let harmony = s.apply(Command::Create(chord))?;
    let pad = s.apply(Command::Track {
        scope: 0,
        name: "Harmony".into(),
    })?;
    for i in [4, 7] {
        s.apply(Command::Place {
            track: pad,
            block: harmony,
            at: i * BAR,
        })?;
    }
    s.apply(Command::Mix {
        track: pad,
        value: Mix {
            db: -12.,
            pan: 0.18,
            send: 0.12,
            ..Mix::default()
        },
    })?;
    let mut voice = s.p.blocks[&dry].clone();
    voice.name = "Dry pickup".into();
    if let Kind::Audio { from, to, .. } = &mut voice.kind {
        *from = 456000;
        *to = 540000;
    }
    let pickup = s.apply(Command::Create(voice))?;
    let vt = s.apply(Command::Track {
        scope: 0,
        name: "Dry voice".into(),
    })?;
    s.apply(Command::Mix {
        track: vt,
        value: Mix {
            db: -11.,
            pan: 0.1,
            ..Mix::default()
        },
    })?;
    s.apply(Command::Place {
        track: vt,
        block: pickup,
        at: 14592,
    })?;
    Ok(s.p)
}

#[cfg(test)]
mod verse_checks {
    use super::*;
    #[test]
    fn shared_verse_then_independent_fork_bounce_and_export() {
        let dir = std::env::temp_dir().join(format!("Tracknest-verses-{}", Project::new().id));
        std::fs::create_dir_all(&dir).unwrap();
        let result = crate::accept::verses(&dir).unwrap();
        assert_eq!(result["a_hits"], 3);
        assert_eq!(result["b_hits"], 4);
        assert_eq!(result["bounce_frames"], 108000);
        assert_eq!(result["aligned_frames"], 228000);
        assert_eq!(result["groups"], 2);
        assert_eq!(result["exploded"], 4);
        assert!(result["editable_after_bounce"].as_bool().unwrap());
    }
}
