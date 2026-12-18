//! Original four-bar performance through capture, editing, automation and delivery.
//! The rehearsal feeds generated samples. No recording device is opened.
use super::*;
use crate::commands::{Command, Session};
use serde_json::{json, Value};
use std::f32::consts::TAU;
const MELODY: [u8; 16] = [
    64, 67, 69, 71, 69, 67, 62, 64, 67, 71, 74, 76, 72, 71, 67, 64,
];
const STEPS: [(u64, f32); 8] = [
    (0, 0.25),
    (2, 1.),
    (3, 0.25),
    (6, 0.25),
    (10, 1.),
    (12, 0.5625),
    (14, 1.),
    (16, 0.),
];
const LENGTH: u64 = 432000;
const TAIL: u64 = 96000;

fn phrase() -> Vec<f32> {
    let mut x = Vec::with_capacity(LENGTH as usize);
    for (beat, key) in MELODY.iter().enumerate() {
        let hz = 440. * 2.0_f32.powf((*key as f32 - 69.) / 12.);
        let span = if beat < 8 { 30000 } else { 24000 };
        let pressure = [0.85, 0.69, 1., 0.73][beat % 4];
        let mut phase = 0.;
        for i in 0..span {
            let t = i as f32 / RATE as f32;
            let fade = ((i - 290) as f32 / 860.)
                .min((span - i - 3250) as f32 / 1350.)
                .clamp(0., 1.);
            phase = (phase + TAU * hz * (1. + 0.003 * (TAU * t * 5.).sin()) / RATE as f32) % TAU;
            x.push(
                pressure
                    * fade
                    * (0.33 * phase.sin()
                        + 0.073 * (2. * phase).sin()
                        + 0.022 * (3. * phase).sin()),
            );
        }
    }
    x.truncate(LENGTH as usize - 1200);
    x
}
fn add(
    s: &mut Session,
    name: &str,
    preset: &str,
    beats: &[(u64, u8)],
    at: u64,
    db: f32,
    pan: f32,
) -> Result<Id> {
    let notes = beats
        .iter()
        .map(|&(pos, key)| Note::new(key, pos * PPQ / 2, PPQ / 2 - 30))
        .collect();
    let id = s.apply(Command::Create(Block::notes(
        name,
        preset,
        4 * BAR - at,
        notes,
    )))?;
    sections::layer(s, name, id, at, db, pan, 0.)
}
fn build(r: &mut Rig) -> Result<(String, Id, Id)> {
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty() && !r.app.active(),
        "Expected a blank arrangement",
    )?;
    r.app.session.apply(Command::Tempo {
        at: 2 * BAR,
        bpm: 120000,
    })?;
    r.press("blank-record")?;
    let original = phrase();
    let hash = Asset::mono(original.clone(), RATE)?.hash()?;
    r.app.inject_dry_fixture(&original)?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.hit("simulated-input")?;
    r.press("transport-play")?;
    r.await_job()?;
    r.frame(vec![]);
    let dry = r.app.focus();
    need(
        r.app.session.p.blocks[&dry].source() == Some(&hash) && !r.app.active(),
        "Dry guide changed or failed to stop",
    )?;
    r.press("extract")?;
    r.await_job()?;
    r.frame(vec![]);
    let notes = r.app.focus();
    let pitches = r.app.session.p.blocks[&notes]
        .notes_ref()
        .iter()
        .map(|n| n.key)
        .collect::<Vec<_>>();
    need(
        pitches == MELODY,
        &format!("Unexpected guide pitches {pitches:?}"),
    )?;
    for (id, name) in [(dry, "First line"), (notes, "Key answer")] {
        let mut source = r.app.session.p.blocks[&id].clone();
        source.name = name.into();
        if let Kind::Notes { preset, .. } = &mut source.kind {
            *preset = "tine-keys".into();
        }
        r.app.session.apply(Command::Edit(source))?;
    }
    r.press("page-Arrange")?;
    for id in [dry, notes] {
        let pos = r.hit(&format!("bin-{id}"))?.center();
        let dest = r.hit("drop-0")?.left_center() + vec2(3., 0.);
        r.drag(pos, dest);
        r.frame(vec![]);
    }
    let s = &mut r.app.session;
    need(s.p.tracks.len() == 2, "Missing take or melody")?;
    s.apply(Command::Name("Tidal Lines".into()))?;
    let lead = s.p.tracks[0].id;
    let melody = s.p.tracks[1].clips[0].id;
    s.apply(Command::TrackName {
        track: lead,
        name: "Guide".into(),
    })?;
    s.apply(Command::TrackName {
        track: s.p.tracks[1].id,
        name: "Keys".into(),
    })?;
    let bass = add(
        s,
        "Round bass",
        "round-bass",
        &[
            (0, 40),
            (4, 47),
            (7, 50),
            (8, 36),
            (11, 43),
            (14, 38),
            (16, 40),
            (19, 47),
            (20, 40),
            (22, 43),
            (24, 36),
            (26, 43),
            (27, 48),
            (28, 38),
            (31, 43),
        ],
        0,
        -5.,
        -0.06,
    )?;
    let bus = sections::group(s, "Backing", vec![melody, bass])?;
    let track = s.p.owner(bus).ok_or("Missing backing track")?.id;
    s.apply(Command::Mix {
        track,
        value: Mix {
            db: -3.,
            send: 0.2,
            ..Mix::default()
        },
    })?;
    let kick = add(
        s,
        "Pulse",
        "deep-kick",
        &[
            (0, 36),
            (3, 36),
            (4, 36),
            (8, 36),
            (11, 36),
            (12, 36),
            (15, 36),
        ],
        2 * BAR,
        -6.,
        0.,
    )?;
    let snare = add(
        s,
        "Snare",
        "room-snare",
        &[(2, 38), (6, 38), (10, 38), (14, 38)],
        2 * BAR,
        -8.,
        0.15,
    )?;
    let hats = add(
        s,
        "Upbeats",
        "dry-shaker",
        &[
            (1, 42),
            (3, 42),
            (5, 42),
            (7, 42),
            (9, 42),
            (11, 42),
            (13, 42),
            (15, 42),
        ],
        2 * BAR,
        -9.,
        0.23,
    )?;
    sections::group(s, "Rhythm", vec![kick, snare, hats])?;
    need(
        s.p.tracks.len() == 3 && s.p.tracks[1].id == track && s.p.frame(4 * BAR) == LENGTH,
        "Arrangement changed",
    )?;
    Ok((hash, track, bus))
}

