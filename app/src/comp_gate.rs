//! Rehearse comping two independent synthetic performances from a blank song.
use super::*;
use crate::{
    automation::{Point, Volume},
    commands::{Command, Session},
};
use eframe::egui::Key;
use serde_json::{json, Value};
use std::f32::consts::TAU;

const SECOND_RATE: u32 = 44100;
const DELAY: u64 = 24;
const LENGTH: u64 = 384000;
const PICKS: [(u64, u64); 2] = [(48000, 144000), (240000, 336000)];
const RAMP: u64 = 240;

pub(super) fn line(rate: u32, alternate: bool) -> Vec<f32> {
    let pitches = [
        64., 67., 69., 71., 69., 67., 64., 62., 64., 71., 72., 74., 71., 67., 64.,
    ];
    let duration = if alternate { 79 } else { 80 };
    let mut phase = 0.;
    (0..rate * duration / 10)
        .map(|n| {
            let t = n as f32 / rate as f32;
            let beat = if t < 2.5 {
                t * 1.6
            } else {
                4. + 2. * (t - 2.5)
            };
            let index = beat as usize;
            let f = beat.fract();
            let mut note = pitches[index];
            if alternate && matches!(index, 2 | 4 | 10 | 12) {
                note += if index == 4 { -2. } else { 2. };
            }
            let hz = 440. * 2f32.powf((note - 69.) / 12.);
            let depth = if alternate { 0.006 } else { 0.003 };
            phase = (phase + TAU * hz * (1. + depth * (TAU * 5.2 * t).sin()) / rate as f32) % TAU;
            let attack = (f * 12.).min(1.);
            let level = if alternate {
                0.41 + 0.08 * (TAU * 0.45 * t).sin()
            } else {
                0.38
            };
            let accent = if matches!(index, 3 | 7 | 12) { 0.6 } else { 1. };
            let timbre = if alternate { 0.38 } else { 0.19 };
            let tone = phase.sin() + timbre * (phase * 2.).sin() + 0.11 * (phase * 3.).sin();
            level * accent * attack * (1. - f).powf(0.55) * tone
        })
        .collect()
}
pub(crate) fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
}
pub(crate) fn type_in(r: &mut Rig, field: &str, value: &str) -> Result<()> {
    r.press(field)?;
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(value.into())]);
    key(r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
    Ok(())
}

pub(super) fn record(r: &mut Rig, data: &[f32], rate: u32, first: bool) -> Result<Id> {
    r.press(if first { "blank-record" } else { "prepare" })?;
    r.app.checked_ports(device::Endpoints {
        input: "Generated voice".into(),
        input_channels: 1,
        input_rate: rate,
        output: "Silent rehearsal".into(),
        output_channels: 2,
        binding: None,
        output_rate: RATE,
    });
    r.frame(vec![]);
    r.app.simulate_checked_take(data)?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("transport-play")?;
    r.await_job()?;
    let hash = Asset::mono(data.to_vec(), rate)?.hash()?;
    let id = r.app.focus();
    need(
        r.app.session.p.blocks[&id].source() == Some(&hash),
        "A dry recording changed",
    )?;
    if !first {
        type_in(r, "take-delay", "-0.5")?;
    }
    r.press("place-recorded")?;
    r.frame(vec![]);
    let clip = *r
        .app
        .selected()
        .first()
        .ok_or("Placement did not select a take")?;
    let p = &r.app.session.p;
    need(
        p.start(p.clip(clip).ok_or("Take missing")?) == if first { 0 } else { DELAY },
        "Recording time changed",
    )?;
    Ok(clip)
}
pub(super) fn add_backing(s: &mut Session) -> Result<()> {
    let keys = s.apply(Command::Create(Block::notes(
        "Open chords",
        "soft-keys",
        12 * PPQ,
        [
            (0, 48),
            (0, 55),
            (0, 64),
            (4, 50),
            (4, 57),
            (4, 65),
            (8, 45),
            (8, 52),
            (8, 60),
        ]
        .into_iter()
        .map(|(beat, n)| Note::new(n, beat * PPQ, 3 * PPQ))
        .collect(),
    )))?;
    let track = s.apply(Command::Track {
        scope: 0,
        name: "Keys".into(),
    })?;
    s.apply(Command::Place {
        track,
        block: keys,
        at: 0,
    })?;
    s.apply(Command::Mix {
        track,
        value: Mix {
            db: -12.,
            send: 0.07,
            ..Default::default()
        },
    })?;
    s.apply(Command::Volume {
        track,
        value: Volume {
            points: vec![
                Point { at: 0, gain: 0.55 },
                Point {
                    at: BAR,
                    gain: 0.75,
                },
                Point {
                    at: 2 * BAR,
                    gain: 1.,
                },
            ]
            .into(),
            bypass: false,
        },
    })?;
    let kick = s.apply(Command::Create(Block::notes(
        "Second half",
        "deep-kick",
        2 * BAR,
        [0, 2, 3, 4, 6, 7]
            .into_iter()
            .map(|beat| Note::new(36, beat * PPQ, PPQ / 4))
            .collect(),
    )))?;
    let drum = s.apply(Command::Track {
        scope: 0,
        name: "Pulse".into(),
    })?;
    s.apply(Command::Mix {
        track: drum,
        value: Mix {
            db: -17.,
            ..Default::default()
        },
    })?;
    s.apply(Command::Place {
        track: drum,
        block: kick,
        at: BAR,
    })?;
    Ok(())
}

