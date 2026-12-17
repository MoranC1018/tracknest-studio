//! A synthetic two-input repair, starting from the ordinary blank editor.
//! Only generated content and the packaged application's own controls are used.
use super::*;
use crate::{
    channels::{Layout, SWAPPED},
    commands::Command,
};
use serde_json::{json, Value};
use std::f64::consts::TAU;

const HZ: u32 = 44_100;
const SOURCE: u64 = 4 * HZ as u64;

pub(super) fn make_input(path: &Path) -> Result<()> {
    let mut writer = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: HZ,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .map_err(err)?;
    for i in 0..SOURCE {
        let t = i as f64 / HZ as f64;
        let beat = (2. * t) as usize;
        let x = t - 0.5 * beat as f64;
        let hz = [
            220., 329.62756, 440., 391.99544, 293.66477, 220., 246.94165, 329.62756,
        ][beat];
        let edge = (x / 0.023).min(1.) * ((0.5 - x) / 0.12).min(1.);
        let phase = TAU * hz * x;
        let guide = 0.53
            * edge
            * (-x * 2.8).exp()
            * (phase.sin() + 0.18 * (phase * 2.).sin() + 0.07 * (phase * 3.).sin());
        // The guide has deliberate interference in one exact native range.
        let burst = if (HZ as u64..2 * HZ as u64).contains(&i) {
            0.28 * (TAU * 920. * x).sin() * edge
        } else {
            0.
        };
        let y = x % 0.25;
        let bass = 0.62 * (-y * 16.).exp() * (TAU * (61. * y + 7. * (1. - (-12. * y).exp()))).sin();
        let rhythm = if x < 0.25 {
            bass
        } else {
            bass * 0.28 + 0.1 * (TAU * 1900. * y).sin() * (-y * 33.).exp()
        };
        for value in [
            guide + burst,
            rhythm * (y / 0.003).min(1.) * ((0.25 - y) / 0.02).min(1.),
        ] {
            writer.write_sample(value as f32).map_err(err)?;
        }
    }
    writer.finalize().map_err(err)
}

