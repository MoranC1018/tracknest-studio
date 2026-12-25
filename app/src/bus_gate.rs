//! From two generated takes through cascaded mixer buses into both stem sets.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};
use std::f64::consts::TAU;
const TITLE: &str = "Ribbon Choir";
const N: usize = 384000;
const VIEWS: [&str; 3] = ["Route the voices", "Shared faders", "Tracks before buses"];

fn harmony() -> Vec<f32> {
    let mut phase = 0.;
    let notes = [
        57., 60., 62., 64., 65., 64., 62., 60., 60., 64., 64., 67., 67., 64., 60.,
    ];
    (0..44100 * 79 / 10)
        .map(|i| {
            let t = i as f64 / 44100.;
            let beat = if t < 2.5 {
                t * 1.6
            } else {
                4. + (t - 2.5) * 2.
            };
            let step = beat as usize;
            if step < 4 {
                return 0.;
            }
            let hz = 440. * 2f64.powf((notes[step] - 69.) / 12.);
            phase += TAU * hz * (1. + 0.002 * (TAU * 5.4 * t).sin()) / 44100.;
            let f = beat.fract();
            let env = (f * 13.).min(1.) * (1. - f).sqrt();
            (0.28 * env * (phase.sin() + 0.22 * (2. * phase).sin())) as f32
        })
        .collect()
}
fn shot(r: &mut Rig, folder: &Path, index: usize) -> Result<()> {
    settle(r)?;
    need(
        !r.app.notice().contains(['\\', '/']),
        "Screen review must exclude local paths",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[index])))
}

fn arrange(folder: &Path) -> Result<[Id; 6]> {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty()
            && r.app.session.p.buses().is_empty()
            && r.app.session.p.blocks.is_empty(),
        "Start from a blank arrangement",
    )?;
    r.app.session.apply(Command::Name(TITLE.into()))?;
    r.app.session.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let a = comp_gate::record(&mut r, &comp_gate::line(RATE, false), RATE, true)?;
    let b = comp_gate::record(&mut r, &harmony(), 44100, false)?;
    let s = &mut r.app.session;
    let lead = s.p.owner(a).ok_or("Missing lead")?.id;
    let second = s.p.owner(b).ok_or("Missing harmony")?.id;
    for (id, name, db, pan) in [(lead, "Lead", -3., -0.14), (second, "Harmony", -2., 0.27)] {
        s.apply(Command::TrackName {
            track: id,
            name: name.into(),
        })?;
        let mut part =
            s.p.blocks[&s.p.track(id).ok_or("Missing recorded track")?.clips[0].block].clone();
        part.name = name.into();
        s.apply(Command::Edit(part))?;
        s.apply(Command::Mix {
            track: id,
            value: Mix {
                db,
                pan,
                ..Default::default()
            },
        })?;
    }
    comp_gate::add_backing(s)?;
    let keys = s.p.tracks[2].id;
    let pulse = s.p.tracks[3].id;
    need(s.p.song_frames() == N as u64, "Unexpected song duration")?;
    settle(&mut r)?;
    press(&mut r, "page-Mixer", false)?;
    press(&mut r, "add-bus", true)?;
    let voices = r.app.session.p.buses()[0].id;
    type_in(&mut r, "bus-name", "Voices")?;
    press(&mut r, &format!("route-to-{lead}"), true)?;
    press(&mut r, &format!("route-to-{second}"), true)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.output(second).is_none() && r.app.session.p.output(lead) == Some(voices),
        "Undo affected the wrong output",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        r.app.session.p.output(second) == Some(voices),
        "Redo missed the harmony",
    )?;
    press(&mut r, "add-bus", true)?;
    let outer = r.app.session.p.buses()[1].id;
    type_in(&mut r, "bus-name", "Ensemble")?;
    press(&mut r, &format!("route-to-{voices}"), true)?;
    press(&mut r, &format!("route-to-{keys}"), true)?;
    press(&mut r, &format!("inspect-bus-{voices}"), false)?;
    r.hit(&format!("blocked-{outer}"))?;
    shot(&mut r, folder, 0)?;
    press(&mut r, "mix-levels", false)?;
    type_in(&mut r, &format!("delay-send-{voices}"), "0.14")?;
    press(&mut r, "mix-details", false)?;
    // The detail strip scrolls vertically in short windows.
    let x = r.hit(&format!("level-{voices}"))?.center();
    r.wheel(x, -8.);
    for _ in 0..24 {
        r.frame(vec![]);
    }
    press(&mut r, &format!("compress-{voices}"), true)?;
    type_in(&mut r, &format!("threshold-{voices}"), "-24")?;
    let p = &r.app.session.p;
    let voice = p.bus(voices).ok_or("Missing vocal bus")?;
    need(
        voice.name == "Voices"
            && voice.mix.compression
            && voice.mix.threshold == -24.
            && voice.mix.send == 0.14,
        "Bus controls did not change the shared mix",
    )?;
    storage::save(p, &folder.join(format!("{TITLE}.nest")))?;
    Ok([lead, second, keys, pulse, voices, outer])
}