fn arrange(folder: &Path, a: &[f32], b: &[f32]) -> Result<Project> {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Blank song expected",
    )?;
    r.app
        .session
        .apply(Command::Name("Morning Signal".into()))?;
    r.app.session.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let main = record(&mut r, a, RATE, true)?;
    let alt = record(&mut r, b, SECOND_RATE, false)?;
    add_backing(&mut r.app.session)?;
    let first = folder.join("Two performances.nest");
    storage::save(&r.app.session.p, &first)?;
    let before = fs::read(&first).map_err(err)?;
    let mut r = Rig::new(980., 640.);
    r.app.launch_file(first.clone());
    r.await_job()?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.press(&format!("clip-{main}"))?;
    r.frame(vec![]);
    r.screenshot(&folder.join("Select takes.png"))?;
    let pos = r.hit(&format!("clip-{alt}"))?.center();
    for pressed in [true, false] {
        r.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::SHIFT,
            },
        ]);
    }
    r.frame(vec![]);
    need(
        r.app.selected() == [main, alt],
        "Select main and alternative first",
    )?;
    let revision = r.app.session.rev;
    r.press("comp-open")?;
    r.frame(vec![]);
    r.press("comp-frames")?;
    for (from, to) in PICKS {
        let lane = r.hit(&format!("take-lane-{alt}"))?;
        let at = |f| lane.left_center() + vec2(lane.width() * f as f32 / LENGTH as f32, 0.);
        r.drag(at(from), at(to));
        type_in(&mut r, "comp-from", &from.to_string())?;
        type_in(&mut r, "comp-to", &to.to_string())?;
        r.press("comp-apply")?;
        r.frame(vec![]);
    }
    r.press("comp-backing")?;
    r.press("comp-hear-main")?;
    r.press("comp-hear-result")?;
    need(
        !r.app.active() && r.app.session.rev == revision,
        "Preview changed the project or opened a device",
    )?;
    r.screenshot(&folder.join("Choose phrases.png"))?;
    r.press("comp-zoom")?;
    r.frame(vec![]);
    r.press("comp-hard")?;
    r.screenshot(&folder.join("Hard cut.png"))?;
    r.press("comp-5")?;
    r.press("comp-commit")?;
    r.frame(vec![]);
    need(
        r.app.session.rev == revision + 1,
        &format!("Commit failed. {}", r.app.notice()),
    )?;
    let old = r.app.session.p.tracks.clone();
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app.session.p.tracks.len() == 4 && !r.app.session.p.clip(alt).unwrap().mute,
        "Undo failed",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    need(r.app.session.p.tracks == old, "Redo changed comp identity")?;
    let path = folder.join("Morning Signal.nest");
    storage::save(&r.app.session.p, &path)?;
    let mut r = Rig::new(1340., 940.);
    r.app.launch_file(path.clone());
    r.await_job()?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.press(&format!("clip-{}", old[4].clips[1].id))?;
    r.screenshot(&folder.join("Comp track.png"))?;
    let p = storage::open(&path)?;
    need(
        p.tracks == old
            && p.media.len() == 2
            && p.blocks.len() == 6
            && old[4].clips.len() == 5
            && fs::read(&first).map_err(err)? == before,
        "Reopen changed sources or take identity",
    )?;
    Ok(p)
}

