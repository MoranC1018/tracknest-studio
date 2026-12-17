//! Native-rate point edits from a blank session through reopened files.
use super::*;
use crate::commands::Command;
use serde_json::{json, Value};

const HZ: u64 = 44100;
const LENGTH: u64 = 4 * HZ;
type Nodes = &'static [(u64, f64)];
// Four seconds. Start with a gentle dip, then lift the later phrase.
// The right channel has different positions to expose accidental linking.
const POINTS: [Nodes; 2] = [
    &[(22050, 1.10), (51800, 0.25), (83800, 0.55), (132300, 1.45)],
    &[(26460, 0.74), (87318, 1.10), (149940, 0.56)],
];

fn reference(nodes: Nodes, f: u64) -> f64 {
    let mut a = (0, 1.);
    for b in nodes.iter().copied().chain([(LENGTH - 1, 1.)]) {
        if f <= b.0 {
            let u = (f - a.0) as f64 / (b.0 - a.0) as f64;
            return a.1 + u * (b.1 - a.1);
        }
        a = b;
    }
    unreachable!()
}

fn compare(path: &Path, source: &Asset, muted: u64) -> Result<f64> {
    let mut file = hound::WavReader::open(path).map_err(err)?;
    let spec = file.spec();
    need(
        spec.channels == 2
            && spec.sample_rate == RATE
            && spec.sample_format == hound::SampleFormat::Float
            && file.duration() == 4 * RATE,
        "Unexpected gain export format",
    )?;
    let mut samples = file.samples::<f32>();
    let mut original = source.reader()?;
    let mut worst = 0.0_f64;
    // Calculate directly from the untouched source in f64, without using the
    // channel processor, envelope lookup or the engine's interpolation code.
    for frame in 0..4 * RATE as u64 {
        let f = frame * HZ;
        let a = f / (RATE as u64);
        let b = (a + 1).min(LENGTH - 1);
        let u = (f % RATE as u64) as f64 / RATE as f64;
        let left = original.get(a)?;
        let right = original.get(b)?;
        for i in 0..2 {
            let adjust = |v: f32, pos| {
                if i == 0 && pos == muted {
                    0.
                } else {
                    v as f64 * reference(POINTS[i], pos)
                }
            };
            let expected = adjust(left[i], a) * (1. - u) + adjust(right[i], b) * u;
            let actual = samples.next().ok_or("Short gain export")?.map_err(err)? as f64;
            need(actual.is_finite(), "Non-finite gain export")?;
            worst = worst.max((actual - expected).abs());
        }
    }
    need(
        samples.next().is_none() && worst < 2e-6,
        &format!("Sample mismatch in gain export ({worst})"),
    )?;
    Ok(worst)
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let wav = folder.join("Harbour lights.wav");
    stereo_gate::make_input(&wav)?;
    let original = Asset::wav(&wav)?;
    let hash = original.hash()?;
    let mut reader = original.reader()?;
    let mut peak = (0, 0.);
    for i in 0..LENGTH {
        let value = reader.get(i)?[0].abs();
        if value > peak.1 {
            peak = (i, value)
        }
    }
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    need(
        !r.app.active() && r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Expected a blank editor",
    )?;
    r.drop_files(vec![wav.clone()])?;
    r.app
        .session
        .apply(Command::Name("Phrase balance".into()))?;
    let id = r.app.focus();
    let rev = r.app.session.rev;
    r.press("channel-peak-0")?;
    r.await_job()?;
    r.frame(vec![]);
    need(
        r.app.session.rev == rev,
        "Source navigation changed the project",
    )?;
    r.screenshot(&folder.join("Sample detail.png"))?;
    r.press("range-silence")?;
    let span = r.app.session.p.blocks[&id].route().unwrap().inputs[0].envelope[0];
    need(
        (span.from, span.to) == (peak.0, peak.0 + 1) && span.gain == [0.; 2],
        "A single sample edit missed the peak",
    )?;
    need(
        r.app.session.undo()
            && r.app.session.p.blocks[&id].route().unwrap().neutral()
            && r.app.session.redo(),
        "Sample repair undo failed",
    )?;
    r.frame(vec![]);
    r.press("wave-fit")?;
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(1240., 776.));
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("channel-curve")?;
    for (i, nodes) in POINTS.iter().enumerate() {
        r.press(if i == 0 { "range-L" } else { "range-R" })?;
        let row = r.hit(&format!("channel-wave-{i}"))?;
        for &(frame, gain) in *nodes {
            let x = (frame as f64 + 0.5) / LENGTH as f64;
            let y = 6. + (row.height() - 12.) * (1. - gain.sqrt() as f32 / 2.);
            r.click(row.min + vec2(x as f32 * row.width(), y));
        }
        let points = &r.app.session.p.blocks[&id].route().unwrap().inputs[i].curve;
        need(
            points.len() == nodes.len()
                && points.iter().zip(*nodes).all(|(p, &(frame, gain))| {
                    p.frame == frame && (p.gain as f64 - gain).abs() < 2e-6
                }),
            "The gain editor did not keep the specified native points",
        )?;
    }
    r.press("range-Both")?;
    r.press("curve-next")?;
    r.press("curve-next")?;
    r.press("curve-next")?;
    r.screenshot(&folder.join("Gain curves.png"))?;
    r.press("page-Arrange")?;
    let bin = r.hit(&format!("bin-{id}"))?.center();
    let drop = r.hit("drop-0")?.left_center() + vec2(3., 0.);
    r.drag(bin, drop);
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
            && s.p.tracks[0].clips[0].block == id,
        "Could not place edited source",
    )?;
    let file = folder.join("Phrase balance.nest");
    storage::save(&s.p, &file)?;
    let before = fs::read(&file).map_err(err)?;
    need(
        before.starts_with(b"TRACKN04"),
        "Missing gain envelope project header",
    )?;
    let mut reopened = Rig::new(980., 640.);
    reopened.app.launch_file(file.clone());
    reopened.await_job()?;
    let p = &reopened.app.session.p;
    need(
        !reopened.app.active()
            && p.blocks == s.p.blocks
            && p.tracks == s.p.tracks
            && p.tempos == s.p.tempos
            && p.media[&hash].hash()? == hash,
        "Gain edits or project identity changed on reopen",
    )?;
    let cancel = AtomicBool::new(false);
    let mut error = 0.0_f64;
    for (name, mode) in [
        ("Print.wav", Output::Float),
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
    ] {
        let path = folder.join(name);
        formats::export(p, &path, mode, 0, &cancel)?;
        let print = if path.is_dir() {
            let manifest: Value =
                serde_json::from_slice(&fs::read(path.join("manifest.json")).map_err(err)?)
                    .map_err(err)?;
            path.join(
                manifest["files"][0]["file"]
                    .as_str()
                    .ok_or("No printed file")?,
            )
        } else {
            path
        };
        error = error.max(compare(&print, &original, peak.0)?)
    }
    let stem_error = accept::reconstruction(p, &folder.join("Stems"), 0)?;
    need(
        before == fs::read(file).map_err(err)? && Asset::wav(&wav)?.hash()? == hash,
        "Source or project modified by playback checks",
    )?;
    let inputs = &p.blocks[&id].route().unwrap().inputs;
    Ok(
        json!({"source_rate":HZ,"source_frames":LENGTH,"sample_edit":peak.0,"gain_format":4,"source_sha256":hash,
        "points":[inputs[0].curve.len(),inputs[1].curve.len()],"tempo":[96,120],"frames":4*RATE,"outputs_checked":3,
        "sample_error":error,"stem_error":stem_error,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_gain_prints_match_the_original_at_each_resampled_position() {
        let folder = std::env::temp_dir().join(format!("Tracknest-gain-{}", Project::new().id));
        let result = verify(&folder).unwrap_or_else(|e| panic!("{} {e}", folder.display()));
        assert_eq!(result["frames"], 192000);
        assert_eq!(result["source_rate"], 44100);
        assert_eq!(result["points"], serde_json::json!([4, 3]));
        assert_eq!(result["outputs_checked"], 3);
        assert!(result["sample_error"].as_f64().unwrap() < 2e-6);
        assert!(result["stem_error"].as_f64().unwrap() < 2e-6);
        fs::remove_dir_all(folder).unwrap();
    }
}
