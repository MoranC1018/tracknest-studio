//! Generated dry take and ten software returns. The original signal marks
//! two beats exactly, once before and once after the third bar begins.
use super::*;
use crate::commands::Command;
use serde_json::{json, Value};
const VIEWS: [&str; 3] = ["Wired return", "Compare ten runs", "Place the guide"];
const PROBES: [i64; 10] = [1440, 1438, 1444, 1440, 1439, 1441, 1442, 1440, 1436, 1439];
const EARLY: usize = 124_800;
const LATE: usize = 220_800;
const TAKE: usize = 118_560;
use super::excerpt_gate::{deliver, manifest, wave};
fn photo(r: &mut Rig, folder: &Path, index: usize) -> Result<()> {
    need(
        !r.app.notice().contains(['\\', '/']),
        "Unexpected path in timing status",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[index])))
}
fn timing(r: &mut Rig, folder: &Path) -> Result<Vec<i64>> {
    settle(r)?;
    let before = serde_json::to_vec(&r.app.session.p).map_err(err)?;
    find_gate::action(r, "input delay", "wired")?;
    r.hit("check-devices")?;
    press(r, "timing-start", false)?;
    r.app.checked_ports(device::Endpoints {
        input: "Generated return".into(),
        output: "Silent output".into(),
        input_rate: 44_100,
        output_rate: RATE,
        input_channels: 2,
        output_channels: 2,
        binding: None,
    });
    press(r, "timing-back", false)?;
    press(r, "input-one", false)?;
    press(r, "timing-setup", false)?;
    r.app.prepare_test_return(1440, Some(188_000))?;
    press(r, "timing-agree", false)?;
    r.press("timing-start")?;
    r.hit("simulated-input")?;
    r.hit("timing-live")?;
    need(
        r.hit("discard-take").is_err(),
        "A temporary return became a take",
    )?;
    photo(r, folder, 0)?;
    press(r, "transport-play", false)?;
    need(
        r.app.timing_readback().is_none(),
        "Cancelled test supplied a delay",
    )?;
    let mut actual = vec![];
    for &n in &PROBES {
        r.app.prepare_test_return(n, None)?;
        press(r, "timing-start", false)?; // each run requires another explicit check
        press(r, "timing-agree", false)?;
        press(r, "timing-start", false)?;
        let (runs, median, last) = r
            .app
            .timing_readback()
            .ok_or_else(|| format!("Missing stable measurement. {}", r.app.notice()))?;
        actual.push(last);
        need(
            runs == actual.len() && (last - n).abs() <= 1,
            "Measured return differs by more than one project frame",
        )?;
        if runs == 10 {
            need(median == 1440, "Unexpected median return")?;
        }
    }
    r.hit("timing-result")?;
    need(
        r.hit("timing-stats")?.bottom() < r.hit("monitor")?.top(),
        "Timing statistics hidden by status bar",
    )?;
    photo(r, folder, 1)?;
    need(
        before == serde_json::to_vec(&r.app.session.p).map_err(err)?
            && !r.app.session.dirty()
            && !r.app.session.can_undo(),
        "The timing check edited the blank song",
    )?;
    press(r, "timing-back", false)?;
    Ok(actual)
}

/// Dry pitched phrase, with a 30 ms arrival delay and two short alignment cues.
fn voice() -> Vec<f32> {
    let mut v = vec![0f32; 132_300];
    for (start, hz, length) in [
        (10143, 220., 15200),
        (28224, 329.63, 14900),
        (48069, 246.94, 18000),
        (68796, 293.66, 15400),
        (99666, 369.99, 12400),
        (113337, 329.63, 15500),
    ] {
        let mut phase = 0.;
        for (j, y) in v[start..start + length].iter_mut().enumerate() {
            let t = j as f64 / 44100.;
            let u = j as f64 / length as f64;
            phase += std::f64::consts::TAU * hz / 44100. * (1. + 0.003 * (t * 31.).sin());
            let tone = phase.sin() + 0.28 * (2. * phase).sin() + 0.10 * (3. * phase).sin();
            *y = (0.30 * tone * (std::f64::consts::PI * u).sin().powi(2)) as f32;
        }
    }
    v[1323 + 4410] = 0.56;
    v[1323 + 92610] = -0.60;
    v
}
fn perform(r: &mut Rig, folder: &Path) -> Result<(Id, Id, String)> {
    press(r, "page-Arrange", false)?;
    let s = &mut r.app.session;
    s.apply(Command::Name("Between Lines".into()))?;
    let rhythm = s.apply(Command::Create(Block::notes(
        "Markers",
        "deep-kick",
        3 * BAR,
        [0, BAR + 192, 2 * BAR + 144]
            .into_iter()
            .map(|at| Note::new(36, at, PPQ / 4))
            .collect(),
    )))?;
    let bed = s.apply(Command::Track {
        scope: 0,
        name: "Pulse".into(),
    })?;
    s.apply(Command::Place {
        track: bed,
        block: rhythm,
        at: 0,
    })?;
    s.apply(Command::Mix {
        track: bed,
        value: Mix {
            db: -15.,
            ..Default::default()
        },
    })?;
    settle(r)?;
    let origin = r.hit("arrange-canvas")?.left_top();
    r.click(origin + vec2(144. + 4. * 42., 12.));
    need(r.app.cursor() == BAR, "Missed the recording start")?;
    press(r, "prepare", false)?;
    let dry = voice();
    let hash = Asset::mono(dry.clone(), 44100)?.hash()?;
    let mut channels = Vec::with_capacity(2 * dry.len());
    for &x in &dry {
        channels.extend([x, -0.95]);
    }
    r.app.simulate_checked_take(&channels)?;
    r.frame(vec![]);
    r.hit("simulated-input")?;
    press(r, "transport-play", true)?;
    let id = r.app.focus();
    let p = &r.app.session.p;
    need(
        p.pending_takes[&id].frame == 120000 && p.media.len() == 1 && p.media.contains_key(&hash),
        "The dry line or original cue changed",
    )?;
    press(r, "timing-use", false)?;
    r.hit("timing-reset")?;
    need(r.app.session.p.uses(id) == 0, "Preview placed a take")?;
    photo(r, folder, 2)?;
    press(r, "place-recorded", true)?;
    let clip = *r.app.selected().first().ok_or("Missing recorded clip")?;
    let s = &mut r.app.session;
    need(
        s.undo() && s.p.pending_takes.contains_key(&id) && s.redo(),
        "Placement was not one undoable edit",
    )?;
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    s.apply(Command::Tempo {
        at: 2 * BAR,
        bpm: 90000,
    })?;
    need(
        s.p.start(s.p.clip(clip).ok_or("Missing restored clip")?) == TAKE as u64,
        "Tempo edit moved the recorded line",
    )?;
    Ok((id, clip, hash))
}