fn edit(r: &mut Rig, folder: &Path, track: Id, bus: Id) -> Result<()> {
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(980., 640.));
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("fit")?;
    r.press(&format!("clip-{bus}"))?;
    r.press("track-volume")?;
    let rect = r.hit("volume-plot")?;
    let span = rect.width() - 12.;
    for (beat, gain) in STEPS {
        let u = beat as f32 / 16.;
        r.click(rect.left_bottom() + vec2(span * u, -0.5 * rect.height() * gain.sqrt()));
    }
    let curve = &r.app.session.p.track(track).ok_or("No backing")?.volume;
    need(
        curve.points.len() == STEPS.len()
            && curve
                .points
                .iter()
                .zip(STEPS)
                .all(|(p, (beat, g))| p.at == beat * PPQ && (p.gain - g).abs() < 1e-6),
        &format!("The points did not land on their beats {:?}", curve.points),
    )?;
    need(
        r.app.session.undo()
            && r.app.session.p.track(track).unwrap().volume.points.len() == 7
            && r.app.session.redo(),
        "Point history failed",
    )?;
    r.frame(vec![]);
    r.press("volume-bypass")?;
    need(
        r.app.session.p.track(track).unwrap().volume.bypass,
        "Bypass not applied",
    )?;
    r.press("volume-bypass")?;
    r.press("volume-prev")?;
    r.press("volume-prev")?;
    r.press("volume-prev")?;
    r.screenshot(&folder.join("Volume lane.png"))?;
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 790.));
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("page-Mixer")?;
    r.screenshot(&folder.join("Volume mixer.png"))?;
    r.press(&format!("mix-volume-{track}"))?;
    r.press("fit")?;
    r.hit("volume-plot")?;
    r.screenshot(&folder.join("Wide arrangement.png"))?;
    Ok(())
}

