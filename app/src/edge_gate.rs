//! Follow one dry guide from a blank arrangement through two different edits.
//! The source is synthetic. The app never opens an audio endpoint here.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};

const NAME: &str = "Window Seat";
const VIEWS: [&str; 3] = ["Trim a phrase", "Vocal and beat", "Fade at playhead"];
const BEAT: f32 = 42.;
const SOURCE_RATE: u32 = 44100;
const FRAMES: usize = 432000;
fn selected(r: &Rig) -> Result<Id> {
    match *r.app.selected() {
        [id] => Ok(id),
        _ => Err("Expected one selected clip".into()),
    }
}
fn seek(r: &mut Rig, beat: f32) -> Result<()> {
    let mut pos = r.hit("arrange-canvas")?.left_top() + vec2(0., 9.);
    pos.x = r.hit("drop-0")?.left() + BEAT * beat;
    r.time += 0.5;
    r.click(pos);
    settle(r)?;
    need(
        r.app.cursor() == (beat * PPQ as f32) as u64,
        &format!("Could not set playhead to {beat}, got {}", r.app.cursor()),
    )
}
pub(super) fn tempo(r: &mut Rig, beat: f32, bpm: &str) -> Result<()> {
    seek(r, beat)?;
    find_gate::action(r, "tempo", "tempo")?;
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(bpm.into())]);
    key(r, Key::Enter, Modifiers::NONE);
    settle(r)
}
fn grip(r: &mut Rig, id: Id, name: &str, beats: f32, preview: Option<&Path>) -> Result<()> {
    let start = r.hit(&format!("{name}-{id}"))?.center();
    let end = start + vec2(BEAT * beats, 0.);
    let rev = r.app.session.rev;
    r.button(start, true);
    r.frame(vec![Event::PointerMoved(end)]);
    r.frame(vec![Event::PointerMoved(end)]);
    r.hit("edge-preview")?;
    need(
        r.app.session.rev == rev,
        "The drag changed an edit before release",
    )?;
    if let Some(dir) = preview {
        need(
            !r.app.notice().contains(['\\', '/']),
            "Check status before capturing the preview",
        )?;
        r.capture_frame(&dir.join(format!("{}.png", VIEWS[0])))?;
    }
    r.button(end, false);
    settle(r)?;
    need(
        r.app.session.rev == rev + 1 && selected(r)? == id,
        &format!("Expected one {name} gesture. {}", r.app.notice()),
    )
}
fn place(r: &mut Rig, block: Id, beat: u64, name: &str, db: f32) -> Result<Id> {
    let from = r.hit(&format!("bin-{block}"))?.center();
    let to = r.hit("drop-0")?.left_center() + vec2(BEAT * beat as f32, 0.);
    r.drag(from, to);
    settle(r)?;
    let id = selected(r)?;
    let p = &r.app.session.p;
    let c = p.clip(id).ok_or("Missing placement")?;
    need(
        c.block == block && c.at == beat * PPQ,
        &format!("Could not place {name} at {beat}, got {:?}", c),
    )?;
    let track = p.owner(id).ok_or("Missing new track")?.id;
    r.app.session.apply(Command::TrackName {
        track,
        name: name.into(),
    })?;
    r.app.session.apply(Command::Mix {
        track,
        value: Mix {
            db,
            ..Default::default()
        },
    })?;
    settle(r)?;
    Ok(id)
}
fn backing(r: &mut Rig, lead: Id) -> Result<[Id; 3]> {
    r.press(&format!("clip-{lead}"))?;
    key(r, Key::Home, Modifiers::NONE);
    settle(r)?;
    find_gate::action(r, "hum to notes", "extract")?;
    let pattern = r.app.focus();
    let b = &r.app.session.p.blocks[&pattern];
    let pitches: Vec<_> = b.notes_ref().iter().map(|n| n.key).collect();
    need(
        pitches == [64, 67, 69, 71, 69, 67, 64, 62] && b.length == 2 * BAR,
        &format!("Unexpected transcription {pitches:?} at {} ticks", b.length),
    )?;
    choose_instrument(r, "nylon-pluck")?;
    need(
        matches!(&r.app.session.p.blocks[&pattern].kind, Kind::Notes{preset,..} if preset=="nylon-pluck"),
        "The sound did not follow the notes",
    )?;
    find_gate::action(r, "show timeline", "arrange")?;
    place(r, pattern, 8, "Nylon", -9.)?;
    press(r, "new-beat", true)?;
    let beat = r.app.focus();
    type_in(r, "beat-name", "Brushes")?;
    for (row, hits) in [
        (0, &[0, 7, 10][..]),
        (2, &[4, 12][..]),
        (5, &[2, 6, 10, 14][..]),
    ] {
        if row == 5 {
            type_in(r, "beat-brush", "76")?;
        }
        for step in hits {
            press(r, &format!("step-{row}-{step}"), true)?;
        }
    }
    press(r, "beat-arrange", false)?;
    let first = place(r, beat, 4, "Drums", 0.)?;
    press(r, "Linked Copy", true)?;
    let middle = selected(r)?;
    press(r, "Linked Copy", true)?;
    let last = selected(r)?;
    grip(r, last, "fade-out", -1., None)?;
    r.press(&format!("clip-{first}"))?;
    settle(r)?;
    grip(r, first, "fade-in", 2., None)?;
    Ok([first, middle, last])
}
fn phrasing(r: &mut Rig, folder: Option<&Path>, a: Id, b: Id) -> Result<()> {
    let source = r.app.session.p.clip(a).ok_or("Missing first line")?.block;
    let before = r.app.session.p.blocks[&source].clone();
    let other = r
        .app
        .session
        .p
        .clip(b)
        .ok_or("Missing second line")?
        .clone();
    r.press(&format!("clip-{a}"))?;
    settle(r)?;
    grip(r, a, "trim-in", 1., None)?;
    grip(r, a, "trim-out", -1., folder)?;
    key(r, Key::Z, Modifiers::COMMAND);
    need(
        r.app
            .session
            .p
            .clip(a)
            .is_some_and(|c| c.offset == 30000 && c.span.is_none()),
        "Undo changed both ends",
    )?;
    key(r, Key::Y, Modifiers::COMMAND);
    settle(r)?;
    grip(r, a, "fade-in", 0.5, None)?;
    grip(r, a, "fade-out", -0.5, None)?;
    need(
        r.app.session.p.clip(b) == Some(&other),
        "Editing the first placement changed its linked copy",
    )?;
    r.press(&format!("clip-{b}"))?;
    settle(r)?;
    seek(r, 8.5)?;
    find_gate::action(r, "fade in to playhead", "fade-in")?;
    seek(r, 15.)?;
    key(r, Key::CloseBracket, Modifiers::SHIFT);
    settle(r)?;
    need(
        r.app.session.p.blocks[&source] == before,
        "One of the edits changed the source",
    )
}
pub(super) fn arrange(name: &str, folder: Option<&Path>) -> Result<(Rig, [Id; 5], String)> {
    let mut r = Rig::new(1320., 810.);
    settle(&mut r)?;
    need(
        r.app.session.p.blocks.is_empty() && r.app.session.p.tracks.is_empty(),
        "The session did not start empty",
    )?;
    r.app.session.apply(Command::Name(name.into()))?;
    let mut data = comp_gate::line(SOURCE_RATE, false);
    data.truncate(198450);
    let hash = Asset::mono(data.clone(), SOURCE_RATE)?.hash()?;
    let a = comp_gate::record(&mut r, &data, SOURCE_RATE, true)?;
    let p = &r.app.session.p;
    let track = p.owner(a).ok_or("No voice track")?.id;
    let mut block = p.blocks[&p.clip(a).ok_or("No guide")?.block].clone();
    block.name = "First line".into();
    r.app.session.apply(Command::Edit(block))?;
    r.app.session.apply(Command::TrackName {
        track,
        name: "Voice".into(),
    })?;
    settle(&mut r)?;
    for (beat, speed) in [(4., "120"), (8., "96"), (12., "120")] {
        tempo(&mut r, beat, speed)?;
    }
    need(
        r.app.session.p.tempos.len() == 4,
        "Expected four tempo points",
    )?;
    r.press(&format!("clip-{a}"))?;
    press(&mut r, "Linked Copy", true)?;
    let b = selected(&r)?;
    let [first, middle, last] = backing(&mut r, a)?;
    phrasing(&mut r, folder, a, b)?;
    Ok((r, [a, b, first, middle, last], hash))
}
pub(super) fn verify_song(p: &Project, ids: [Id; 5], hash: &str) -> Result<()> {
    let [a, b, k, m, n] = ids.map(|id| p.clip(id).ok_or("Lost a clip after reopen"));
    let (a, b, k, m, n) = (a?, b?, k?, m?, n?);
    need(
        p.tracks.len() == 3
            && p.song_frames() == FRAMES as u64
            && p.tempos
                .iter()
                .map(|t| p.frame(t.at))
                .eq([0, 120000, 216000, 336000]),
        "Song length, tracks or tempo changed",
    )?;
    need(
        a.block == b.block
            && p.blocks[&a.block].source() == Some(hash)
            && p.media.len() == 1
            && p.media[hash].hash()? == hash
            && p.media[hash].frames == 198450,
        "The immutable recording was replaced",
    )?;
    need(
        (p.start(a), a.offset, a.span, a.fade_in, a.fade_out)
            == (30000, 30000, Some(162000), 15000, 12000)
            && (p.start(b), b.offset, b.span, b.fade_in, b.fade_out)
                == (216000, 0, None, 15000, 24000),
        &format!("The linked lines lost their edits {a:?} {b:?}"),
    )?;
    need(
        k.block == m.block
            && m.block == n.block
            && [k, m, n].map(|c| p.start(c)) == [120000, 216000, 336000]
            && [k, m, n].map(|c| (c.fade_in, c.fade_out)) == [(48000, 0), (0, 0), (0, 24000)],
        "The outer drum fades must be independent",
    )
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let (built, ids, hash) = arrange(NAME, Some(folder))?;
    let file = folder.join(format!("{NAME}.nest"));
    storage::save(&built.app.session.p, &file)?;
    drop(built);
    let bytes = fs::read(&file).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN02"),
        "Clip handles changed the project format",
    )?;
    let mut r = Rig::new(1320., 800.);
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    verify_song(&p, ids, &hash)?;
    seek(&mut r, 3.)?;
    press(&mut r, "fit", false)?;
    r.press(&format!("clip-{}", ids[0]))?;
    settle(&mut r)?;
    need(
        !r.app.notice().contains(['\\', '/']),
        "Keep file paths outside the arrangement",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[1])))?;
    r.screen = Rect::from_min_size(Pos2::ZERO, vec2(980., 640.));
    settle(&mut r)?;
    press(&mut r, "fit", false)?;
    key(&mut r, Key::K, Modifiers::COMMAND);
    r.frame(vec![Event::Text("fade".into())]);
    for _ in 0..15 {
        r.frame(vec![]);
    }
    r.hit("find-fade-in")?;
    r.hit("find-fade-out")?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[2])))?;
    key(&mut r, Key::Escape, Modifiers::NONE);
    settle(&mut r)?;
    let monitor = device::rehearse(&p, RATE, 181)?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    for (key, out) in [
        ("float", "Mix.wav"),
        ("wav", "Delivery.wav"),
        ("flac", "Delivery.flac"),
        ("blocks", "Groups"),
        ("parts", "Parts"),
        ("stems", "Stems"),
    ] {
        press(&mut r, &format!("export-{key}"), false)?;
        deliver(&mut r, folder, out)?;
    }
    let groups = manifest(&folder.join("Groups"))?;
    let parts = manifest(&folder.join("Parts"))?;
    let stems = manifest(&folder.join("Stems"))?;
    let files = groups["files"].as_array().ok_or("Missing group prints")?;
    need(
        files.len() == 6
            && parts["files"].as_array().is_some_and(|v| v.len() == 12)
            && stems["files"].as_array().is_some_and(|v| v.len() == 4),
        "Missing stems or reusable blocks",
    )?;
    for (i, start, len) in [
        (0, 30000, 162000),
        (1, 216000, 216000),
        (2, 120000, 96000),
        (3, 216000, 120000),
        (4, 336000, 96000),
    ] {
        let v = files
            .iter()
            .find(|v| v["placements"][0] == ids[i])
            .ok_or("Missing a printed placement")?;
        need(
            v["start_frame"] == start && v["frames"] == len,
            &format!("Wrong bounds on print {i}"),
        )?;
    }
    let master = wave(&folder.join("Mix.wav"))?;
    let error = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    let peak = master.iter().fold(0f32, |a, b| a.max(b.abs()));
    need(
        monitor.len() == FRAMES
            && master == monitor.as_flattened()
            && error < 2e-6
            && peak > 0.04
            && peak < 0.89
            && master[..60000].iter().all(|&v| v == 0.)
            && bytes == fs::read(file).map_err(err)?
            && !r.app.session.dirty()
            && !r.app.active(),
        "Unexpected onset, level, stem sum, playback or session change",
    )?;
    Ok(
        json!({"version":2,"frames":monitor.len(),"rate":RATE,"source_rate":SOURCE_RATE,"dry_sha256":hash,"tempo_frames":[0,120000,216000,336000],"voice_starts":[30000,216000],"voice_lengths":[162000,216000],"fades":[[15000,12000],[15000,24000],[48000,0],[0,0],[0,24000]],"notes":8,"groups":6,"parts":12,"stems":4,"peak":peak,"stem_error":error,"monitor_matches":true,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trim_one_line_and_build_a_second_section_without_replacing_the_take() {
        let dir = crate::scratch::dir("window-seat");
        let report = verify(&dir.join("Edges")).unwrap();
        assert_eq!(report["voice_starts"], json!([30000, 216000]));
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for view in VIEWS {
                let name = format!("{view}.png");
                fs::copy(dir.join("Edges").join(&name), Path::new(&path).join(&name)).unwrap();
            }
            fs::write(
                Path::new(&path).join("trim-check.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }
}