fn print_check(p: &Project, folder: &Path, outer: Id, pulse: Id) -> Result<(f32, f32, f32)> {
    let sum = folder.join("Stems");
    let split = folder.join("Feeds");
    let m = manifest(&sum)?;
    let f = manifest(&split)?;
    let stems = m["files"].as_array().ok_or("No mix inputs")?;
    let feeds = f["files"].as_array().ok_or("No track feeds")?;
    need(
        stems.len() == 3
            && feeds.len() == 5
            && stems[0]["track"] == pulse
            && stems[1]["bus"] == outer
            && m["mode"] == "master-inputs"
            && f["mode"] == "track-feeds"
            && m["routing"] == f["routing"],
        "Printed a routed strip twice or skipped a track",
    )?;
    let error = accept::reconstruction(p, &sum, 0)?;
    let taps = feeds
        .iter()
        .map(|item| wave(&split.join(item["file"].as_str().ok_or("No feed name")?)))
        .collect::<Result<Vec<_>>>()?;
    need(
        taps.iter().all(|t| t.len() == 2 * N),
        "Different track durations",
    )?;
    need(
        taps[4] == wave(&sum.join("return-delay.wav"))?,
        "Shared returns differ",
    )?;
    let mut reader = Renderer::new(p, 0)?;
    let mut diff = 0f32;
    let mut peak = 0f32;
    let gain = crate::render::amp(p.master_db);
    for n in 0..N {
        let frame = reader.next_frame()?;
        for (side, &sample) in frame.iter().enumerate() {
            let offset = n * 2 + side;
            for (index, tap) in reader.direct.iter().enumerate() {
                need(
                    taps[index][offset] == tap[side],
                    "Track feed differs from its own fader",
                )?;
            }
            let dry: f32 = taps.iter().map(|t| t[offset]).sum();
            peak = peak.max(sample.abs());
            diff = diff.max((sample - dry * gain).abs());
        }
    }
    need(
        diff > 0.005 && peak > 0.02 && peak < 0.90,
        "Expected audible shared processing with headroom",
    )?;
    Ok((error, diff, peak))
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let [lead, second, keys, pulse, voices, outer] = arrange(folder)?;
    let path = folder.join(format!("{TITLE}.nest"));
    let bytes = fs::read(&path).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN10"),
        "Bus session missing version 10",
    )?;
    let mut r = Rig::new(1440., 850.);
    r.frame(vec![]);
    r.app.launch_file(path.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    need(
        p.output(lead) == Some(voices)
            && p.output(second) == Some(voices)
            && p.output(voices) == Some(outer)
            && p.output(keys) == Some(outer)
            && p.output(pulse).is_none()
            && p.output(outer).is_none()
            && p.media.len() == 2
            && p.buses().len() == 2
            && p.bus(outer).is_some_and(|b| b.name == "Ensemble"),
        "Bus identity changed after reopening",
    )?;
    for (digest, asset) in &p.media {
        need(asset.hash()? == *digest, "A dry take changed")?;
    }
    press(&mut r, "page-Mixer", false)?;
    shot(&mut r, folder, 1)?;
    press(&mut r, &format!("mute-{voices}"), true)?;
    let without = device::rehearse(&r.app.session.p, RATE, 157)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        !r.app.session.dirty(),
        "Undo did not restore the saved session",
    )?;
    let heard = device::rehearse(&p, RATE, 229)?;
    need(
        heard.len() == N
            && without.len() == N
            && heard
                .iter()
                .zip(without)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.04),
        "The voice bus did not change the monitor",
    )?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    // Capture the choice before any completed delivery displays a local folder.
    press(&mut r, "export-feeds", false)?;
    shot(&mut r, folder, 2)?;
    for (id, file) in [
        ("float", "Mix.wav"),
        ("wav", "Delivery.wav"),
        ("flac", "Delivery.flac"),
        ("stems", "Stems"),
        ("feeds", "Feeds"),
    ] {
        press(&mut r, &format!("export-{id}"), false)?;
        deliver(&mut r, folder, file)?;
    }
    need(
        wave(&folder.join("Mix.wav"))? == heard.as_flattened(),
        "Playback and float export differ",
    )?;
    let (error, diff, peak) = print_check(&p, folder, outer, pulse)?;
    need(
        !r.app.session.dirty() && !r.app.active() && fs::read(path).map_err(err)? == bytes,
        "Rehearsal modified the file or started a device",
    )?;
    Ok(
        json!({"version":10,"frames":N,"rate":RATE,"tempo":[96,120],"inputs":[48000,44100],"tracks":4,"buses":2,"stems":3,"feeds":5,"stem_error":error,"pre_bus_difference":diff,"peak":peak,"monitor_matches":true,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voices_to_shared_fader_to_both_prints_from_a_blank_song() {
        let dir = std::env::temp_dir().join(format!("Tracknest-Buses-{}", Project::new().id));
        let data = verify(&dir).unwrap_or_else(|e| panic!("{} {e}", dir.display()));
        println!("{data}");
        assert_eq!(data["version"], 10);
        assert!(data["stem_error"].as_f64().unwrap() < 2e-6);
        if let Some(dest) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for title in VIEWS {
                let png = format!("{title}.png");
                let file = Path::new(&dest).join(&png);
                assert!(!file.exists());
                fs::copy(dir.join(png), file).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
