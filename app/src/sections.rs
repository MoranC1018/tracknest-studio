//! Original voice-first arrangement made only for the device-free release check.
use super::*;
use crate::commands::{Command, Session};
use serde_json::{json, Value};
const TWO: u64 = 2 * BAR;
const THEME: [u8; 8] = [62, 67, 65, 64, 69, 67, 72, 69];

// The timing is written out here so a pitch detector regression has an oracle.
// The melody is a dry synthetic guide. No recorded or external song is used.
fn guide(path: &Path) -> Result<()> {
    use std::f32::consts::TAU;
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .map_err(err)?;
    for (key, units) in THEME.into_iter().zip([3, 1, 2, 2, 3, 1, 2, 2]) {
        let duration = units * 15000;
        let f = 440. * 2.0f32.powf((key as f32 - 69.) / 12.);
        let mut phase = 0f32;
        for i in 0..duration {
            let t = i as f32 / RATE as f32;
            let edge = ((i - 300) as f32 / 430.)
                .min((duration - i - 2700) as f32 / 900.)
                .clamp(0., 1.);
            phase = (phase + TAU * f * (1. + 0.003 * (TAU * 5. * t).sin()) / RATE as f32) % TAU;
            let v = edge
                * (0.31 * phase.sin() + 0.07 * (phase * 2.).sin() + 0.046 * (phase * 3.).sin());
            w.write_sample((v * 32767.).round() as i16).map_err(err)?;
        }
    }
    w.finalize().map_err(err)
}

pub(super) fn layer(
    s: &mut Session,
    name: &str,
    block: Id,
    at: u64,
    db: f32,
    pan: f32,
    send: f32,
) -> Result<Id> {
    let track = s.apply(Command::Track {
        scope: 0,
        name: name.into(),
    })?;
    s.apply(Command::Mix {
        track,
        value: Mix {
            db,
            pan,
            send,
            ..Default::default()
        },
    })?;
    s.apply(Command::Place { track, block, at })
}

fn pattern(s: &mut Session, name: &str, sound: &str, notes: Vec<Note>) -> Result<Id> {
    s.apply(Command::Create(Block::notes(name, sound, TWO, notes)))
}

pub(super) fn group(s: &mut Session, name: &str, clips: Vec<Id>) -> Result<Id> {
    let id = s.apply(Command::Group {
        clips,
        name: name.into(),
    })?;
    let empty: Vec<_> =
        s.p.tracks
            .iter()
            .filter(|t| t.clips.is_empty())
            .map(|t| Command::RemoveTrack(t.id))
            .collect();
    if !empty.is_empty() {
        s.apply(Command::Batch(empty))?;
    }
    Ok(id)
}

fn open_line(r: &mut Rig, dir: &Path) -> Result<(Id, Id, Id)> {
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks.is_empty(),
        "Expected a blank workspace",
    )?;
    let dry_file = dir.join("Dry guide.wav");
    guide(&dry_file)?;
    r.drop_files(vec![dry_file])?;
    let dry = r.app.focus();
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.blocks[&dry].is_audio(),
        "Drop should add an unplaced take",
    )?;
    r.press("extract")?;
    r.await_job()?;
    let motif = r.app.focus();
    let mut line = r.app.session.p.blocks[&motif].clone();
    let keys: Vec<_> = line.notes_ref().iter().map(|n| n.key).collect();
    need(keys == THEME, &format!("Guide notes changed: {keys:?}"))?;
    need(line.length == TWO, "The guide should be two bars")?;
    line.name = "Lantern motif".into();
    r.app.session.apply(Command::Edit(line))?;
    r.press("put")?;
    let phrase = *r.app.selected().first().ok_or("No placed melody")?;
    let bin = r.hit(&format!("bin-{dry}"))?.center();
    let lane = r.hit("drop-0")?;
    r.drag(bin, lane.left_center() + vec2(3., 0.));
    let voice = *r.app.selected().first().ok_or("Dry guide was not placed")?;
    let s = &mut r.app.session;
    need(
        voice != phrase && s.p.clip(voice).is_some_and(|c| c.block == dry && c.at == 0),
        "The original take moved or was discarded",
    )?;
    s.apply(Command::Name("Lantern Steps".into()))?;
    for (c, db, pan, send) in [(voice, -10., 0.05, 0.07), (phrase, -6., -0.12, 0.18)] {
        let track = s.p.owner(c).ok_or("Missing intro track")?.id;
        s.apply(Command::Mix {
            track,
            value: Mix {
                db,
                pan,
                send,
                ..Default::default()
            },
        })?;
    }
    let intro = group(s, "First light", vec![voice, phrase])?;
    Ok((intro, motif, dry))
}

