//! Print a generated stereo phrase with one click and one noisy input.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};
use std::f64::consts::TAU;
const TITLE: &str = "Room Light";
const VIEWS: [&str; 3] = ["Room tone", "Compare room noise", "Cleaned duet"];
const FAULT: usize = 45845;
const N: usize = 96000;

fn generated(path: &Path) -> Result<Vec<[f32; 2]>> {
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .map_err(err)?;
    let mut out = Vec::with_capacity(N);
    let mut rng = 17_u32;
    for i in 0..N {
        let t = i as f64 / f64::from(RATE);
        let (age, duration, hz) = if i < 57600 {
            (t - 0.65, 0.55, 220.)
        } else {
            (t - 1.2, 0.78, 329.62756)
        };
        let level = (age * 22.).clamp(0., 1.) * ((duration - age) * 11.).clamp(0., 1.);
        let note = |ratio: f64| {
            let phase = TAU * hz * ratio * age;
            level * 0.25 * (phase.sin() + 0.18 * (2. * phase).sin() + 0.12 * (3. * phase).cos())
        };
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let room = 0.024 * (TAU * 60. * t).sin() + 0.063 * (rng as f64 / u32::MAX as f64 - 0.5);
        let pair = [
            if i == FAULT { -0.88 } else { note(1.5) as f32 },
            (note(1.) + room) as f32,
        ];
        for x in pair {
            w.write_sample(x).map_err(err)?;
        }
        out.push(pair);
    }
    w.finalize().map_err(err)?;
    Ok(out)
}

fn shot(r: &mut Rig, folder: &Path, n: usize) -> Result<()> {
    need(
        !r.app.active() && !r.app.notice().contains(['\\', '/']),
        "Unexpected device or path in the editor",
    )?;
    let controls: &[&str] = match n {
        0 => &["noise-sample", "noise-selection"],
        1 => &[
            "noise-level",
            "noise-dry",
            "noise-reduced",
            "noise-removed",
            "noise-apply",
        ],
        _ => &[
            "channel-wave-0",
            "channel-wave-1",
            "channel-noise",
            "channel-repair",
        ],
    };
    for name in controls {
        need(
            r.screen.shrink(2.).contains_rect(r.hit(name)?),
            "The noise editor needs more room",
        )?;
    }
    r.screenshot(&folder.join(format!("{}.png", VIEWS[n])))
}

fn audition(r: &mut Rig, key: &str) -> Result<Vec<[f32; 2]>> {
    r.app.silent_preview = None;
    press(r, key, false)?;
    let score = r
        .app
        .silent_preview
        .take()
        .ok_or("Missing detached listening signal")?;
    let data = device::rehearse(&score, RATE, 187)?;
    need(
        data.len() == N && data.iter().all(|f| f[0] == 0.),
        "Comparison changed a length or input",
    )?;
    Ok(data)
}
struct Comparison {
    ids: [Id; 3],
    residual: f32,
    preview: Vec<[f32; 2]>,
}
fn arrange(dir: &Path, path: &Path) -> Result<Comparison> {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Begin with an empty arrangement",
    )?;
    r.drop_files(vec![path.into()])?;
    let id = r.app.focus();
    let s = &mut r.app.session;
    s.apply(Command::Name(TITLE.into()))?;
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let (ids, other) = place_pair(s, id, PPQ, "Untouched room take")?;
    let before = s.p.blocks[&id].clone();
    settle(&mut r)?;
    press(&mut r, "channel-noise", false)?;
    press(&mut r, "range-R", false)?;
    press(&mut r, "range-units", false)?;
    type_in(&mut r, "range-out", "14400")?;
    settle(&mut r)?;
    shot(&mut r, dir, 0)?;
    press(&mut r, "noise-sample", false)?;
    type_in(&mut r, "noise-level", "15")?;
    settle(&mut r)?;
    shot(&mut r, dir, 1)?;
    let raw = audition(&mut r, "noise-dry")?;
    let preview = audition(&mut r, "noise-reduced")?;
    let removed = audition(&mut r, "noise-removed")?;
    let residual = (0..N)
        .map(|i| (raw[i][1] - preview[i][1] - removed[i][1]).abs())
        .fold(0., f32::max);
    need(residual < 1e-6, "The comparison lost part of the recording")?;
    press(&mut r, "noise-apply", true)?;
    let after = r.app.session.p.blocks[&id].clone();
    need(
        after.noise().is_some() && before != after,
        "Noise reduction did not commit",
    )?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.blocks[&id] == before && r.app.session.p.media.len() == 1,
        "Undo did not restore the dry original",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.blocks[&id] == after && r.app.session.p.media.len() == 2,
        "Redo lost the cleaned recording",
    )?;
    press(&mut r, "channel-repair", false)?;
    press(&mut r, "range-L", false)?;
    press(&mut r, "click-find", false)?;
    need(
        r.app.notice().contains("left at frame 45845"),
        r.app.notice(),
    )?;
    press(&mut r, "click-heal", true)?;
    press(&mut r, "click-back", false)?;
    let p = &r.app.session.p;
    need(
        p.uses(id) == 2 && p.blocks[&other.id] == other && p.media.len() == 2,
        "Original or linked uses changed",
    )?;
    storage::save(p, &dir.join(format!("{TITLE}.nest")))?;
    Ok(Comparison {
        ids,
        residual,
        preview,
    })
}