fn landmarks(samples: &[f32], start: usize) -> Result<()> {
    for (index, sign) in [(EARLY, 1f32), (LATE, -1.)] {
        let frame = index - TAKE + start;
        let mut peaks = [0usize; 2];
        for (ch, mark) in peaks.iter_mut().enumerate() {
            let slot = |i: usize| samples[i * 2 + ch] * sign;
            let peak = (frame - 128..=frame + 128)
                .max_by(|&a, &b| slot(a).total_cmp(&slot(b)))
                .unwrap();
            need(
                peak == frame && slot(peak) > 0.05,
                "A dry landmark moved or went silent",
            )?;
            *mark = peak;
        }
        need(peaks[0] == peaks[1], "A channel moved")?;
    }
    Ok(())
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut r = Rig::new(980., 640.);
    let actual = timing(&mut r, folder)?;
    let (id, clip, hash) = perform(&mut r, folder)?;
    let file = folder.join("Between Lines.nest");
    storage::save(&r.app.session.p, &file)?;
    let before = fs::read(&file).map_err(err)?;
    need(
        !before.windows(16).any(|s| s == b"Generated return"),
        "An endpoint leaked into the session",
    )?;
    let mut r = Rig::new(1360., 800.);
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    let p = &r.app.session.p;
    let channel = p.owner(clip).ok_or("No recorded track")?.id;
    let n = p.song_frames();
    need(
        p.media.len() == 1
            && p.media[&hash].hash()? == hash
            && p.pending_takes.is_empty()
            && p.start(p.clip(clip).ok_or("Missing reopened clip")?) == TAKE as u64
            && p.frame(BAR + 192) == EARLY as u64
            && p.frame(2 * BAR + 144) == LATE as u64
            && n == 344_000
            && r.app.timing_readback().is_none(),
        "Reopen changed a recording or retained a device preference",
    )?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    for (action, file) in [
        ("export-wav", "Delivery.wav"),
        ("export-flac", "Delivery.flac"),
        ("export-stems", "Stems"),
        ("export-blocks", "Blocks"),
    ] {
        press(&mut r, action, false)?;
        deliver(&mut r, folder, file)?;
    }
    let stem = wave(&folder.join(format!("Stems/track-002-{channel}.wav")))?;
    let block = wave(&folder.join(format!("Blocks/item-{clip}-block-{id}.wav")))?;
    need(
        stem.len() == n as usize * 2 && block.len() == 144000 * 2,
        "Unexpected dry export lengths",
    )?;
    landmarks(&stem, TAKE)?;
    landmarks(&block, 0)?;
    let data = manifest(&folder.join("Blocks"))?;
    let sum = accept::reconstruction(&r.app.session.p, &folder.join("Stems"), 0)?;
    need(
        data["files"][1]["start_frame"] == TAKE
            && sum < 1e-6
            && before == fs::read(file).map_err(err)?,
        "Misaligned blocks, stem sum or saved data",
    )?;
    Ok(
        json!({"source_rate":44100,"probes":actual,"requested":PROBES,"median_frames":1440,"hardware":false,
        "dry_sha256":hash,"clip":clip,"block":id,"track":channel,"frames":n,"original_start":120000,"start":TAKE,
        "markers":[EARLY,LATE],"stem_error":sum,"tempo":[96,120,90],"source_frames":132300}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ten_returns_then_record_and_place_across_tempo_with_sample_exact_exported_cues() {
        let root = crate::scratch::dir("return-check");
        let path = root.join("Timing");
        let report = verify(&path).unwrap();
        assert_eq!(report["median_frames"], 1440);
        assert_eq!(report["markers"], json!([124800, 220800]));
        assert_eq!(report["hardware"], false);
        assert_eq!(report["probes"].as_array().unwrap().len(), 10);
        for name in VIEWS {
            let image = path.join(format!("{name}.png"));
            assert!(image.is_file());
            if let Some(out) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
                fs::copy(&image, Path::new(&out).join(image.file_name().unwrap())).unwrap();
            }
        }
        if let Some(out) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            fs::write(
                Path::new(&out).join("Wired.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }
}