fn pitch_sequence(steps: &[(u8, u64, u64)]) -> Vec<Note> {
    steps
        .iter()
        .map(|&(key, start, len)| Note::new(key, start * PPQ / 2, len))
        .collect()
}
fn parts(s: &mut Session, motif: Id) -> Result<(Id, Id, Id, Id)> {
    s.apply(Command::Tempo {
        at: TWO,
        bpm: 120000,
    })?;
    s.apply(Command::Tempo {
        at: 2 * TWO,
        bpm: 100000,
    })?;
    let bass = pattern(
        s,
        "Walking bass",
        "round-bass",
        pitch_sequence(&[
            (38, 0, 1200),
            (45, 3, 390),
            (41, 6, 715),
            (36, 8, 920),
            (43, 11, 400),
            (33, 14, 870),
        ]),
    )?;
    let pluck = pattern(
        s,
        "Counterline",
        "nylon-pluck",
        pitch_sequence(&[
            (50, 1, 460),
            (57, 3, 390),
            (53, 5, 600),
            (60, 7, 340),
            (48, 9, 500),
            (55, 11, 520),
            (52, 13, 340),
            (57, 15, 480),
        ]),
    )?;
    let shaker = pattern(
        s,
        "Shaker accents",
        "dry-shaker",
        (0..8)
            .map(|i| {
                let mut n = Note::new(48, i * PPQ + PPQ / 2, 190);
                n.velocity = if i % 2 == 0 { 0.66 } else { 0.41 };
                n
            })
            .collect(),
    )?;
    let clips = vec![
        layer(s, "Motif", motif, TWO, -3., 0.08, 0.28)?,
        layer(s, "Bass", bass, TWO, -5., 0., 0.)?,
        layer(s, "Plucked response", pluck, TWO, -4., -0.31, 0.28)?,
        layer(s, "Shaker", shaker, TWO, -6., 0.25, 0.04)?,
    ];
    let middle = group(s, "Offbeats", clips)?;
    let at = 2 * TWO;
    let kick = pattern(
        s,
        "Kick pattern",
        "deep-kick",
        [0, 3, 4, 8, 10, 12, 15]
            .into_iter()
            .map(|i| Note::new(36, i * PPQ / 2, 316))
            .collect(),
    )?;
    let snare = pattern(
        s,
        "Backbeat",
        "room-snare",
        [1, 3, 5, 7]
            .into_iter()
            .map(|i| Note::new(38, i * PPQ, 420))
            .collect(),
    )?;
    let pair = vec![
        layer(s, "Kick", kick, at, -3., 0., 0.)?,
        layer(s, "Backbeat", snare, at, -5., 0.13, 0.13)?,
    ];
    let pulse = group(s, "Percussion", pair)?;
    let bed = pattern(
        s,
        "Air and strings",
        "string-pad",
        pitch_sequence(&[
            (50, 0, 3740),
            (53, 0, 3740),
            (57, 0, 3740),
            (48, 8, 3840),
            (52, 8, 3840),
            (55, 8, 3840),
        ]),
    )?;
    let pile = vec![
        pulse,
        layer(s, "Motif", motif, at, -0.5, -0.12, 0.25)?,
        layer(s, "Low end", bass, at, -2., 0., 0.02)?,
        layer(s, "Strings", bed, at, -5., 0.26, 0.39)?,
    ];
    let build = group(s, "Lift", pile)?;
    let repeat = s.apply(Command::Copy {
        clip: build,
        at: at + TWO,
        deep: false,
    })?;
    need(s.p.uses(motif) == 4, "A repeated motif is missing")?;
    let mut edit = s.p.blocks[&motif].clone();
    edit.notes_mut().ok_or("Motif was flattened")?[2].velocity = 0.62;
    s.apply(Command::Edit(edit))?;
    let ending = s.isolate(repeat)?;
    need(
        s.undo() && s.p.uses(motif) == 4 && s.redo() && s.p.uses(motif) == 3,
        "Isolating the last return changed earlier sections",
    )?;
    let final_id = s.p.clip(ending).ok_or("Missing new ending")?.block;
    let alt =
        s.p.tracks_in(final_id)
            .and_then(|tracks| tracks.iter().find(|t| t.name == "Motif"))
            .and_then(|t| t.clips.first())
            .ok_or("Independent motif track is missing")?
            .block;
    let mut line = s.p.blocks[&alt].clone();
    need(
        alt != motif && line.notes_ref()[2].velocity == 0.62,
        "The shared edit was lost on deep copy",
    )?;
    if let Kind::Notes { notes, preset, .. } = &mut line.kind {
        *preset = "tine-keys".into();
        notes[7].key = 74;
        notes[7].len = TWO - notes[7].at;
    }
    line.name = "High answer".into();
    s.apply(Command::Edit(line))?;
    let mut answer = s.p.blocks[&final_id].clone();
    answer.name = "High ending".into();
    s.apply(Command::Edit(answer))?;
    let ending_track = s.p.owner(ending).ok_or("No ending channel")?.id;
    s.apply(Command::TrackName {
        track: ending_track,
        name: "High ending".into(),
    })?;
    let last = group(s, "Wide return", vec![build, ending])?;
    Ok((middle, last, build, alt))
}