fn expected(frame: u64) -> f64 {
    let beat = if frame < 240000 {
        frame as f64 / 30000.
    } else {
        8. + (frame - 240000) as f64 / 24000.
    };
    for pair in STEPS.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if beat <= x1 as f64 {
            return y0 as f64 + (beat - x0 as f64) / (x1 - x0) as f64 * (y1 - y0) as f64;
        }
    }
    0.
}
fn compare(p: &Project, track: Id, folder: &Path) -> Result<(f64, f64)> {
    let mut flat = p.clone();
    flat.track_mut(track)?.volume.bypass = true;
    let mut base = Renderer::new(&flat, TAIL)?;
    need(
        base.end == LENGTH + TAIL,
        "Automation changed render length",
    )?;
    let mut read =
        hound::WavReader::open(folder.join("Stems").join(format!("track-002-{track}.wav")))
            .map_err(err)?;
    let mut wet = hound::WavReader::open(folder.join("Stems/return-delay.wav")).map_err(err)?;
    let clip = &p.tracks[1].clips[0];
    let filename = format!("item-{}-block-{}.wav", clip.id, clip.block);
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("Blocks/manifest.json")).map_err(err)?)
            .map_err(err)?;
    let entries = manifest["files"]
        .as_array()
        .ok_or("Missing reusable files")?;
    let entry = entries
        .iter()
        .find(|v| v["file"] == filename)
        .ok_or("Missing backing group")?;
    need(
        entries.len() == 3
            && entry["start_frame"] == 0
            && entry["frames"] == LENGTH + TAIL
            && entry["placements"] == json!([clip.id])
            && entry["tracks"] == json!([track])
            && entry["definition"] == clip.block
            && manifest["tail_frames"] == TAIL,
        "The printed group lost its editable placement metadata",
    )?;
    let mut group = hound::WavReader::open(folder.join("Blocks").join(filename)).map_err(err)?;
    let mut reusable = group.samples::<f32>();
    let trim = 10_f64.powf(-3. / 20.);
    let mut direct = read.samples::<f32>();
    let mut delayed = wet.samples::<f32>();
    let mut diff = 0_f64;
    let mut energy = 0_f64;
    let mut history = vec![[0_f64; 2]; 12000];
    for frame in 0..base.end {
        base.next_frame()?;
        let g = expected(frame);
        let tap = &mut history[frame as usize % 12000];
        for (ch, previous) in tap.iter_mut().enumerate() {
            // A portable block must omit the outer fader, lane and shared send.
            let before = reusable
                .next()
                .ok_or("Truncated backing group")?
                .map_err(err)? as f64;
            need(before.is_finite(), "Invalid reusable block")?;
            let clean = base.direct[1][ch] as f64;
            diff = diff.max((before * trim - clean).abs());
            let value = clean * g;
            let printed = direct.next().ok_or("Truncated direct stem")?.map_err(err)? as f64;
            let ret = delayed
                .next()
                .ok_or("Truncated shared return")?
                .map_err(err)? as f64;
            let echo = *previous * 10_f64.powf(-6. / 20.);
            *previous = 0.2 * value + 0.25 * *previous;
            need(printed.is_finite() && ret.is_finite(), "Invalid stem data")?;
            diff = diff.max((printed - value).abs()).max((ret - echo).abs());
            energy += printed * printed;
        }
    }
    need(
        direct.next().is_none()
            && delayed.next().is_none()
            && reusable.next().is_none()
            && diff < 2e-6
            && energy > 1.,
        &format!("Volume print diverged by {diff}, energy {energy}"),
    )?;
    Ok((diff, energy))
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut rig = Rig::new(1280., 790.);
    let (hash, track, bus) = build(&mut rig)?;
    edit(&mut rig, folder, track, bus)?;
    let path = folder.join("Tidal Lines.nest");
    storage::save(&rig.app.session.p, &path)?;
    let bytes = fs::read(&path).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN06"),
        "Missing track volume header",
    )?;
    let mut reopened = Rig::new(980., 640.);
    reopened.app.launch_file(path.clone());
    reopened.await_job()?;
    let p = &reopened.app.session.p;
    need(
        !reopened.app.active()
            && p.tracks == rig.app.session.p.tracks
            && p.blocks == rig.app.session.p.blocks
            && p.media.len() == 1
            && p.media[&hash].hash()? == hash
            && p.tracks[1].volume.active(),
        "Volume, dry input or identity changed on reopen",
    )?;
    let cancel = AtomicBool::new(false);
    for (name, mode) in [
        ("Stems", Output::Stems),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
        ("Blocks", Output::Blocks),
    ] {
        formats::export(p, &folder.join(name), mode, TAIL, &cancel)?;
    }
    let (difference, energy) = compare(p, track, folder)?;
    let error = accept::reconstruction(p, &folder.join("Stems"), TAIL)?;
    need(
        bytes == fs::read(path).map_err(err)?,
        "The project changed during export",
    )?;
    Ok(
        json!({"sample_error":difference,"stem_error":error,"backing_energy":energy,"dry_sha256":hash,"dry_frames":p.media[&hash].frames,"blocks":3,"checked_reusable_frames":LENGTH+TAIL,
        "version":6,"tempo":[96,120],"notes":MELODY,"tracks":p.tracks.len(),"points":STEPS.len(),"frames":LENGTH+TAIL,"tail":TAIL,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vocal_guide_to_volume_lane_and_aligned_outputs() {
        let dir = std::env::temp_dir().join(format!("Tracknest-level-test-{}", Project::new().id));
        let result = verify(&dir).unwrap_or_else(|e| panic!("{} {e}", dir.display()));
        assert_eq!(result["frames"], 528000);
        assert_eq!(result["points"], 8);
        assert_eq!(result["checked_reusable_frames"], 528000);
        assert!(result["sample_error"].as_f64().unwrap() < 2e-6);
        assert!(result["stem_error"].as_f64().unwrap() < 2e-6);
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in [
                "Volume lane.png",
                "Volume mixer.png",
                "Wide arrangement.png",
            ] {
                let dest = std::path::PathBuf::from(&path).join(name);
                assert!(!dest.exists());
                fs::copy(dir.join(name), dest).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
