//! Follow a synthetic stereo phrase from a blank editor to embedded media and
//! delivered files. Reference calculations operate on independent sample arrays.
use super::*;
use crate::commands::Command;
use serde_json::{json, Value};
use std::f64::consts::TAU;
const HZ: usize = 44100;
const N: usize = HZ * 4;
const OFFSET: std::ops::Range<usize> = HZ..3 * HZ;
const MATCH: std::ops::Range<usize> = HZ / 2..7 * HZ / 2;

fn make_input(path: &Path) -> Result<Vec<[f64; 2]>> {
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: HZ as u32,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .map_err(err)?;
    let mut reference = Vec::with_capacity(N);
    for i in 0..N {
        let beat = i / (HZ / 2);
        let t = (i % (HZ / 2)) as f64 / HZ as f64;
        let note = [
            246.94165, 293.66477, 440., 493.8833, 369.99442, 293.66477, 220., 246.94165,
        ][beat];
        let pulse = TAU * note * t;
        let decay = [4., 8., 3., 6., 4., 5., 6., 3.][beat];
        let edge = (t * 100.).min(1.) * ((0.5 - t) * 14.).min(1.);
        let mut left = 0.52 * edge * (-t * decay).exp() * (pulse.sin() + 0.17 * (2. * pulse).sin());
        if OFFSET.contains(&i) {
            left += 0.125
        }
        let y = t % 0.25;
        let f = if t < 0.25 { 123.47 } else { 184.997 };
        let right = (if t < 0.25 { 0.34 } else { 0.19 })
            * (1. - (-y * 250.).exp())
            * (-y * 18.).exp()
            * ((TAU * f * y).sin() + 0.32 * (TAU * 3. * f * y).sin())
            * ((0.25 - y) * 80.).min(1.);
        let x = [left as f32, right as f32];
        for v in x {
            w.write_sample(v).map_err(err)?;
        }
        reference.push(x.map(f64::from));
    }
    w.finalize().map_err(err)?;
    Ok(reference)
}

// Deliberately use a destructive reference at native rate. This shares neither
// source addressing nor transform composition with the playback implementation.
fn oracle(data: &mut [[f64; 2]]) -> (f64, f64) {
    let reversed: Vec<f64> = data[OFFSET].iter().rev().map(|s| s[0]).collect();
    let dc = reversed.iter().sum::<f64>() / reversed.len() as f64;
    for (row, v) in data[OFFSET].iter_mut().zip(reversed) {
        row[0] = v - dc
    }
    let high = data[MATCH]
        .iter()
        .flatten()
        .map(|v| v.abs())
        .fold(0_f64, f64::max);
    let scale = 10_f64.powf(-1. / 20.) / high;
    for v in data[MATCH].iter_mut().flatten() {
        *v *= scale
    }
    (dc, scale)
}

fn compare(file: &Asset, data: &[[f64; 2]]) -> Result<f64> {
    need(
        file.channels == 2 && file.rate == RATE && file.frames == 4 * RATE as u64,
        "Unexpected source repair output format",
    )?;
    let mut actual = file.reader()?;
    let mut error = 0.0_f64;
    for i in 0..4 * RATE as usize {
        let a = i * HZ / RATE as usize;
        let b = (a + 1).min(N - 1);
        let u = (i * HZ % RATE as usize) as f64 / RATE as f64;
        for (ch, value) in actual.get(i as u64)?.iter().enumerate() {
            let target = (1. - u) * data[a][ch] + u * data[b][ch];
            need(
                value.is_finite(),
                "A source repair produced an invalid output sample",
            )?;
            error = error.max((target - f64::from(*value)).abs());
        }
    }
    need(error < 2e-6, &format!("Source repair sample error {error}"))?;
    Ok(error)
}