fn guide_frame(p: &Project, clip: Id) -> Result<u64> {
    let c = p.clip(clip).ok_or("Missing first section")?;
    need(c.locks.len() == 1, "Expected an embedded dry performance")?;
    c.locks
        .values()
        .next()
        .copied()
        .ok_or_else(|| "Missing recording placement".to_owned())
}

fn reorder(s: &mut Session, a: Id, b: Id, dir: &Path) -> Result<[u64; 3]> {
    let map = s.p.tempos.clone();
    let origin = guide_frame(&s.p, a)?;
    let ta = s.p.owner(a).ok_or("Missing intro channel")?.id;
    let tb = s.p.owner(b).ok_or("Missing middle channel")?.id;
    let order = s.p.tracks.clone();
    s.apply(Command::Batch(vec![
        Command::Move {
            clip: a,
            track: ta,
            at: TWO,
        },
        Command::Move {
            clip: b,
            track: tb,
            at: 0,
        },
    ]))?;
    let moved = guide_frame(&s.p, a)?;
    need(
        moved == s.p.frame(TWO) && s.p.tempos == map,
        "Reordering moved the tempo map or missed the guide",
    )?;
    let path = dir.join("Order check.nest");
    storage::save(&s.p, &path)?;
    let q = storage::open(&path)?;
    need(
        guide_frame(&q, a)? == moved && q.tracks == s.p.tracks && q.blocks == s.p.blocks,
        "Reopening the changed order broke the arrangement",
    )?;
    need(
        s.undo() && s.p.tracks == order && s.redo() && s.p.tracks == q.tracks && s.undo(),
        "The order did not survive a full history cycle",
    )?;
    need(
        s.p.tracks == order && s.p.tempos == map,
        "The original arrangement did not return",
    )?;
    Ok([origin, moved, guide_frame(&s.p, a)?])
}

