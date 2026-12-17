//! A controlled two-input example. Drop a recording, compare a repair
//! before accepting it, then follow the edits through each delivery.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};

const TITLE: &str = "Quiet Interval";
const VIEWS: [&str; 3] = ["Located click", "Repaired input", "Second input"];
const RIGHT: usize = 16_384;
const LEFT: usize = 66_041;
const FRAMES: usize = 96_000;

fn clean(i: usize) -> [f32; 2] {
    use std::f64::consts::TAU;
    let t = (i % 24_000) as f64 / f64::from(RATE);
    let note = [220., 261.62557, 293.66477, 329.62756][i / 24_000];
    let breath = (t * 16.).min(1.) * ((0.5 - t) * 14.).min(1.) * (-t * 1.35).exp();
    [1.0, 1.5].map(|ratio| {
        let phase = TAU * note * t * ratio + 0.16 * (TAU * 4.5 * t).sin();
        (0.31 * breath * (phase.sin() + 0.21 * (2. * phase).sin() + 0.06 * (4. * phase).cos()))
            as f32
    })
}
fn fault(i: usize) -> [f32; 2] {
    let mut f = clean(i);
    if i == RIGHT {
        f[1] = 0.91;
    } else if (LEFT..LEFT + 4).contains(&i) {
        f[0] = [-0.98, 0.94, -0.96, 0.92][i - LEFT];
    }
    f
}
fn write_wave(path: &Path) -> Result<String> {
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
    for i in 0..FRAMES {
        for v in fault(i) {
            w.write_sample(v).map_err(err)?;
        }
    }
    w.finalize().map_err(err)?;
    Asset::wav(path)?.hash()
}
fn settle(r: &mut Rig) -> Result<()> {
    for _ in 0..2 {
        r.frame(vec![]);
        r.await_job()?;
    }
    r.frame(vec![]);
    need(
        !r.app.active(),
        "A rehearsal must not use an audio endpoint",
    )
}
fn press(r: &mut Rig, name: &str, change: bool) -> Result<()> {
    let rev = r.app.session.rev;
    r.press(name)?;
    settle(r)?;
    need(
        r.app.session.rev == rev + u64::from(change),
        &format!("{name} failed: {}", r.app.notice()),
    )
}
fn shot(r: &mut Rig, folder: &Path, index: usize) -> Result<()> {
    need(
        !r.app.notice().contains(['\\', '/']),
        "Unexpected path in the editor",
    )?;
    for button in [
        "repair-before",
        "repair-after",
        "click-next",
        "click-back",
        "click-preview",
        "click-heal",
    ] {
        need(
            r.screen.shrink(3.).contains_rect(r.hit(button)?),
            "Repair button exceeds the window",
        )?;
    }
    r.screenshot(&folder.join(format!("{}.png", VIEWS[index])))
}
fn compare(r: &mut Rig, name: &str, repaired: bool) -> Result<()> {
    r.app.silent_preview = None;
    press(r, name, false)?;
    let detached = r.app.silent_preview.take().ok_or("Missing preview")?;
    let audio = device::rehearse(&detached, RATE, 211)?;
    let gain = 10_f32.powf(-6. / 20.);
    need(audio.len() == 24_001, "Missing preview context")?;
    for (i, pair) in audio.iter().enumerate() {
        let at = RIGHT + i - 12_000;
        let expected = if repaired { clean(at)[1] } else { fault(at)[1] };
        need(
            pair[0] == 0. && (pair[1] - expected * gain).abs() < 0.00001,
            "Detached preview changed the wrong samples",
        )?;
    }
    Ok(())
}

