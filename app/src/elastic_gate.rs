//! Rehearse independent pitch and length through Create, Arrange and Export.
use super::*;
use serde_json::{json, Value};
const VIEWS: [&str; 3] = ["Pitch and beats", "Exact duration", "Linked answer"];
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{manifest, wave};
use crate::{commands::Command, elastic::Settings};
use eframe::egui::Key;
const INPUT: u32 = 44100;
const TITLE: &str = "Answering Lines";
const FIT: Settings = Settings {
    length: 1.0625,
    cents: 300,
};

fn line() -> Vec<f32> {
    (0..INPUT * 2)
        .map(|i| {
            let t = f64::from(i) / f64::from(INPUT);
            let a = std::f64::consts::TAU * 220. * t;
            let breath =
                (t * 9.).min(1.) * ((2. - t) * 7.).min(1.) * (0.7 + 0.28 * (t * 9.1).sin());
            let tone =
                a.sin() + 0.22 * (2. * a).sin() + (0.13 + 0.05 * (t * 4.).sin()) * (3. * a).sin();
            (breath * tone * 0.32) as f32
        })
        .collect()
}
fn shot(r: &mut Rig, dir: &Path, n: usize) -> Result<()> {
    need(
        !r.app.active() && !r.app.notice().contains(['\\', '/']),
        "Unexpected routing or a private path in the view",
    )?;
    if n < 2 {
        for k in [
            "timing-apply",
            "timing-fit",
            "timing-target",
            "timing-pitch",
        ] {
            need(
                r.screen.shrink(2.).contains_rect(r.hit(k)?),
                "Time and pitch should fit the editor",
            )?;
        }
    }
    r.screenshot(&dir.join(format!("{}.png", VIEWS[n])))
}
fn open_wave(r: &mut Rig, clip: Id) -> Result<()> {
    r.frame(vec![]);
    r.press("fit")?;
    r.frame(vec![]);
    r.double(&format!("clip-{clip}"))?;
    r.await_job()?;
    r.frame(vec![]);
    need(
        r.app.page == Page::Create,
        "Double-click a clip to change its recording",
    )?;
    r.press("channel-time")
}
fn arrange(dir: &Path, data: &[f32]) -> Result<[Id; 3]> {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Start with an empty arrangement",
    )?;
    r.app.session.apply(Command::Name(TITLE.into()))?;
    r.app.session.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let a = comp_gate::record(&mut r, data, INPUT, true)?;
    let s = &mut r.app.session;
    let block = s.p.clip(a).ok_or("Missing recorded clip")?.block;
    let mut b = s.p.blocks[&block].clone();
    b.name = "Held answer".into();
    s.apply(Command::Edit(b))?;
    s.apply(Command::AudioStart {
        clip: a,
        frame: 90000,
    })?;
    let linked = s.apply(Command::Copy {
        clip: a,
        deep: false,
        at: 8 * PPQ,
    })?;
    let deep = s.apply(Command::Copy {
        clip: a,
        deep: true,
        at: 8 * PPQ,
    })?;
    let dry = s.p.clip(deep).ok_or("Missing separate clip")?.block;
    need(
        dry != block && s.p.uses(block) == 2 && s.p.media.len() == 1,
        "Unlinked answer needs an independent editable definition",
    )?;
    for (clip, db, pan) in [(a, -3., 0.14), (deep, -6., -0.32)] {
        let track = s.p.owner(clip).ok_or("Missing voice track")?.id;
        s.apply(Command::Mix {
            track,
            value: Mix {
                db,
                pan,
                send: 0.08,
                ..Default::default()
            },
        })?;
    }
    comp_gate::add_backing(s)?;
    let before = s.rev;
    open_wave(&mut r, a)?;
    type_in(&mut r, "timing-pitch", "3")?;
    type_in(&mut r, "timing-beats", "4")?;
    r.press("timing-fit")?;
    shot(&mut r, dir, 0)?;
    for k in ["timing-original", "timing-hear"] {
        r.press(k)?;
        r.await_job()?;
        need(
            r.app.session.rev == before && !r.app.active(),
            "Preview changed the dry song",
        )?;
    }
    r.press("timing-apply")?;
    r.await_job()?;
    r.frame(vec![]);
    need(
        r.app.session.rev == before + 1 && r.app.session.p.blocks[&block].time_pitch() == FIT,
        &format!("Fit failed. {}", r.app.notice()),
    )?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app.session.p.blocks[&block].time_pitch() == Settings::default(),
        "Undo should restore the dry recording",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    need(
        r.app.session.p.blocks[&block].time_pitch() == FIT
            && r.app.session.p.blocks[&dry].time_pitch() == Settings::default(),
        "Redo leaked into the independent answer",
    )?;
    storage::save(&r.app.session.p, &dir.join(format!("{TITLE}.nest")))?;
    Ok([a, linked, deep])
}