fn room_and_note(pcm: &[f32]) -> (f64, f64) {
    let noise = (16800..28800)
        .map(|i| f64::from(pcm[i * 2 + 1]).powi(2))
        .sum::<f64>()
        .sqrt();
    let mut vector = [0.; 2];
    for i in 33600..55200 {
        let (s, c) = (TAU * 220. * i as f64 / f64::from(RATE)).sin_cos();
        vector[0] += s * f64::from(pcm[i * 2 + 1]);
        vector[1] += c * f64::from(pcm[i * 2 + 1]);
    }
    (noise, vector[0].hypot(vector[1]))
}
fn prints(dir: &Path, p: &Project, dry: &[[f32; 2]], c: &Comparison) -> Result<(f64, f64)> {
    let paths = c.ids.map(|id| vec![id]);
    formats::export_selected(
        p,
        dir,
        Output::Blocks,
        &paths,
        false,
        0,
        &AtomicBool::new(false),
    )?;
    let meta = manifest(dir)?;
    let files = meta["files"].as_array().ok_or("Missing files")?;
    need(files.len() == 3, "Expected two uses and a dry original")?;
    let mut first = Vec::new();
    let mut reference = Vec::new();
    let gain = 10_f32.powf(-6. / 20.);
    for (i, path) in paths.iter().enumerate() {
        let clip = p.clip(path[0]).ok_or("Missing take")?;
        let name = format!("item-{}-block-{}.wav", clip.id, clip.block);
        let row = files
            .iter()
            .find(|e| e["file"] == name)
            .ok_or("Missing selected recording")?;
        let start = if i == 1 { 144000 } else { 30000 };
        need(
            row["start_frame"] == start && row["frames"] == N,
            "Tempo moved a fixed point",
        )?;
        let pcm = wave(&dir.join(name))?;
        need(pcm.len() == N * 2, "Printed duration changed")?;
        let layer = &row["source_region"]["noise_reduction"];
        if i == 2 {
            need(
                pcm == dry.as_flattened() && layer.is_null(),
                "The independent print is no longer dry",
            )?;
            // Stereo summation can turn a negative zero into a positive
            // zero. Compare bit patterns at the same stage of each print.
            reference = pcm;
        } else {
            let right = &layer["inputs"][1];
            need(
                right["from"] == 0
                    && right["to"] == 14400
                    && right["db"] == 15
                    && layer["inputs"][0].is_null(),
                "Wrong treatment in the placement manifest",
            )?;
            if i == 0 {
                first = pcm;
            } else {
                need(pcm == first, "A linked phrase changed")?;
            }
        }
    }
    for i in 0..N {
        let left = first[2 * i];
        if i == FAULT {
            need(
                (left - dry[i][0]).abs() > 0.5 && left.abs() < 0.42,
                "The left pop remains",
            )?;
        } else {
            need(
                left.to_bits() == reference[2 * i].to_bits(),
                "Noise processing changed the unselected side",
            )?;
        }
        need(
            (first[2 * i + 1] * gain - c.preview[i][1]).abs() < 1e-6,
            "A printed sample differs from its proposed sound",
        )?;
    }
    let (room, voice) = room_and_note(dry.as_flattened());
    let (quiet, after) = room_and_note(&first);
    let reduction = 20. * (quiet / room).log10();
    let note = 20. * (after / voice).log10();
    need(
        reduction.is_finite() && reduction < -7. && note.abs() < 0.5,
        &format!("Background {reduction} dB and note {note} dB"),
    )?;
    Ok((reduction, note))
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let input = folder.join("Night duet.wav");
    let dry = generated(&input)?;
    let hash = Asset::wav(&input)?.hash()?;
    let comparison = arrange(folder, &input)?;
    let path = folder.join(format!("{TITLE}.nest"));
    let bytes = fs::read(&path).map_err(err)?;
    need(bytes.starts_with(b"TRACKN09"), "Missing version 9 header")?;
    let mut r = Rig::new(1260., 790.);
    r.frame(vec![]);
    r.app.launch_file(path.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    let first = comparison.ids[0];
    let b = &p.blocks[&p.clip(first).ok_or("Missing duet")?.block];
    let wet = &b.noise().ok_or("Lost saved reduction")?.output;
    need(
        p.uses(b.id) == 2
            && p.media.len() == 2
            && p.media[wet].hash()? == *wet
            && b.source() == Some(hash.as_str())
            && p.media[&hash].hash()? == hash,
        "A recording changed after reopening",
    )?;
    let mut prepared = p.media[wet].reader()?;
    for (i, pair) in dry.iter().enumerate() {
        need(
            prepared.get(i as u64)?[0].to_bits() == pair[0].to_bits(),
            "The prepared input changed a dry sample, including signed zero",
        )?;
    }
    press(&mut r, "fit", false)?;
    r.double(&format!("clip-{first}"))?;
    settle(&mut r)?;
    shot(&mut r, folder, 2)?;
    let (room, voice) = prints(&folder.join("Phrases"), &p, &dry, &comparison)?;
    let (stems, error) = print_pair(&mut r, &p, folder, 240000)?;
    need(
        !r.app.session.dirty()
            && !r.app.active()
            && fs::read(&path).map_err(err)? == bytes
            && Asset::wav(&input)?.hash()? == hash,
        "Verification changed source bytes or used an endpoint",
    )?;
    Ok(
        json!({"version":9,"frames":240000,"source_frames":N,"rate":RATE,"depth_db":15,
        "right_profile":[0,14400],"left_click":FAULT,"changed_left":1,"linked":p.uses(b.id),"files":comparison.ids.len(),
        "source_sha256":hash,"clean_sha256":wet,"room_db":room,"voice_db":voice,"tone_hz":220,
        "residual_error":comparison.residual,"monitor_matches":true,"stems":stems,"stem_error":error,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measure_the_duet_through_the_noise_controls_and_delivered_audio() {
        let dir = std::env::temp_dir().join(format!("Tracknest-room-{}", Project::new().id));
        let report = verify(&dir).unwrap_or_else(|e| panic!("{} {e}", dir.display()));
        println!("{report}");
        assert_eq!(report["version"], 9);
        assert_eq!(report["frames"], 240000);
        assert_eq!(report["changed_left"], 1);
        assert_eq!(report["linked"], 2);
        assert_eq!(report["files"], 3);
        assert!(report["room_db"].as_f64().unwrap() < -7.);
        assert!(report["voice_db"].as_f64().unwrap().abs() < 0.5);
        assert!(report["residual_error"].as_f64().unwrap() < 0.000001);
        if let Some(dest) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for view in VIEWS {
                let name = format!("{view}.png");
                let out = Path::new(&dest).join(&name);
                assert!(!out.exists());
                fs::copy(dir.join(name), out).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