fn arrange(folder: &Path, source: &Path) -> Result<[Id; 3]> {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Start with a blank project",
    )?;
    r.drop_files(vec![source.into()])?;
    let id = r.app.focus();
    let s = &mut r.app.session;
    s.apply(Command::Name(TITLE.into()))?;
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let main = s.apply(Command::Track {
        scope: 0,
        name: "Duet".into(),
    })?;
    let a = s.apply(Command::Place {
        track: main,
        block: id,
        at: 0,
    })?;
    let b = s.apply(Command::Copy {
        clip: a,
        deep: false,
        at: BAR,
    })?;
    let c = s.apply(Command::Copy {
        clip: a,
        deep: true,
        at: 0,
    })?;
    let other = s.p.owner(c).ok_or("Missing independent clip")?.id;
    let dry_id = s.p.clip(c).ok_or("Missing untouched clip")?.block;
    let mut dry = s.p.blocks[&dry_id].clone();
    dry.name = "Original with clicks".into();
    s.apply(Command::Edit(dry.clone()))?;
    s.apply(Command::TrackName {
        track: other,
        name: "Before repair".into(),
    })?;
    s.apply(Command::Mix {
        track: other,
        value: Mix {
            mute: true,
            db: -12.,
            ..Default::default()
        },
    })?;
    s.apply(Command::Mix {
        track: main,
        value: Mix {
            send: 0.1,
            db: -3.,
            ..Default::default()
        },
    })?;
    let before = s.p.blocks[&id].clone();
    settle(&mut r)?;
    press(&mut r, "channel-repair", false)?;
    press(&mut r, "click-find", false)?;
    need(
        r.app.notice().contains("right at frame 16384"),
        r.app.notice(),
    )?;
    shot(&mut r, folder, 0)?;
    compare(&mut r, "repair-before", false)?;
    compare(&mut r, "repair-after", false)?;
    compare(&mut r, "click-preview", true)?;
    press(&mut r, "click-heal", true)?;
    let after = r.app.session.p.blocks[&id].clone();
    need(before != after, "No right correction")?;
    shot(&mut r, folder, 1)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.blocks[&id] == before,
        "Undo missed the click",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.blocks[&id] == after,
        "Redo missed the click",
    )?;
    compare(&mut r, "repair-after", true)?;
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(1260., 780.));
    settle(&mut r)?;
    press(&mut r, "click-next", false)?;
    need(
        r.app.notice().contains("left at frame 66041"),
        r.app.notice(),
    )?;
    shot(&mut r, folder, 2)?;
    press(&mut r, "click-heal", true)?;
    press(&mut r, "click-back", false)?;
    press(&mut r, "click-find", false)?;
    need(r.app.notice().contains("No isolated"), r.app.notice())?;
    let p = &r.app.session.p;
    need(
        p.blocks[&dry_id] == dry && p.uses(id) == 2 && p.media.len() == 1,
        "A repair escaped to the deep copy",
    )?;
    storage::save(p, &folder.join(format!("{TITLE}.nest")))?;
    Ok([a, b, c])
}

