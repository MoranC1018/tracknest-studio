//! A pair of dry inputs with a known time offset. This path never opens a stream.
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};
use std::f32::consts::TAU;
const INPUT: u32 = 44100;
const START: u64 = 120000;
const TRIM: u64 = 360;
const PLACED: u64 = START - TRIM;
const PRINT: u64 = 4 * RATE as u64;
const END_FRAME: u64 = 336000;

fn source() -> (Vec<f32>, Vec<[f32; 2]>) {
    let count = 4 * INPUT;
    let mut input = Vec::with_capacity(count as usize * 4);
    let mut pair = Vec::with_capacity(count as usize);
    let mut l = 0f32;
    let mut r = 0f32;
    for i in 0..count {
        let t = i as f32 / INPUT as f32;
        let beat = if t < 2.5 {
            t * 1.6
        } else {
            4. + (t - 2.5) * 2.
        };
        let k = beat as usize;
        let tone = |note: f32| 440. * 2f32.powf((note - 69.) / 12.);
        let left = [64., 62., 60., 67., 69., 67., 64., 62.][k];
        let right = [48., 55., 52., 55., 45., 55., 52., 48.][k];
        l = (l + TAU * tone(left) * (1. + 0.004 * (TAU * 5. * t).sin()) / INPUT as f32) % TAU;
        r = (r + TAU * tone(right) / INPUT as f32) % TAU;
        let amp = |s: f32| (16. * s.fract()).min(1.) * (1. - s.fract()).powf(1.35);
        let mut a = 0.55 * amp(beat) * (l.sin() + 0.25 * (2. * l).sin());
        let b = 0.38 * amp(beat * 2.) * (r.sin() + 0.4 * (3. * r).sin());
        if (INPUT..2 * INPUT).contains(&i) {
            a = 0.18 * (TAU * 1170. * t).sin()
        }
        pair.push([a, b]);
        // The two unused ports would corrupt the recording and light a clip
        // warning if the four hardware inputs were accidentally folded together.
        input.extend_from_slice(&[b, a, 1.1, -1.1]);
    }
    (input, pair)
}
fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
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
fn build(r: &mut Rig, folder: &Path) -> Result<(Id, String, Vec<[f32; 2]>)> {
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty() && !r.app.active(),
        "Expected a blank project",
    )?;
    let session = &mut r.app.session;
    session.apply(Command::Name("Two inputs".into()))?;
    session.apply(Command::Tempo {
        at: 2 * BAR,
        bpm: 120000,
    })?;
    let pulse = session.apply(Command::Create(Block::notes(
        "Footsteps",
        "deep-kick",
        3 * BAR,
        [0, 2, 4, 6, 7, 8, 10, 11]
            .iter()
            .map(|i| Note::new(36, i * PPQ, PPQ / 3))
            .collect(),
    )))?;
    let bed = session.apply(Command::Track {
        scope: 0,
        name: "Pulse".into(),
    })?;
    session.apply(Command::Place {
        track: bed,
        block: pulse,
        at: 0,
    })?;
    session.apply(Command::Mix {
        track: bed,
        value: Mix {
            db: -15.,
            ..Default::default()
        },
    })?;
    r.frame(vec![]);
    r.frame(vec![]);
    let ruler = r.hit("arrange-canvas")?.left_top();
    r.click(ruler + vec2(144. + 4. * 42., 12.));
    need(r.app.cursor() == BAR, "Cue failed to reach bar two")?;
    r.press("prepare")?;
    r.app.simulate_equipment()?;
    settle(r)?;
    press(r, "choose-devices", false)?;
    press(r, "port-input-2", false)?;
    press(r, "port-output-2", false)?;
    r.hit("port-input-picked-2")?;
    r.hit("port-output-picked-2")?;
    need(
        r.app.rehearsal_devices()? == (None, false),
        "A tentative choice changed a device",
    )?;
    r.screenshot(&folder.join("Choose devices.png"))?;
    press(r, "ports-confirm", false)?;
    need(
        r.app.rehearsal_devices()? == (Some(4), true),
        "A generated input or output was not selected",
    )?;
    r.press("input-stereo")?;
    r.press("input-swap")?;
    need(!r.app.active(), "A device opened before the take")?;
    r.screenshot(&folder.join("Choose inputs.png"))?;
    let (inputs, pair) = source();
    let hash = Asset::pcm(pair.clone(), INPUT, 2)?.hash()?;
    r.app.simulate_checked_take(&inputs)?;
    r.frame(vec![]);
    r.frame(vec![]);
    for control in [
        "simulated-input",
        "take-wave-l",
        "take-wave-r",
        "input-level-l",
        "input-level-r",
    ] {
        r.hit(control)?;
    }
    r.screenshot(&folder.join("Stereo take.png"))?;
    r.press("transport-play")?;
    r.await_job()?;
    let take = r.app.focus();
    let p = &r.app.session.p;
    need(
        !r.app.active()
            && p.pending_takes[&take].frame == START
            && p.media[&hash].hash()? == hash
            && p.media.len() == 1
            && p.tracks.len() == 1
            && p.uses(take) == 0,
        "Dry pair, timing or placement changed",
    )?;
    Ok((take, hash, pair))
}
fn place(r: &mut Rig, folder: &Path, take: Id) -> Result<Id> {
    let before = folder.join("Two inputs.nest");
    storage::save(&r.app.session.p, &before)?;
    let pending = fs::read(&before).map_err(err)?;
    need(pending.starts_with(b"TRACKN07"), "Missing portable cue")?;
    *r = Rig::new(1280., 790.);
    r.app.launch_file(before.clone());
    r.await_job()?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.double(&format!("bin-{take}"))?;
    r.await_job()?;
    need(
        r.app.focus() == take && r.app.page == Page::Create,
        "Could not edit the saved take",
    )?;
    r.press("channel-range")?;
    r.press("range-L")?;
    let lane = r.hit("channel-wave-0")?;
    let at = |f: f32| lane.left_center() + vec2(f * lane.width(), 0.);
    r.drag(at(0.25), at(0.5));
    r.press("range-silence")?;
    let channels = r.app.session.p.blocks[&take]
        .route()
        .ok_or("No channel editing")?;
    need(
        channels.inputs[0].envelope.len() == 1 && channels.inputs[1].envelope.is_empty(),
        "Unexpected channel repair",
    )?;
    let span = channels.inputs[0].envelope[0];
    need(
        span.from == 44100 && span.to == 88200,
        "Incorrect source interval",
    )?;
    r.press("take-delay")?;
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("7.5".into())]);
    key(r, Key::Enter, Modifiers::NONE);
    r.screenshot(&folder.join("Place take.png"))?;
    r.press("place-recorded")?;
    let clip = *r.app.selected().first().ok_or("New take not selected")?;
    let p = &r.app.session.p;
    need(
        p.start(p.clip(clip).ok_or("No placement")?) == PLACED
            && p.pending_takes.is_empty()
            && p.tracks.len() == 2,
        "Correction was rounded, duplicated or unplaced",
    )?;
    r.press("audio-later")?;
    let s = &mut r.app.session;
    need(
        s.p.start(s.p.clip(clip).unwrap()) == PLACED + 1
            && s.undo()
            && s.undo()
            && s.p.pending_takes.contains_key(&take)
            && s.redo()
            && s.redo()
            && s.undo(),
        "Nudge or undo changed a take or cue",
    )?;
    r.frame(vec![]);
    r.press("fit")?;
    r.screenshot(&folder.join("Exact placement.png"))?;
    need(
        fs::read(&before).map_err(err)? == pending,
        "The first project was overwritten",
    )?;
    Ok(clip)
}

