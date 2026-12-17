//! An original beat-led song. The renderer, voice input, UI and exported
//! files are checked on the same timeline without opening an audio device.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};
const TITLE: &str = "Side Street";
const VIEWS: [&str; 3] = ["Pan the guide", "Delay on a word", "Automation in Mixer"];
const N: usize = 432000;

fn rhythm(r: &mut Rig) -> Result<Id> {
    settle(r)?;
    need(
        r.app.session.p.blocks.is_empty() && r.app.session.p.tracks.is_empty(),
        "Expected a blank start",
    )?;
    press(r, "blank-pattern", true)?;
    let kick = r.app.focus();
    press(r, "instrument-picker", false)?;
    for _ in 0..9 {
        let bounds = r.hit("instrument-list")?;
        let target = r.hit("sound-tight-kick")?.center();
        if bounds.shrink(3.).contains(target) {
            r.click(target);
            settle(r)?;
            break;
        }
        r.wheel(
            bounds.center(),
            if target.y > bounds.center().y {
                -4.
            } else {
                4.
            },
        );
        for _ in 0..24 {
            r.frame(vec![]);
        }
    }
    press(r, "apply-sound", true)?;
    need(
        matches!(&r.app.session.p.blocks[&kick].kind,Kind::Notes{preset,..} if preset=="tight-kick"),
        "Kick preset not applied",
    )?;
    let area = r.hit("piano")?;
    for step in [0, 6, 9, 12] {
        r.click(area.left_center() + vec2(area.width() * (step as f32 + 0.5) / 16., 3.));
    }
    let note = r.hit("note-0")?.center();
    r.wheel(note, 1.);
    let n = r.app.session.p.blocks[&kick].notes_ref();
    need(
        n.len() == 4 && n[0].len == PPQ / 2 && n.iter().map(|n| n.at).eq([0, 1440, 2160, 2880]),
        "Piano roll changed the rhythm",
    )?;
    let mut part = r.app.session.p.blocks[&kick].clone();
    part.name = "Tight kick".into();
    r.app.session.apply(Command::Edit(part))?;
    press(r, "page-Arrange", false)?;
    let from = r.hit(&format!("bin-{kick}"))?.center();
    let dest = r.hit("drop-0")?.left_center() + vec2(3., 0.);
    r.drag(from, dest);
    settle(r)?;
    let clip = *r.app.selected().first().ok_or("No drop target")?;
    let track = r.app.session.p.owner(clip).ok_or("Missing beat")?.id;
    r.app.session.apply(Command::Mix {
        track,
        value: Mix {
            db: -8.,
            ..Default::default()
        },
    })?;
    Ok(clip)
}

fn guide() -> Vec<f32> {
    // An original, monophonic guide with breaths and modest pitch drift.
    use std::f64::consts::TAU;
    let mut samples = Vec::with_capacity(N);
    for (beat, key) in [
        64, 67, 71, 69, 67, 0, 64, 62, 60, 64, 67, 72, 71, 69, 67, 64,
    ]
    .into_iter()
    .enumerate()
    {
        let count: usize = if beat < 8 { 30000 } else { 24000 };
        let pitch = 440. * 2f64.powf((key as f64 - 69.) / 12.);
        let mut phase = 0.;
        for frame in 0..count {
            let t = frame as f64 / RATE as f64;
            let env = if key == 0 {
                0.
            } else {
                ((t - 0.013) * 50.)
                    .min((count as f64 - frame as f64 - 1900.) / 3300.)
                    .clamp(0., 1.)
            };
            phase += TAU * pitch * (1. + 0.003 * (t * TAU * 4.9).sin()) / RATE as f64;
            let tone = phase.sin() * 0.24 + (2. * phase).sin() * 0.092 + (3. * phase).cos() * 0.045;
            samples.push((env * tone) as f32);
        }
    }
    samples
}