fn prints(p: &Project, dir: &Path, ids: [Id; 3]) -> Result<(usize, f32)> {
    let paths = ids.map(|i| vec![i]);
    formats::export_selected(
        p,
        dir,
        Output::Blocks,
        &paths,
        false,
        0,
        &AtomicBool::new(false),
    )?;
    let m = manifest(dir)?;
    need(
        m["files"].as_array().is_some_and(|f| f.len() == 3),
        "Need three printed clips",
    )?;
    let mut error = 0_f32;
    let mut changed = 0;
    let mut first = Vec::new();
    for (n, id) in ids.iter().enumerate() {
        let c = p.clip(*id).ok_or("Missing printed placement")?;
        let file = format!("item-{}-block-{}.wav", c.id, c.block);
        let data = wave(&dir.join(file))?;
        let (q, w) = formats::preview_item(p, &paths[n..=n], false, true)?;
        let monitor = device::rehearse_excerpt(&q, w, 0, RATE, 193)?;
        need(
            data.len() == FRAMES * 2 && data == monitor.as_flattened(),
            "A printed block differs from its audition",
        )?;
        if n == 1 {
            need(
                data == first && p.start(c) == 120000,
                "A linked use changed at the tempo boundary",
            )?;
            continue;
        }
        for (i, pair) in data.as_chunks::<2>().0.iter().enumerate() {
            let input = fault(i);
            let expected = clean(i);
            for channel in 0..2 {
                if n == 2 || input[channel] == expected[channel] {
                    need(
                        pair[channel].to_bits() == input[channel].to_bits(),
                        "An untouched sample or independent definition changed",
                    )?;
                } else {
                    error = error.max((pair[channel] - expected[channel]).abs());
                    changed += usize::from(pair[channel] != input[channel]);
                }
            }
        }
        if n == 0 {
            first = data;
        }
    }
    need(
        changed == 5 && error < 0.0001,
        &format!("Restored {changed} samples with error {error}"),
    )?;
    Ok((changed, error))
}
fn check_combination(r: &mut Rig, clip: Id) -> Result<()> {
    let id = r.app.session.p.clip(clip).ok_or("Missing phrase")?.block;
    let old = r.app.session.p.blocks[&id].clone();
    press(r, "fit", false)?;
    r.double(&format!("clip-{clip}"))?;
    settle(r)?;
    type_in(r, "channel-gain-0", "-4")?;
    press(r, "channel-time", false)?;
    type_in(r, "timing-pitch", "2")?;
    press(r, "timing-apply", true)?;
    let p = &r.app.session.p;
    let b = &p.blocks[&id];
    let route = b.route().ok_or("Expected audio")?;
    need(
        b.time_pitch().cents == 200
            && route.inputs[0].db == -4.
            && route.inputs.iter().all(|i| !i.repairs.empty()),
        "Pitch or channel gain erased the click repairs",
    )?;
    let output = formats::bounce(p, p.clip(clip).ok_or("Missing bounced phrase")?, 0)?;
    need(
        output.frames == FRAMES as u64,
        "Pitch-only edit changed the print length",
    )?;
    need(
        r.app.session.undo() && r.app.session.undo() && r.app.session.p.blocks[&id] == old,
        "Pitch and channel undo damaged the repairs",
    )
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let source = folder.join("Air duet.wav");
    let hash = write_wave(&source)?;
    let ids = arrange(folder, &source)?;
    let path = folder.join(format!("{TITLE}.nest"));
    let bytes = fs::read(&path).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN05"),
        "Clicks must use the existing repair map",
    )?;
    let mut r = Rig::new(1270., 800.);
    r.frame(vec![]);
    r.app.launch_file(path.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    let block = p.clip(ids[0]).ok_or("Missing restored definition")?.block;
    need(
        p.media.len() == 1
            && p.media
                .get(&hash)
                .is_some_and(|a| a.hash().ok() == Some(hash.clone()))
            && p.uses(block) == 2
            && p.clip(ids[1]).is_some_and(|c| c.block == block)
            && p.clip(ids[2]).is_some_and(|c| c.block != block),
        "Source or linked identity changed after reopening",
    )?;
    let (changed, error) = prints(&p, &folder.join("Phrases"), ids)?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    for (control, name) in [
        ("export-float", "Mix.wav"),
        ("export-wav", "Delivery.wav"),
        ("export-flac", "Delivery.flac"),
    ] {
        press(&mut r, control, false)?;
        excerpt_gate::deliver(&mut r, folder, name)?;
    }
    let heard = device::rehearse(&p, RATE, 217)?;
    need(
        heard.len() == 216000 && wave(&folder.join("Mix.wav"))? == heard.as_flattened(),
        "Master differs from playback",
    )?;
    let stems = folder.join("Stems");
    let n = formats::export(&p, &stems, Output::Stems, 0, &AtomicBool::new(false))?.files;
    let stem = accept::reconstruction(&p, &stems, 0)?;
    press(&mut r, "page-Arrange", false)?;
    check_combination(&mut r, ids[0])?;
    need(
        fs::read(&path).map_err(err)? == bytes
            && Asset::wav(&source)?.hash()? == hash
            && !r.app.active()
            && !r.app.session.dirty(),
        "Verification changed the project or used a device",
    )?;
    Ok(
        json!({"frames":heard.len(),"source_rate":RATE,"source_frames":FRAMES,"right_frame":RIGHT,"left_range":[LEFT,LEFT+4],
        "source_sha256":hash,"previews":4,"linked":p.uses(block),"blocks":ids.len(),"tempo":[96,120],
        "changed_samples":changed,"repaired_error":error,"stems":n,"stem_error":stem,"monitor_matches":true,"version":5,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locate_compare_and_restore_a_shared_stereo_phrase_then_check_the_prints() {
        let dir = std::env::temp_dir().join(format!("Tracknest-pop-{}", Project::new().id));
        let report = verify(&dir).unwrap_or_else(|e| panic!("{} {e}", dir.display()));
        println!("{report}");
        assert_eq!(report["frames"], 216000);
        assert_eq!(report["source_frames"], FRAMES);
        assert_eq!(report["linked"], 2);
        assert_eq!(report["blocks"], 3);
        assert_eq!(report["previews"], 4);
        assert_eq!(report["changed_samples"], 5);
        assert!(report["repaired_error"].as_f64().unwrap() < 0.0001);
        assert!(report["stem_error"].as_f64().unwrap() < 0.000002);
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in VIEWS {
                let png = format!("{name}.png");
                let dest = Path::new(&path).join(&png);
                assert!(!dest.exists());
                fs::copy(dir.join(&png), dest).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