fn samples(path: &Path, pair: &[[f32; 2]], start: u64, total: u64) -> Result<f32> {
    let mut wave = hound::WavReader::open(path).map_err(err)?;
    need(
        wave.duration() as u64 == total
            && wave.spec().channels == 2
            && wave.spec().sample_rate == RATE,
        "Unexpected recorded file format",
    )?;
    let mut read = wave.samples::<f32>();
    let mut largest = 0f32;
    let mut energy = [0f32; 2];
    let get = |i: usize| {
        let mut s = pair[i];
        if (44100..88200).contains(&i) {
            s[0] = 0.
        }
        s
    };
    for n in 0..total {
        let want = if (start..start + PRINT).contains(&n) {
            let x = (n - start) as f64 * f64::from(INPUT) / f64::from(RATE);
            let i = x as usize;
            let a = get(i);
            let b = get((i + 1).min(pair.len() - 1));
            [0, 1].map(|k| a[k] + (b[k] - a[k]) * x.fract() as f32)
        } else {
            [0.; 2]
        };
        for (i, target) in want.iter().enumerate() {
            let observed = read.next().ok_or("Short file")?.map_err(err)?;
            need(observed.is_finite(), "Invalid take samples")?;
            largest = largest.max((target - observed).abs());
            energy[i] += observed * observed;
        }
    }
    need(
        energy.iter().all(|n| *n > 1.) && read.next().is_none() && largest < 2e-6,
        &format!("Input timing or channels differ by {largest}"),
    )?;
    Ok(largest)
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut r = Rig::new(980., 640.);
    let (take, hash, pair) = build(&mut r, folder)?;
    let (input_channels, has_output) = r.app.rehearsal_devices()?;
    need(has_output, "The output selection was lost during a take")?;
    let clip = place(&mut r, folder, take)?;
    let path = folder.join("Placed pair.nest");
    storage::save(&r.app.session.p, &path)?;
    let bytes = fs::read(&path).map_err(err)?;
    // A fresh window has no physical selection from the saved song.
    let mut reopened = Rig::new(1280., 790.);
    reopened.app.launch_file(path.clone());
    settle(&mut reopened)?;
    reopened.app.simulate_equipment()?;
    need(
        reopened.app.rehearsal_devices()? == (None, false),
        "A project selected equipment in a new window",
    )?;
    let before = serde_json::to_vec(&reopened.app.session.p).map_err(err)?;
    press(&mut reopened, "monitor", false)?;
    press(&mut reopened, "monitor-mute", false)?;
    press(&mut reopened, "choose-output", false)?;
    need(
        reopened.hit("port-input-0").is_err(),
        "An output check offered recording devices",
    )?;
    press(&mut reopened, "port-output-2", false)?;
    reopened.hit("port-output-picked-2")?;
    reopened.screenshot(&folder.join("Listening output.png"))?;
    press(&mut reopened, "ports-confirm", false)?;
    let output_only = reopened.app.rehearsal_devices()? == (None, true);
    let (silent, health) = reopened.app.rehearse_monitor(480)?;
    let p = reopened.app.session.p.clone();
    let changed_mix = serde_json::to_vec(&p).map_err(err)? != before;
    need(
        output_only
            && !changed_mix
            && !reopened.app.session.dirty()
            && health.delivered_frames == END_FRAME
            && silent.iter().all(|f| *f == [0.; 2]),
        "Changing output altered the session, input or monitor delivery",
    )?;

    let channel = p.owner(clip).ok_or("No printed track")?.id;
    need(
        bytes.starts_with(b"TRACKN03")
            && p.pending_takes.is_empty()
            && p.start(p.clip(clip).unwrap()) == PLACED
            && p.media[&hash].hash()? == hash,
        "Unexpected reopened placement, format or audio",
    )?;
    let cancel = AtomicBool::new(false);
    for (name, mode) in [
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
    ] {
        formats::export(&p, &folder.join(name), mode, 0, &cancel)?;
    }
    let direct = samples(
        &folder.join(format!("Stems/track-002-{channel}.wav")),
        &pair,
        PLACED,
        END_FRAME,
    )?;
    let block = samples(
        &folder.join(format!("Blocks/item-{clip}-block-{take}.wav")),
        &pair,
        0,
        PRINT,
    )?;
    let sum = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("Blocks/manifest.json")).map_err(err)?)
            .map_err(err)?;
    need(
        manifest["files"][1]["start_frame"] == PLACED && fs::read(&path).map_err(err)? == bytes,
        "Changed placement metadata or saved file",
    )?;
    Ok(
        json!({"version":7,"placed_version":3,"source_rate":INPUT,"source_frames":pair.len(),"inputs":[2,1],"dry_sha256":hash,"recorded_start":START,
    "equipment":{"input_channels":input_channels,"output_only":output_only,"changed_mix":changed_mix},"manual_advance":TRIM,"printed_start":PLACED,"printed_length":PRINT,"frames":END_FRAME,"tempo":[96,120],"left_silence":[44100,88200],
    "sample_error":direct.max(block),"stem_error":sum,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_pair_reopens_after_a_timing_correction_and_one_sided_repair() {
        let target = std::env::temp_dir().join(format!("Tracknest-route-{}", Project::new().id));
        let result = verify(&target).unwrap_or_else(|e| panic!("{} {e}", target.display()));
        assert_eq!(result["printed_start"], 119640);
        assert_eq!(result["equipment"]["input_channels"], 4);
        assert_eq!(result["equipment"]["output_only"], true);
        assert_eq!(result["equipment"]["changed_mix"], false);
        for file in ["Choose devices.png", "Listening output.png"] {
            assert!(
                target.join(file).is_file(),
                "Missing route evidence: {file}"
            );
        }
        for file in ["Two inputs.nest", "Placed pair.nest"] {
            let bytes = fs::read(target.join(file)).unwrap();
            for name in [
                "Four channel interface",
                "Headphones",
                "Built-in speakers",
                "Built-in microphone",
            ] {
                assert!(
                    !bytes.windows(name.len()).any(|w| w == name.as_bytes()),
                    "Device name entered a portable project"
                );
            }
        }
        assert!(result["stem_error"].as_f64().unwrap() < 2e-6);
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in [
                "Choose devices.png",
                "Listening output.png",
                "Choose inputs.png",
                "Stereo take.png",
                "Place take.png",
                "Exact placement.png",
            ] {
                let dest = std::path::PathBuf::from(&folder).join(name);
                assert!(!dest.exists());
                fs::copy(target.join(name), dest).unwrap();
            }
        }
        fs::remove_dir_all(target).unwrap();
    }
}