fn exports(p: &Project, dir: &Path) -> Result<Value> {
    let cancel = AtomicBool::new(false);
    let tail = RATE as u64 * 2;
    let cut = dir.join("Hard cut.wav");
    let release = dir.join("With release.wav");
    let a = formats::export(p, &cut, Output::Float, 0, &cancel)?;
    let b = formats::export(p, &release, Output::Float, tail, &cancel)?;
    need(
        a.frames == 892800 && b.frames == a.frames + tail && b.peak < 1.,
        "Check arrangement length or headroom",
    )?;
    let mut dry = hound::WavReader::open(cut).map_err(err)?;
    let mut full = hound::WavReader::open(release).map_err(err)?;
    let mut samples = full.samples::<f32>();
    let mut energy = [0f64; 2];
    let mut count = [0usize; 2];
    let first_end = p.frame(TWO);
    let lift = p.frame(2 * TWO);
    for (i, x) in dry.samples::<f32>().enumerate() {
        let y = samples
            .next()
            .ok_or("Truncated tail export")?
            .map_err(err)?;
        need(
            x.map_err(err)? == y,
            "The release setting changed the main song",
        )?;
        let frame = i as u64 / 2;
        if frame < first_end || frame >= lift {
            let slot = usize::from(frame >= lift);
            count[slot] += 1;
            energy[slot] += f64::from(y).powi(2);
        }
    }
    let mut tail_peak = 0f32;
    for x in samples {
        tail_peak = tail_peak.max(x.map_err(err)?.abs());
    }
    let ratio = (energy[1] / count[1] as f64) / (energy[0] / count[0] as f64);
    let gain = 10. * ratio.log10();
    need(
        gain > 1. && tail_peak > 0.0005,
        &format!("Insufficient contrast {gain:.2} dB or empty tail {tail_peak:.6}"),
    )?;
    let folder = dir.join("Stems");
    let stems = formats::export(p, &folder, Output::Stems, tail, &cancel)?;
    let error = accept::reconstruction(p, &folder, tail)?;
    let groups = formats::export(p, &dir.join("Groups"), Output::Blocks, 0, &cancel)?;
    let single = formats::export(p, &dir.join("Individual"), Output::Explode, 0, &cancel)?;
    need(
        groups.files == 3 && single.files == 16 && stems.files == 4,
        "Unexpected handoff file count",
    )?;
    let manifest = |kind: &str| -> Result<Value> {
        let path = dir.join(kind).join("manifest.json");
        serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)
    };
    let bundle = manifest("Groups")?;
    let pieces = manifest("Individual")?;
    for (i, start) in [0_u64, 240000, 432000].into_iter().enumerate() {
        need(
            bundle["files"][i]["start_frame"] == start,
            "Incorrect group placement metadata",
        )?;
    }
    let mut names = std::collections::BTreeSet::new();
    for f in pieces["files"]
        .as_array()
        .ok_or("Incomplete placement manifest")?
    {
        need(
            names.insert(f["file"].as_str().ok_or("Missing block name")?),
            "Duplicate block export file",
        )?;
    }
    Ok(
        json!({"song_frames":a.frames,"tail_frames":b.frames-a.frames,"tail_peak":tail_peak,
        "late_gain_db":gain,"peak_dbfs":db(b.peak),"groups":groups.files,"individual":single.files,
        "stems":stems.files,"stem_error":error,"common_audio_identical":true}),
    )
}