// Independent ranges and linear weights. Include both endpoints of each
// 240-frame ramp and use each input's own sample clock.
const PIECES: [(u64, u64); 5] = [
    (0, 48121),
    (47880, 144121),
    (143880, 240121),
    (239880, 336121),
    (335880, LENGTH),
];
fn expected(i: usize, n: u64, a: &[f32], b: &[f32]) -> f32 {
    let (start, end) = PIECES[i];
    if !(start..end).contains(&n) {
        return 0.;
    }
    let source = if i.is_multiple_of(2) {
        a[n as usize]
    } else {
        let at = (n - DELAY) as f64 * f64::from(SECOND_RATE) / f64::from(RATE);
        let k = at as usize;
        b[k] + (b[k + 1] - b[k]) * at.fract() as f32
    };
    let left = if i == 0 {
        1.
    } else {
        ((n - start) as f32 / RAMP as f32).min(1.)
    };
    let right = if i == 4 {
        1.
    } else {
        ((end - n - 1) as f32 / RAMP as f32).min(1.)
    };
    source * left * right * std::f32::consts::FRAC_1_SQRT_2
}
fn inspect(file: &Path, which: Option<usize>, a: &[f32], b: &[f32]) -> Result<f32> {
    let mut reader = hound::WavReader::open(file).map_err(err)?;
    let (from, to) = which.map(|i| PIECES[i]).unwrap_or((0, LENGTH));
    need(
        reader.duration() as u64 == to - from
            && reader.spec().channels == 2
            && reader.spec().sample_rate == RATE,
        "Unexpected comp length or layout",
    )?;
    let mut data = reader.samples::<f32>();
    let mut largest = 0f32;
    let mut power = 0f32;
    for n in from..to {
        let v = if let Some(i) = which {
            expected(i, n, a, b)
        } else {
            (0..5).map(|i| expected(i, n, a, b)).sum()
        };
        for _ in 0..2 {
            let got = data.next().ok_or("Unexpected end of file")?.map_err(err)?;
            if !got.is_finite() {
                return Err("Non-finite output".into());
            }
            largest = largest.max((v - got).abs());
            power += got * got;
        }
    }
    need(
        largest < 2e-6 && power > 1. && data.next().is_none(),
        &format!("Unexpected levels or timing in {which:?}. Max error {largest}"),
    )?;
    Ok(largest)
}
pub(super) fn check_exports(
    p: &Project,
    folder: &Path,
    a: &[f32],
    b: &[f32],
) -> Result<(f32, f32)> {
    let track = &p.tracks[4];
    let mut error = inspect(
        &folder.join(format!("Stems/track-005-{}.wav", track.id)),
        None,
        a,
        b,
    )?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("Blocks/manifest.json")).map_err(err)?)
            .map_err(err)?;
    for (i, c) in track.clips.iter().enumerate() {
        let (start, end) = PIECES[i];
        let name = format!("item-{}-block-{}.wav", c.id, c.block);
        need(
            p.start(c) == start
                && c.span == Some(end - start)
                && manifest["files"].as_array().is_some_and(|files| {
                    files.iter().any(|item| {
                        item["file"] == name
                            && item["start_frame"] == start
                            && item["frames"] == end - start
                    })
                }),
            "A clip or placement manifest moved",
        )?;
        error = error.max(inspect(&folder.join("Blocks").join(name), Some(i), a, b)?);
    }
    let sum = accept::reconstruction(p, &folder.join("Stems"), 0)?;
    Ok((error, sum))
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let a = line(RATE, false);
    let b = line(SECOND_RATE, true);
    let p = arrange(folder, &a, &b)?;
    need(
        p.tracks[0].clips[0].mute && p.tracks[1].clips[0].mute,
        "Originals still play",
    )?;
    for (data, hz) in [(&a, RATE), (&b, SECOND_RATE)] {
        let hash = Asset::mono(data.clone(), hz)?.hash()?;
        need(
            p.media
                .get(&hash)
                .is_some_and(|v| v.hash().ok().as_ref() == Some(&hash)),
            "Reopening changed an original",
        )?;
    }
    let cancel = AtomicBool::new(false);
    for (name, mode) in [
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
    ] {
        let result = formats::export(&p, &folder.join(name), mode, 0, &cancel)?;
        if mode != Output::Blocks {
            need(
                result.frames == LENGTH,
                &format!("{mode:?} was {} frames", result.frames),
            )?;
        }
    }
    let track = &p.tracks[4];
    let (error, sum) = check_exports(&p, folder, &a, &b)?;
    Ok(
        json!({"source_rates":[RATE,SECOND_RATE],"source_lengths":[a.len(),b.len()],"alternate_delay":DELAY,
        "frames":LENGTH,"tempo":[96,120],"crossfade_frames":RAMP,"picks":PICKS,"placements":PIECES,
        "tracks":p.tracks.len(),"media":p.media.len(),"blocks":p.blocks.len(),"checked_pieces":track.clips.len(),
        "sample_error":error,"stem_error":sum,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_takes_to_a_reopened_comp_with_five_verified_files() {
        let target =
            std::env::temp_dir().join(format!("Tracknest-comp-check-{}", Project::new().id));
        let result = verify(&target).unwrap_or_else(|e| panic!("{} {e}", target.display()));
        assert_eq!(result["frames"], 384000);
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in [
                "Select takes.png",
                "Choose phrases.png",
                "Hard cut.png",
                "Comp track.png",
            ] {
                let dest = std::path::PathBuf::from(&folder).join(name);
                assert!(!dest.exists());
                fs::copy(target.join(name), dest).unwrap();
            }
        }
        fs::remove_dir_all(target).unwrap();
    }
}