fn apply(r: &mut Rig, key: &str) -> Result<()> {
    let rev = r.app.session.rev;
    r.press(key)?;
    r.await_job()?;
    r.frame(vec![]);
    r.await_job()?;
    r.frame(vec![]);
    need(
        r.app.session.rev == rev + 1 && !r.app.active(),
        &format!("{key} failed to apply once. {}", r.app.notice()),
    )
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let wav = folder.join("Turnaround.wav");
    let mut reference = make_input(&wav)?;
    let source = Asset::wav(&wav)?;
    let hash = source.hash()?;
    let (dc, scale) = oracle(&mut reference);
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    need(
        !r.app.active() && r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Expected silent blank session",
    )?;
    r.drop_files(vec![wav.clone()])?;
    r.app
        .session
        .apply(Command::Name("Restored phrase".into()))?;
    let block = r.app.focus();
    r.press("channel-repair")?;
    r.press("range-L")?;
    let lane = r.hit("channel-wave-0")?;
    let offset = vec2(lane.width() * 0.25, 0.);
    r.drag(lane.left_center() + offset, lane.right_center() - offset);
    apply(&mut r, "repair-reverse")?;
    apply(&mut r, "repair-dc")?;
    r.screenshot(&folder.join("Repair left.png"))?;
    let rev = r.app.session.rev;
    for key in ["repair-before", "repair-after"] {
        r.press(key)?;
        need(
            !r.app.active() && r.app.session.rev == rev,
            "Comparison altered the source or started a device",
        )?;
    }
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 780.));
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("range-Both")?;
    let lane = r.hit("channel-wave-1")?;
    let trim = vec2(lane.width() * 0.125, 0.);
    r.drag(lane.left_center() + trim, lane.right_center() - trim);
    r.press("range-units")?;
    let before = r.app.session.p.blocks[&block].clone();
    apply(&mut r, "repair-normalize")?;
    r.screenshot(&folder.join("Stereo normalization.png"))?;
    let after = r.app.session.p.blocks[&block].clone();
    need(
        before != after
            && r.app.session.undo()
            && r.app.session.p.blocks[&block] == before
            && r.app.session.redo()
            && r.app.session.p.blocks[&block] == after,
        "Repair undo or redo changed the wrong definition",
    )?;
    r.press("page-Arrange")?;
    let bin = r.hit(&format!("bin-{block}"))?.center();
    let track = r.hit("drop-0")?.left_center() + vec2(3., 0.);
    r.drag(bin, track);
    let s = &mut r.app.session;
    s.apply(Command::Master {
        db: 0.,
        return_db: -6.,
    })?;
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    need(
        s.p.tracks.len() == 1
            && s.p.tracks[0].clips.len() == 1
            && s.p.tracks[0].clips[0].block == block,
        "Could not place repaired phrase",
    )?;
    let path = folder.join("Restored phrase.nest");
    storage::save(&s.p, &path)?;
    let bytes = fs::read(&path).map_err(err)?;
    need(bytes.starts_with(b"TRACKN05"), "Repair header missing")?;
    let mut opened = Rig::new(980., 640.);
    opened.app.launch_file(path.clone());
    opened.await_job()?;
    let p = &opened.app.session.p;
    need(
        !opened.app.active()
            && p.media.len() == 1
            && p.media[&hash].hash()? == hash
            && p.blocks == s.p.blocks
            && p.tracks == s.p.tracks
            && p.tempos == s.p.tempos,
        "Repairs or source identity changed after reopen",
    )?;
    let cancel = AtomicBool::new(false);
    for (file, mode) in [
        ("Print.wav", Output::Float),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
    ] {
        formats::export(p, &folder.join(file), mode, 0, &cancel)?;
    }
    let bounce = formats::bounce(p, &p.tracks[0].clips[0], 0)?;
    let mut error = compare(&bounce, &reference)?;
    for file in ["Print.wav", "Stems", "Blocks"] {
        let mut view = folder.join(file);
        if view.is_dir() {
            let m: Value =
                serde_json::from_slice(&fs::read(view.join("manifest.json")).map_err(err)?)
                    .map_err(err)?;
            view.push(
                m["files"][0]["file"]
                    .as_str()
                    .ok_or("Missing repaired output")?,
            );
        }
        error = error.max(compare(&Asset::wav(&view)?, &reference)?)
    }
    let stem_error = accept::reconstruction(p, &folder.join("Stems"), 0)?;
    need(
        fs::read(&path).map_err(err)? == bytes && Asset::wav(&wav)?.hash()? == hash,
        "Project or waveform source modified by verification",
    )?;
    Ok(
        json!({"source_rate":HZ,"source_frames":N,"source_sha256":hash,"reverse_and_dc_left":[OFFSET.start,OFFSET.end],"normalize_both":[MATCH.start,MATCH.end],"left_offset":dc,"multiplier":scale,"peak_target_dbfs":-1,"version":5,"tempo":[96,120],"frames":4*RATE,"float_outputs_checked":4,"sample_error":error,"stem_error":stem_error,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phrase_repairs_survive_reopen_in_the_bounce_master_stem_and_block() {
        let dir = std::env::temp_dir().join(format!("Tracknest-repair-{}", Project::new().id));
        let result = verify(&dir).unwrap_or_else(|e| panic!("{} {e}", dir.display()));
        assert_eq!(result["frames"], 192000);
        assert_eq!(result["float_outputs_checked"], 4);
        assert!((result["left_offset"].as_f64().unwrap() - 0.125).abs() < 0.001);
        assert!(result["multiplier"].as_f64().unwrap() > 1.);
        assert!(result["sample_error"].as_f64().unwrap() < 2e-6);
        assert!(result["stem_error"].as_f64().unwrap() < 2e-6);
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in ["Repair left.png", "Stereo normalization.png"] {
                let dest = std::path::PathBuf::from(&path).join(name);
                assert!(!dest.exists());
                fs::copy(dir.join(name), dest).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