fn backing(r: &mut Rig, kick: Id) -> Result<[Id; 3]> {
    let s = &mut r.app.session;
    s.apply(Command::Name(TITLE.into()))?;
    s.apply(Command::Tempo {
        at: 2 * BAR,
        bpm: 120000,
    })?;
    let mut drum = |name: &str, preset: &str, key: u8, steps: &[u64], db: f32| -> Result<Id> {
        let notes = steps
            .iter()
            .map(|step| {
                let mut n = Note::new(key, *step * PPQ / 4, PPQ / 5);
                n.velocity = if step % 4 == 0 { 0.89 } else { 0.52 };
                n
            })
            .collect();
        let block = s.apply(Command::Create(Block::notes(name, preset, BAR, notes)))?;
        sections::layer(s, name, block, 0, db, 0., 0.)
    };
    let snap = drum("Clap", "hand-clap", 38, &[4, 12], -10.)?;
    let shaker = drum(
        "Shaker",
        "dry-shaker",
        42,
        &[0, 2, 4, 6, 8, 10, 11, 12, 14],
        -13.,
    )?;
    let first = sections::group(s, "Street beat", vec![kick, snap, shaker])?;
    let kit = s.p.owner(first).ok_or("Missing rhythm layer")?.id;
    for i in 1..4 {
        s.apply(Command::Copy {
            clip: first,
            deep: false,
            at: BAR * i,
        })?;
    }
    let notes = [
        (0, 40),
        (3, 47),
        (6, 52),
        (8, 36),
        (11, 43),
        (14, 47),
        (16, 33),
        (18, 40),
        (19, 45),
        (22, 43),
        (24, 35),
        (27, 42),
        (29, 47),
        (31, 38),
    ]
    .into_iter()
    .map(|(k, pitch)| {
        Note::new(
            pitch,
            k * PPQ / 2,
            if k == 18 || k == 31 { 380 } else { 700 },
        )
    })
    .collect();
    let bass = s.apply(Command::Create(Block::notes(
        "Low line",
        "rubber-bass",
        4 * BAR,
        notes,
    )))?;
    let low = sections::layer(s, "Low line", bass, 0, -7., 0., 0.)?;
    let bass_id = s.p.owner(low).ok_or("Missing bass")?.id;
    let notes = [
        (0, 64),
        (1, 69),
        (3, 72),
        (6, 76),
        (8, 71),
        (11, 74),
        (12, 71),
        (14, 67),
    ]
    .into_iter()
    .map(|(k, pitch)| Note::new(pitch, k * PPQ / 2, 360))
    .collect();
    let chime = s.apply(Command::Create(Block::notes(
        "Answer",
        "wood-mallet",
        BAR * 2,
        notes,
    )))?;
    sections::layer(s, "Answer", chime, BAR * 2, -9., 0.3, 0.)?;
    settle(r)?;
    Ok([first, kit, bass_id])
}
fn voice(r: &mut Rig) -> Result<(Id, String)> {
    key(r, Key::Home, Modifiers::NONE);
    find_gate::action(r, "prepare a recording", "vocal")?;
    let pcm = guide();
    let dry = Asset::mono(pcm.clone(), RATE)?.hash()?;
    r.app.checked_ports(device::Endpoints {
        input: "Generated voice".into(),
        input_channels: 1,
        input_rate: RATE,
        output: "Silent rehearsal".into(),
        output_rate: RATE,
        output_channels: 2,
    });
    r.frame(vec![]);
    let rev = r.app.session.rev;
    need(
        pcm.len() == N && r.app.cursor() == 0,
        "Begin the full four bars at zero",
    )?;
    r.app.simulate_checked_take(&pcm)?;
    need(r.app.active(), "Synthetic input did not enter recording")?;
    // A full-length input reaches its limit before the next frame. Unlike
    // partial takes it stops automatically. A second click would start Play.
    settle(r)?;
    need(
        !r.app.active() && r.app.session.rev == rev + 1 && r.app.session.p.pending_takes.len() == 1,
        "Expected one complete take after the automatic stop",
    )?;
    let block = r.app.focus();
    let mut take = r
        .app
        .session
        .p
        .blocks
        .get(&block)
        .ok_or("Lost guide")?
        .clone();
    need(
        take.source() == Some(&dry),
        "Input bytes changed after recording",
    )?;
    take.name = "Guide".into();
    r.app.session.apply(Command::Edit(take))?;
    settle(r)?;
    press(r, "place-recorded", true)?;
    let clip = *r.app.selected().first().ok_or("No take")?;
    let id = r.app.session.p.owner(clip).ok_or("Missing guide track")?.id;
    r.app.session.apply(Command::TrackName {
        track: id,
        name: "Guide".into(),
    })?;
    settle(r)?;
    Ok((id, dry))
}
fn draw(r: &mut Rig, beats: f32, points: &[(f32, f32)]) -> Result<()> {
    press(r, "fit", false)?;
    let area = r.hit("volume-plot")?;
    let width = area.width() - 12.;
    for i in 0..3 {
        let scale = r.hit(&format!("lane-axis-{i}"))?;
        need(
            !area.expand(7.).intersects(scale) && r.screen.contains_rect(scale),
            "Scale overlaps an editable point or falls outside the window",
        )?;
    }
    for &(beat, portion) in points {
        let point = area.left_bottom() + vec2(width * beat / beats, -area.height() * portion);
        let rev = r.app.session.rev;
        r.click(point);
        need(
            r.app.session.rev == rev + 1 && r.hit("volume-plot")? == area,
            &format!("Missing point at {beat} or moving plot"),
        )?;
    }
    Ok(())
}
fn shot(r: &mut Rig, folder: &Path, n: usize) -> Result<()> {
    r.frame(vec![Event::PointerGone]);
    for _ in 0..12 {
        r.frame(vec![]);
    }
    need(
        !r.app.notice().contains(['\\', '/']),
        "Keep local paths outside the view",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[n])))
}
fn build(folder: &Path) -> Result<(Id, String)> {
    let mut r = Rig::new(980., 640.);
    let kick = rhythm(&mut r)?;
    let [first, kit, low] = backing(&mut r, kick)?;
    let shared = r.app.session.p.clip(first).ok_or("Missing beat")?.block;
    r.double(&format!("clip-{first}"))?;
    settle(&mut r)?;
    need(
        r.app.scope() == shared,
        "Double click did not open the linked beat",
    )?;
    let shaker = r
        .app
        .session
        .p
        .tracks_in(shared)
        .ok_or("Missing drum group")?[2]
        .id;
    press(&mut r, "page-Mixer", false)?;
    press(&mut r, &format!("mix-volume-{shaker}"), false)?;
    press(&mut r, "lane-pan", false)?;
    draw(&mut r, 4., &[(0., 0.25), (2., 0.75), (4., 0.25)])?;
    press(&mut r, "back", false)?;
    let (lead, hash) = voice(&mut r)?;
    r.screen = Rect::from_min_size(eframe::egui::Pos2::ZERO, vec2(1420., 866.));
    settle(&mut r)?;
    press(&mut r, "page-Mixer", false)?;
    press(&mut r, "add-bus", true)?;
    let bus = r
        .app
        .session
        .p
        .buses()
        .first()
        .ok_or("Missing shared fader")?
        .id;
    type_in(&mut r, "bus-name", "Groove")?;
    for id in [kit, low] {
        press(&mut r, &format!("route-to-{id}"), true)?;
    }
    press(&mut r, "mix-levels", false)?;
    press(&mut r, &format!("mix-volume-{bus}"), false)?;
    draw(
        &mut r,
        16.,
        &[
            (0., 0.375),
            (6., 0.375),
            (7., 0.25),
            (8., 0.5),
            (14., 0.5),
            (16., 0.25),
        ],
    )?;
    press(&mut r, "page-Mixer", false)?;
    press(&mut r, &format!("mix-volume-{lead}"), false)?;
    find_gate::action(&mut r, "pan automation", "pan-lane")?;
    draw(
        &mut r,
        16.,
        &[
            (0., 0.5),
            (2., 0.25),
            (4., 0.5),
            (7., 0.875),
            (8., 0.5),
            (12., 0.25),
            (14., 0.75),
            (16., 0.5),
        ],
    )?;
    press(&mut r, "volume-prev", false)?;
    press(&mut r, "volume-prev", false)?;
    shot(&mut r, folder, 0)?;
    r.screen = Rect::from_min_size(eframe::egui::Pos2::ZERO, vec2(980., 640.));
    settle(&mut r)?;
    press(&mut r, "lane-delay", false)?;
    draw(
        &mut r,
        16.,
        &[
            (0., 0.),
            (3., 0.),
            (3.5, 0.625),
            (4., 0.),
            (7., 0.),
            (7.75, 0.75),
            (8.5, 0.),
            (14., 0.),
            (15., 0.5),
            (16., 0.),
        ],
    )?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app
            .session
            .p
            .track(lead)
            .is_some_and(|t| t.motion.delay.points.len() == 9),
        "Undo changed a different lane",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r)?;
    press(&mut r, "volume-prev", false)?;
    shot(&mut r, folder, 1)?;
    let p = &r.app.session.p;
    need(
        p.tracks.len() == 4
            && p.uses(shared) == 4
            && p.frame(2 * BAR) == 240000
            && p.song_frames() == N as u64,
        "Tempo or repeat count changed",
    )?;
    storage::save(p, &folder.join(format!("{TITLE}.nest")))?;
    Ok((lead, hash))
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let (lead, hash) = build(folder)?;
    let path = folder.join(format!("{TITLE}.nest"));
    let before = fs::read(&path).map_err(err)?;
    need(
        before.starts_with(b"TRACKN11"),
        "Automation requires format 11",
    )?;
    let mut r = Rig::new(1270., 770.);
    r.app.launch_file(path.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    let track = p.track(lead).ok_or("Missing reopened guide")?;
    let shared = p.tracks[0].clips[0].block;
    let beat = p.tracks_in(shared).ok_or("Missing linked beat")?;
    let bus = p.buses().first().ok_or("Missing groove bus")?;
    need(
        p.media.len() == 1
            && p.media.get(&hash).ok_or("Missing take source")?.hash()? == hash
            && p.start(&track.clips[0]) == 0
            && track.motion.pan.points.len() == 8
            && track.motion.delay.points.len() == 10
            && beat[2].motion.pan.points.len() == 3
            && p.uses(shared) == 4
            && bus.name == "Groove"
            && bus.volume.points.len() == 6
            && p.output(p.tracks[0].id) == Some(bus.id)
            && p.output(p.tracks[1].id) == Some(bus.id),
        "The reopened mixer differs from the song",
    )?;
    press(&mut r, "page-Mixer", false)?;
    r.hit(&format!("mix-lane-pan-{lead}"))?;
    r.hit(&format!("mix-lane-delay-{lead}"))?;
    shot(&mut r, folder, 2)?;
    press(&mut r, &format!("mix-lane-delay-{lead}"), false)?;
    press(&mut r, "volume-bypass", true)?;
    let mut bypassed = Renderer::new(&r.app.session.p, 0)?;
    for _ in 0..N {
        bypassed.next_frame()?;
        if bypassed.wet != [0.; 2] {
            return Err("Bypassed send leaked into the return".into());
        }
    }
    key(&mut r, Key::Z, Modifiers::COMMAND);
    settle(&mut r)?;
    need(
        !r.app.session.dirty(),
        "Undo did not restore the reopened file",
    )?;
    let heard = device::rehearse(&p, RATE, 163)?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    for (action, name) in [
        ("float", "Mix.wav"),
        ("wav", "Delivery.wav"),
        ("flac", "Delivery.flac"),
        ("stems", "Stems"),
        ("feeds", "Feeds"),
        ("blocks", "Groups"),
        ("parts", "Parts"),
    ] {
        press(&mut r, &format!("export-{action}"), false)?;
        deliver(&mut r, folder, name)?;
    }
    let mix = wave(&folder.join("Mix.wav"))?;
    let error = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    let wet = wave(&folder.join("Stems/return-delay.wav"))?;
    let peak = |audio: &[f32]| audio.iter().fold(0.0f32, |v, x| v.max(x.abs()));
    let wet_peak = peak(&wet);
    let stems = manifest(&folder.join("Stems"))?;
    let feeds = manifest(&folder.join("Feeds"))?;
    need(
        stems["version"] == 5
            && stems["automation"] == feeds["automation"]
            && stems["routing"] == feeds["routing"]
            && stems["files"].as_array().is_some_and(|a| a.len() == 4)
            && feeds["files"].as_array().is_some_and(|a| a.len() == 5),
        "Missing automated stem metadata",
    )?;
    need(
        heard.len() == N
            && mix == heard.as_flattened()
            && peak(&mix) < 0.89
            && peak(&mix) > 0.04
            && error < 0.000002
            && wet_peak > 0.005
            && wet == wave(&folder.join("Feeds/return-delay.wav"))?,
        "The monitor, mix or shared return did not match",
    )?;
    let count = |dir: &str| -> Result<usize> {
        Ok(manifest(&folder.join(dir))?["files"]
            .as_array()
            .ok_or("No blocks")?
            .len())
    };
    let groups = count("Groups")?;
    let parts = count("Parts")?;
    need(
        groups == 7 && parts == 15 && fs::read(path).map_err(err)? == before && !r.app.active(),
        "The printed placements changed or audio started",
    )?;
    let report = json!({"version":11,"frames":N,"rate":RATE,"tempo":[96,120],"transition_frame":240000,"beat_copies":p.uses(shared),"stems":4,"feeds":5,"groups":groups,"parts":parts,"pan_points":track.motion.pan.points.len(),"send_points":track.motion.delay.points.len(),"trim_points":bus.volume.points.len(),"wet_peak":wet_peak,"peak":peak(&mix),"stem_error":error,"dry_sha256":hash,"monitor_matches":true,"hardware":false});
    fs::write(
        folder.join("motion-check.json"),
        serde_json::to_vec_pretty(&report).map_err(err)?,
    )
    .map_err(err)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn create_the_first_beat_without_a_preset_session() {
        let mut r = Rig::new(980., 640.);
        let clip = rhythm(&mut r).unwrap();
        assert_eq!(r.app.session.p.clip(clip).unwrap().at, 0);
        assert!(!r.app.active());
    }

    #[test]
    fn automation_runs_from_the_first_kick_to_printed_stems_and_independent_blocks() {
        let temp = crate::scratch::dir("motion");
        let folder = temp.join("Song");
        let report = verify(&folder).unwrap();
        assert_eq!(report["frames"], 432000);
        assert_eq!(report["beat_copies"], 4);
        assert_eq!(report["tempo"], json!([96, 120]));
        assert_eq!(report["stems"], 4);
        assert_eq!(report["feeds"], 5);
        assert_eq!(report["groups"], 7);
        assert_eq!(report["parts"], 15);
        assert_eq!(report["monitor_matches"], true);
        assert_eq!(report["hardware"], false);
        assert!(report["stem_error"].as_f64().unwrap() < 0.000002);
        assert!(report["wet_peak"].as_f64().unwrap() > 0.005);
        if let Some(root) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in VIEWS {
                let file = format!("{name}.png");
                fs::copy(
                    folder.join(&file),
                    std::path::PathBuf::from(&root).join(&file),
                )
                .unwrap();
            }
            fs::copy(
                folder.join("motion-check.json"),
                std::path::PathBuf::from(root).join("motion-check.json"),
            )
            .unwrap();
        }
    }
}