/// Count positive-going cycles between interpolated zero crossings in the
/// rendered file. This uses neither the pitch extractor nor the alignment map.
fn measure(pcm: &[f32]) -> Result<f64> {
    let mut first = None;
    let mut last = 0.;
    let mut n = 0;
    for (i, x) in pcm.windows(3).step_by(2).enumerate() {
        if !(5500..pcm.len() / 2 - 5500).contains(&i) {
            continue;
        }
        if x[0] <= 0. && x[2] > 0. {
            last = i as f64 - f64::from(x[0]) / f64::from(x[2] - x[0]);
            first.get_or_insert(last);
            n += 1;
        }
    }
    need(n > 200, "Too few cycles in the recorded phrase")?;
    Ok(f64::from(n - 1) * f64::from(RATE) / (last - first.ok_or("Missing voiced portion")?))
}
fn verify_clips(p: &Project, dir: &Path, ids: [Id; 3]) -> Result<(f64, f64)> {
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
    let files = m["files"].as_array().ok_or("Missing block files")?;
    need(
        files.len() == 3,
        "Expected two answers and a separate harmony",
    )?;
    let mut pair = None;
    let mut pitch = [0.; 3];
    for (i, path) in paths.iter().enumerate() {
        let clip = p.clip(path[0]).ok_or("No answer clip")?;
        let name = format!("item-{}-block-{}.wav", clip.id, clip.block);
        let f = files
            .iter()
            .find(|f| f["file"] == name)
            .ok_or("Could not find a selected file")?;
        let start = if i == 0 { 90000 } else { 216000 };
        let frames = if i == 2 { 96000 } else { 102000 };
        need(
            f["frames"] == frames && f["start_frame"] == start && p.start(clip) == start,
            "The start or length changed on export",
        )?;
        let pcm = wave(&dir.join(name))?;
        let (q, w) = formats::preview_item(p, std::slice::from_ref(path), false, true)?;
        let heard = device::rehearse_excerpt(&q, w, 0, RATE, 211)?;
        need(
            heard.len() == frames as usize && pcm == heard.as_flattened(),
            "Selected file and preview differ",
        )?;
        pitch[i] = measure(&pcm)?;
        if i != 2 {
            need(
                f["source_region"]["time_pitch"] == json!(FIT),
                "The manifest lost the edit",
            )?;
            if let Some(first) = &pair {
                need(first == &pcm, "Linked phrases should print the same audio")?;
            } else {
                pair = Some(pcm);
            }
        }
    }
    need(
        (pitch[0] - 261.625565).abs() < 0.45 && (pitch[2] - 220.).abs() < 0.1,
        &format!("Measured pitches {pitch:?}"),
    )?;
    Ok((pitch[0], pitch[2]))
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let data = line();
    let hash = Asset::mono(data.clone(), INPUT)?.hash()?;
    let ids = arrange(folder, &data)?;
    let path = folder.join(format!("{TITLE}.nest"));
    let original = fs::read(&path).map_err(err)?;
    need(
        original.starts_with(b"TRACKN08"),
        "An older reader could silently skip the pitch edit",
    )?;
    let mut r = Rig::new(1270., 795.);
    r.frame(vec![]);
    r.app.launch_file(path.clone());
    r.await_job()?;
    r.frame(vec![]);
    r.frame(vec![]);
    let p = r.app.session.p.clone();
    let block = p.clip(ids[0]).ok_or("Lost the recorded line")?.block;
    let dry = p.clip(ids[2]).ok_or("Lost the independent line")?.block;
    need(
        p.uses(block) == 2
            && p.clip(ids[1]).is_some_and(|c| c.block == block)
            && p.blocks[&block].time_pitch() == FIT
            && p.blocks[&dry].time_pitch() == Settings::default(),
        "Copy identity changed after reopening",
    )?;
    need(
        p.media.len() == 1
            && p.media
                .get(&hash)
                .is_some_and(|a| a.hash().ok() == Some(hash.clone())),
        "Time and pitch changed the performance",
    )?;
    open_wave(&mut r, ids[0])?;
    r.press("timing-units")?;
    shot(&mut r, folder, 1)?;
    r.press("page-Arrange")?;
    r.press("fit")?;
    r.frame(vec![]);
    r.press(&format!("clip-{}", ids[1]))?;
    shot(&mut r, folder, 2)?;
    r.press("page-Export")?;
    r.press("export-float")?;
    r.press("export-tail")?;
    excerpt_gate::deliver(&mut r, folder, "Mix.wav")?;
    let heard = device::rehearse(&p, RATE, 223)?;
    need(
        heard.len() == 318000 && wave(&folder.join("Mix.wav"))? == heard.as_flattened(),
        "Full playback and master export differ",
    )?;
    r.press("export-wav")?;
    excerpt_gate::deliver(&mut r, folder, "Delivery.wav")?;
    r.press("export-flac")?;
    excerpt_gate::deliver(&mut r, folder, "Delivery.flac")?;
    let stems = folder.join("Stems");
    let n = formats::export(&p, &stems, Output::Stems, 0, &AtomicBool::new(false))?.files;
    let error = accept::reconstruction(&p, &stems, 0)?;
    let (changed, independent) = verify_clips(&p, &folder.join("Phrases"), ids)?;
    need(
        fs::read(&path).map_err(err)? == original && !r.app.active() && !r.app.session.dirty(),
        "Verification rewrote an example or used an audio endpoint",
    )?;
    Ok(
        json!({"source_frames":data.len(),"source_rate":INPUT,"source_assets":p.media.len(),
        "linked":p.uses(block),"changed_frames":p.blocks[&block].audio_frames(&p),
        "independent_frames":p.blocks[&dry].audio_frames(&p),"measured_hz":changed,
        "independent_hz":independent,"mix_frames":heard.len(),"files":ids.len(),
        "matches_monitor":true,"max_stem_error":error,"stems":n}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_recorded_phrase_and_its_repeat_keep_timing_pitch_and_the_original() {
        let dest = std::env::temp_dir().join(format!("Tracknest-time-pitch-{}", Project::new().id));
        let report = verify(&dest).unwrap();
        println!("{report}");
        assert_eq!(report["source_frames"], 88200);
        assert_eq!(report["changed_frames"], 102000);
        assert_eq!(report["source_assets"], 1);
        assert_eq!(report["linked"], 2);
        assert_eq!(report["independent_frames"], 96000);
        assert_eq!(report["mix_frames"], 318000);
        assert!(report["max_stem_error"].as_f64().unwrap() < 2e-6);
        assert!((report["measured_hz"].as_f64().unwrap() - 261.625565).abs() < 0.45);
        assert!((report["independent_hz"].as_f64().unwrap() - 220.).abs() < 0.1);
        assert!(report["matches_monitor"].as_bool().unwrap());
        assert_eq!(report["files"], 3);
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for title in VIEWS {
                let file = format!("{title}.png");
                let to = std::path::PathBuf::from(&path).join(&file);
                assert!(!to.exists());
                fs::copy(dest.join(file), to).unwrap();
            }
        }
        fs::remove_dir_all(dest).unwrap();
    }
}