fn compare(path: &Path, source: &Asset) -> Result<f32> {
    let mut printed = hound::WavReader::open(path).map_err(err)?;
    let spec = printed.spec();
    need(
        spec.channels == 2
            && spec.sample_rate == RATE
            && spec.sample_format == hound::SampleFormat::Float
            && printed.duration() == 4 * RATE,
        "Unexpected repair print format",
    )?;
    let mut samples = printed.samples::<f32>();
    let mut original = source.reader()?;
    let mut largest = 0f32;
    let mut side_energy = 0.;
    // Independent expectation from native-rate input. The deliberate cuts are
    // applied to individual samples before interpolation to the project rate.
    for frame in 0..4 * RATE {
        let x = frame as f64 * HZ as f64 / RATE as f64;
        let i = x as u64;
        let last = (i + 1).min(SOURCE - 1);
        let mut a = original.get(i)?;
        let mut b = original.get(last)?;
        for (pos, sample) in [(i, &mut a), (last, &mut b)] {
            if (HZ as u64..2 * HZ as u64).contains(&pos) {
                sample[0] = 0.;
                side_energy += sample[1] * sample[1]
            }
        }
        let [l, r] = [0, 1].map(|k| a[k] + (b[k] - a[k]) * x.fract() as f32);
        for expected in [0.85 * l + 0.15 * r, 0.15 * l + 0.85 * r] {
            let v = samples.next().ok_or("Short stereo print")?.map_err(err)?;
            need(v.is_finite(), "Non-finite channel sample")?;
            largest = largest.max((expected - v).abs());
        }
    }
    need(
        side_energy > 5. && samples.next().is_none() && largest < 2e-6,
        "The stereo WAV no longer matches the independent reference",
    )?;
    Ok(largest)
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let wav = folder.join("Harbour lights.wav");
    make_input(&wav)?;
    let original = Asset::wav(&wav)?;
    let hash = original.hash()?;
    let mut r = Rig::new(1240., 776.);
    r.frame(vec![]);
    need(
        r.app.session.p.blocks.is_empty() && !r.app.active(),
        "Expected a silent blank project",
    )?;
    r.drop_files(vec![wav.clone()])?;
    let b = r.app.focus();
    need(
        r.app.page == Page::Create && r.app.session.p.blocks[&b].source() == Some(hash.as_str()),
        "Stereo drop changed the source",
    )?;
    r.app
        .session
        .apply(Command::Name("Channel repair".into()))?;
    r.press("channel-range")?;
    r.press("range-L")?;
    let lane = r.hit("channel-wave-0")?;
    let point = |x: f32| lane.left_center() + vec2(lane.width() * x, 0.);
    let rev = r.app.session.rev;
    r.drag(point(0.25), point(0.50));
    need(
        rev == r.app.session.rev,
        "Selecting a range changed the project",
    )?;
    r.press("range-silence")?;
    need(
        r.app.session.undo()
            && r.app.session.p.blocks[&b].route().unwrap().neutral()
            && r.app.session.redo(),
        "Channel repair history mismatch",
    )?;
    let sides = &r.app.session.p.blocks[&b].route().unwrap().inputs;
    need(
        sides[0].envelope.len() == 1 && sides[1].envelope.is_empty(),
        "A range crossed input channels",
    )?;
    let span = sides[0].envelope[0];
    need(
        span.from == 44100 && span.to == 88200 && span.gain == [0.; 2],
        "A drag moved a repair boundary",
    )?;
    r.screenshot(&folder.join("Left range.png"))?;
    r.press("channel-mix")?;
    r.press("channel-swap")?;
    need(
        r.app.session.p.blocks[&b].route().unwrap().matrix == SWAPPED,
        "Swap did not reach the definition",
    )?;
    r.press("channel-cross")?;
    r.screenshot(&folder.join("Channel mix.png"))?;
    r.press("channel-split")?;
    let l = r.app.focus();
    need(
        r.app.session.p.blocks[&l].route().unwrap().layout == Layout::LeftPart,
        "No left contribution after split",
    )?;
    r.screenshot(&folder.join("Split parts.png"))?;
    r.press("channel-join")?;
    let joined = r.app.focus();
    need(
        joined != b && r.app.session.p.blocks[&joined].kind == r.app.session.p.blocks[&b].kind,
        "Rejoining changed the inputs",
    )?;
    r.press("page-Arrange")?;
    let bin = r.hit(&format!("bin-{joined}"))?.center();
    let lane = r.hit("drop-0")?;
    r.drag(bin, lane.left_center() + vec2(3., 0.));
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
            && s.p.tracks[0].clips[0].block == joined
            && s.p.media.len() == 1
            && s.p.blocks.len() == 4,
        "Repair placement or asset deduplication failed",
    )?;
    let file = folder.join("Channel repair.nest");
    storage::save(&s.p, &file)?;
    let mut opening = Rig::new(980., 640.);
    opening.app.launch_file(file.clone());
    opening.await_job()?;
    let p = &opening.app.session.p;
    need(
        !opening.app.active()
            && p.blocks == s.p.blocks
            && p.tracks == s.p.tracks
            && p.media[&hash].hash()? == hash,
        "Channel repair failed to reopen",
    )?;
    let cancel = AtomicBool::new(false);
    for (name, mode) in [
        ("Print.wav", Output::Float),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
    ] {
        formats::export(p, &folder.join(name), mode, 0, &cancel)?;
    }
    let mut largest = compare(&folder.join("Print.wav"), &original)?;
    for name in ["Stems", "Blocks"] {
        let dir = folder.join(name);
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).map_err(err)?)
                .map_err(err)?;
        let direct = manifest["files"][0]["file"]
            .as_str()
            .ok_or("Missing direct file")?;
        largest = largest.max(compare(&dir.join(direct), &original)?);
    }
    let stem_error = accept::reconstruction(p, &folder.join("Stems"), 0)?;
    need(Asset::wav(&wav)?.hash()? == hash, "Input file changed")?;
    Ok(
        json!({"source_rate":HZ,"source_frames":SOURCE,"source_sha256":hash,"muted_left":[span.from,span.to],
        "matrix":p.blocks[&joined].route().unwrap().matrix,"definitions":p.blocks.len(),"sources":p.media.len(),
        "tempo":[96,120],"frames":4*RATE,"sample_error":largest,"stem_error":stem_error,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_repair_from_blank_reopens_and_reaches_real_files() {
        let folder = std::env::temp_dir().join(format!("Tracknest-repair-{}", Project::new().id));
        let result = verify(&folder).unwrap_or_else(|e| panic!("{} {e}", folder.display()));
        assert_eq!(result["frames"], 192000);
        assert_eq!(result["sources"], 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