pub(super) fn arrange(dir: &Path) -> Result<Value> {
    let mut r = Rig::new(1470., 886.);
    r.frame(vec![]);
    r.frame(vec![]);
    let (intro, motif, dry) = open_line(&mut r, dir)?;
    let s = &mut r.app.session;
    let hash = s.p.blocks[&dry].source().ok_or("Guide missing")?.to_owned();
    let (middle, last, build, alt) = parts(s, motif)?;
    let anchors = reorder(s, intro, middle, dir)?;
    let path = dir.join("Lantern Steps.nest");
    storage::save(&s.p, &path)?;
    let mut reopened = Rig::new(1470., 886.);
    reopened.app.launch_file(path.clone());
    reopened.await_job()?;
    need(
        reopened.app.saved_path() == Some(path.as_path()) && !reopened.app.active(),
        "Failed to open through Tracknest startup",
    )?;
    let p = reopened.app.session.p.clone();
    need(
        p.blocks == s.p.blocks && p.tracks == s.p.tracks && p.tempos == s.p.tempos,
        "Group structure changed on reopen",
    )?;
    need(
        p.blocks[&motif].notes_ref()[7].key == 69
            && p.blocks[&alt].notes_ref()[7].key == 74
            && p.uses(motif) == 3
            && p.uses(alt) == 1,
        "Deep edits leaked into a linked part",
    )?;
    let original = p.media.get(&hash).ok_or("Missing performance")?;
    need(
        p.media.len() == 1
            && original.hash()? == hash
            && original.frames == 240000
            && p.blocks[&dry].source() == Some(hash.as_str()),
        "Dry recording changed",
    )?;
    reopened.frame(vec![]);
    reopened.frame(vec![]);
    reopened.press("fit")?;
    reopened.screenshot(&dir.join("Three sections.png"))?;
    reopened.double(&format!("clip-{last}"))?;
    need(
        reopened.app.scope() == p.clip(last).ok_or("No return")?.block,
        "Cannot edit the return",
    )?;
    reopened.press("fit")?;
    reopened.double(&format!("clip-{build}"))?;
    need(
        reopened.app.scope() == p.clip(build).ok_or("No build")?.block,
        "Cannot edit the nested section",
    )?;
    reopened.press("loop")?;
    reopened.hit("loop-active")?;
    reopened.press("fit")?;
    reopened.screenshot(&dir.join("Group loop.png"))?;
    reopened.press("back")?;
    reopened.press("back")?;
    need(
        reopened.app.scope() == 0 && !reopened.app.active(),
        "Cannot return to Arrange",
    )?;
    let mut result = exports(&p, dir)?;
    result["original_preserved"] = json!(true);
    result["guide_notes"] = json!(p.blocks[&motif].notes_ref().len());
    result["theme_uses"] = json!(p.uses(motif));
    result["take_anchors"] = json!(anchors);
    result["tempo"] = json!(p.tempos.iter().map(|x| x.bpm / 1000).collect::<Vec<_>>());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_breadcrumb_distinguishes_a_single_occurrence_and_jumps_to_the_song() {
        use eframe::egui::Key;
        for width in [980., 1470.] {
            let mut s = Session::new();
            let block = pattern(&mut s, "Guide", "soft-keys", vec![Note::new(60, 0, PPQ)]).unwrap();
            let item = layer(&mut s, "Simple", block, 0, -6., 0., 0.).unwrap();
            let child = group(&mut s, "Very long inner arrangement name", vec![item]).unwrap();
            let top = group(
                &mut s,
                "Outer group with a long name for a compact view",
                vec![child],
            )
            .unwrap();
            let mut r = Rig::new(width, 640.);
            r.app.session = Session::from_project(s.p);
            r.frame(vec![]);
            r.frame(vec![]);
            r.double(&format!("clip-{top}")).unwrap();
            r.double(&format!("clip-{child}")).unwrap();
            assert!(r.app.notice().contains("placed once"), "{}", r.app.notice());
            r.press("fit").unwrap();
            let lane = r.hit("arrange-canvas").unwrap();
            let edge = r.hit(&format!("clip-{item}")).unwrap().right();
            assert!(
                (lane.right() - edge).abs() < 28.,
                "Fit left {} pixels unused in a nested group",
                lane.right() - edge
            );
            let parent = r.hit("breadcrumb-parent").unwrap();
            let label = r.hit("breadcrumb-current").unwrap();
            let fit = r.hit("fit").unwrap();
            assert!(r.hit("breadcrumb-song").unwrap().right() < parent.left());
            assert!(
                parent.right() < label.left() && label.right() < fit.left() && fit.right() < width
            );
            r.press("breadcrumb-parent").unwrap();
            assert_eq!(r.app.scope(), r.app.session.p.clip(top).unwrap().block);
            r.double(&format!("clip-{child}")).unwrap();
            r.press("breadcrumb-song").unwrap();
            assert!(r.app.scope() == 0 && r.app.selected() == [top]);
            r.press("Linked Copy").unwrap();
            r.double(&format!("clip-{top}")).unwrap();
            assert!(
                r.app.notice().contains("2 linked placements"),
                "{}",
                r.app.notice()
            );
            let mods = Modifiers {
                alt: true,
                ..Default::default()
            };
            for pressed in [true, false] {
                r.frame(vec![Event::Key {
                    key: Key::ArrowLeft,
                    physical_key: Some(Key::ArrowLeft),
                    pressed,
                    repeat: false,
                    modifiers: mods,
                }]);
            }
            assert_eq!(r.app.scope(), 0);
        }
    }

    #[test]
    fn blank_to_three_sections_keeps_take_recurrence_and_independent_ending() {
        let dir = std::env::temp_dir().join(format!("Tracknest-sections-{}", Project::new().id));
        fs::create_dir_all(&dir).unwrap();
        let result = arrange(&dir).unwrap();
        assert_eq!(result["guide_notes"], 8);
        assert_eq!(result["theme_uses"], 3);
        assert_eq!(result["tempo"], json!([96, 120, 100]));
        assert_eq!(result["take_anchors"], json!([0, 240000, 0]));
        assert_eq!(result["song_frames"], 892800);
        assert_eq!(result["tail_frames"], 96000);
        assert_eq!(result["groups"], 3);
        assert_eq!(result["individual"], 16);
        assert_eq!(result["stems"], 4);
        assert!(result["stem_error"].as_f64().unwrap() < 2e-6);
        assert!(result["tail_peak"].as_f64().unwrap() > 0.0005);
        assert!(result["late_gain_db"].as_f64().unwrap() > 1.0);
        assert!(result["original_preserved"].as_bool().unwrap());
        let f = dir.join("Lantern Steps.nest");
        let p = storage::open(&f).unwrap();
        assert_eq!(p.media.len(), 1);
        assert_eq!(p.tracks.len(), 3);
        assert_eq!(p.tracks[2].clips[0].at, 4 * BAR);
        for track in &p.tracks {
            assert!(p.tracks_in(track.clips[0].block).is_some());
        }
    }
}
