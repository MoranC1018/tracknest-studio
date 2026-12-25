//! Draw on the real grid and follow both forms of copy into distinct drum files.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::{
    beats::{Grid, SOUNDS},
    commands::Command,
};
use eframe::egui::Key;
use serde_json::{json, Value};

const NAME: &str = "Switchback";
const VIEWS: [&str; 3] = ["Draw a beat", "Linked bars and fill", "Drum MIDI"];
fn screenshot(r: &mut Rig, folder: &Path, index: usize) -> Result<()> {
    r.frame(vec![Event::PointerGone]);
    for _ in 0..10 {
        r.frame(vec![]);
    }
    need(
        !r.app.notice().contains(['\\', '/']),
        "Path in the status bar",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[index])))
}
fn selected(r: &Rig) -> Result<Id> {
    r.app
        .selected()
        .first()
        .copied()
        .ok_or("Select a placement".into())
}
fn step(r: &mut Rig, row: u8, step: u8) -> Result<()> {
    press(r, &format!("step-{row}-{step}"), true)
}
fn nested(r: &mut Rig, clip: Id) -> Result<()> {
    let g = r.app.session.p.clip(clip).ok_or("Missing placement")?.block;
    r.double(&format!("clip-{clip}"))?;
    settle(r)?;
    need(
        r.app.scope() == g,
        "Opening a beat must show the tracks first",
    )?;
    press(r, "beat-grid", false)?;
    need(
        r.app.focus() == g && r.hit("put").is_err(),
        "Cannot place the beat inside itself",
    )
}
fn close(r: &mut Rig) -> Result<()> {
    press(r, "beat-arrange", false)?;
    press(r, "back", false)?;
    need(r.app.scope() == 0, "The drum editor lost the song")
}
fn pattern(p: &Project, clip: Id) -> Result<Grid> {
    Grid::read(p, p.clip(clip).ok_or("Missing bar")?.block)
}
fn changed(p: &Project, ids: [Id; 3], value: bool) -> Result<()> {
    let [a, b, c] = ids.map(|id| pattern(p, id));
    let (a, b, c) = (a?, b?, c?);
    need(
        a.group == b.group
            && a.group != c.group
            && a.note(0, 3).is_some() == value
            && a.note(0, 3) == b.note(0, 3)
            && c.note(0, 3).is_none()
            && c.note(6, 15).is_some()
            && a.note(6, 15).is_none(),
        "A linked kick or independent fill changed in the wrong bar",
    )?;
    for i in [0, 2, 4, 5] {
        let linked = a.rows[i].as_ref().ok_or("Missing original drum part")?;
        let fill = c.rows[i].as_ref().ok_or("Missing independent drum part")?;
        need(
            linked.block != fill.block
                && linked.track != fill.track
                && !linked
                    .hits
                    .values()
                    .any(|x| fill.hits.values().any(|y| x.id == y.id)),
            "Deep Copy shared an editable part or note",
        )?;
    }
    Ok(())
}
fn build(folder: &Path) -> Result<[Id; 3]> {
    let mut r = Rig::new(980., 640.);
    settle(&mut r)?;
    need(
        r.app.page == Page::Arrange && r.app.session.p.blocks.is_empty(),
        "Expected a blank arrangement",
    )?;
    r.app.session.apply(Command::Name(NAME.into()))?;
    press(&mut r, "blank-beat", true)?;
    let g = r.app.focus();
    type_in(&mut r, "beat-name", "Pocket")?;
    for at in [0, 6, 8, 14] {
        step(&mut r, 0, at)?;
    }
    for at in [4, 12] {
        step(&mut r, 2, at)?;
    }
    for at in [3, 7, 11, 15] {
        step(&mut r, 5, at)?;
    }
    type_in(&mut r, "beat-brush", "64")?;
    let start = r.hit("step-4-0")?.center();
    let end = r.hit("step-4-15")?.center();
    let rev = r.app.session.rev;
    r.drag(start, end);
    settle(&mut r)?;
    let kit = Grid::read(&r.app.session.p, g)?;
    need(
        r.app.session.rev == rev + 1
            && kit.hits() == 26
            && kit.note(4, 15).is_some_and(|n| n.velocity == 64. / 127.),
        "The hi-hat stroke skipped cells or ignored velocity",
    )?;
    for i in [0, 4, 8, 12] {
        let pos = r.hit(&format!("step-4-{i}"))?.center();
        r.wheel(pos, 1.);
    }
    press(&mut r, "beat-swing-60", false)?;
    press(&mut r, "beat-swing-apply", true)?;
    need(
        Grid::read(&r.app.session.p, g)?.swing() == Some(60),
        "The offbeats did not move",
    )?;
    press(&mut r, "beat-hear", false)?;
    let preview = r.app.silent_preview.take().ok_or("No beat preview")?;
    need(
        preview.song_frames() == 120000
            && preview.tracks[0].clips[0].block == g
            && r.app.session.p.tracks.is_empty(),
        "Preview altered the arrangement",
    )?;
    press(&mut r, "beat-arrange", false)?;
    let from = r.hit(&format!("bin-{g}"))?.center();
    let dest = r.hit("drop-0")?.left_center() + vec2(3., 0.);
    r.drag(from, dest);
    settle(&mut r)?;
    let a = selected(&r)?;
    press(&mut r, "Linked Copy", true)?;
    let b = selected(&r)?;
    key(&mut r, Key::End, Modifiers::NONE);
    need(r.app.cursor() == 2 * BAR, "Wrong end of two linked bars")?;
    find_gate::action(&mut r, "tempo", "tempo")?;
    key(&mut r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("120".into())]);
    key(&mut r, Key::Enter, Modifiers::NONE);
    settle(&mut r)?;
    press(&mut r, "Linked Copy", true)?;
    let old = selected(&r)?;
    key(&mut r, Key::K, Modifiers::COMMAND);
    r.frame(vec![Event::Text("make unique".into())]);
    settle(&mut r)?;
    r.hit("find-highlight-deep")?;
    key(&mut r, Key::Enter, Modifiers::SHIFT);
    settle(&mut r)?;
    let c = selected(&r)?;
    need(
        c != old && r.app.session.p.clip(old).is_none(),
        "The third placement was not replaced by Deep Copy",
    )?;
    press(&mut r, "fit", false)?;
    nested(&mut r, c)?;
    type_in(&mut r, "beat-name", "Fill")?;
    for at in [8, 10, 12, 14, 15] {
        step(&mut r, 6, at)?;
    }
    step(&mut r, 3, 12)?;
    step(&mut r, 2, 15)?;
    close(&mut r)?;
    let ids = [a, b, c];
    changed(&r.app.session.p, ids, false)?;
    let frozen = pattern(&r.app.session.p, c)?.rows[0]
        .as_ref()
        .ok_or("No kick in fill")?
        .block;
    let before = r.app.session.p.blocks[&frozen].clone();
    nested(&mut r, b)?;
    type_in(&mut r, "beat-brush", "112")?;
    step(&mut r, 0, 3)?;
    changed(&r.app.session.p, ids, true)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    changed(&r.app.session.p, ids, false)?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    settle(&mut r)?;
    changed(&r.app.session.p, ids, true)?;
    need(
        r.app.session.p.blocks[&frozen] == before,
        "The independent kick was changed",
    )?;
    let kit = pattern(&r.app.session.p, b)?;
    let note = kit.note(0, 3).ok_or("No swing on linked bar")?;
    need(
        (note.at, note.velocity) == (768, 112. / 127.),
        "The new kick lost its swing or velocity",
    )?;
    screenshot(&mut r, folder, 0)?;
    close(&mut r)?;
    storage::save(&r.app.session.p, &folder.join(format!("{NAME}.nest")))?;
    Ok(ids)
}
pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let ids = build(folder)?;
    let file = folder.join(format!("{NAME}.nest"));
    let bytes = fs::read(&file).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN02"),
        "Beats must remain normal nested patterns",
    )?;
    let mut r = Rig::new(1290., 740.);
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    changed(&p, ids, true)?;
    let [a, b, c] = ids.map(|id| p.clip(id).map(|c| p.start(c)).ok_or("Missing drum bar"));
    let (a, b, c) = (a?, b?, c?);
    need(
        [a, b, c] == [0, 120000, 240000]
            && p.song_frames() == 336000
            && p.tracks.len() == 2
            && p.tempos.len() == 2
            && p.tempos[1]
                == Tempo {
                    at: 2 * BAR,
                    bpm: 120000,
                },
        "The independent ending moved or the tempo changed",
    )?;
    press(&mut r, "fit", false)?;
    r.press(&format!("clip-{}", ids[1]))?;
    settle(&mut r)?;
    screenshot(&mut r, folder, 1)?;
    let monitor = device::rehearse(&p, RATE, 171)?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    // Show the settings before the first operation reports its private output path.
    press(&mut r, "export-midi", false)?;
    r.hit("midi-percussion")?;
    screenshot(&mut r, folder, 2)?;
    for (key, out) in [
        ("float", "Mix.wav"),
        ("wav", "Delivery.wav"),
        ("flac", "Delivery.flac"),
        ("blocks", "Groups"),
        ("parts", "Parts"),
        ("stems", "Stems"),
        ("midi", "Kit.mid"),
    ] {
        press(&mut r, &format!("export-{key}"), false)?;
        deliver(&mut r, folder, out)?;
    }
    press(&mut r, "midi-percussion", false)?;
    deliver(&mut r, folder, "Pitches.mid")?;
    press(&mut r, "export-blocks", false)?;
    press(&mut r, "export-tail", false)?;
    deliver(&mut r, folder, "Ringing")?;
    let ringing = manifest(&folder.join("Ringing"))?;
    need(
        ringing["tail_frames"] == 96000
            && ringing["files"]
                .as_array()
                .is_some_and(|rows| rows.len() == 3),
        "Check both the trimmed beats and their natural releases",
    )?;
    let groups = manifest(&folder.join("Groups"))?;
    let parts = manifest(&folder.join("Parts"))?;
    let stems = manifest(&folder.join("Stems"))?;
    let files = parts["files"].as_array().ok_or("Missing drum files")?;
    need(
        groups["files"]
            .as_array()
            .is_some_and(|items| items.len() == 3)
            && files.len() == 14
            && stems["files"].as_array().is_some_and(|s| s.len() == 3),
        "Expected three beat placements, fourteen parts and two stems plus the return",
    )?;
    let mut early = vec![];
    let mut split = vec![];
    let high = |v: &[f32]| v.iter().fold(0f32, |a, n| a.max(n.abs()));
    for (i, id) in ids.into_iter().enumerate() {
        let start = [a, b, c][i];
        let kit = pattern(&p, id)?;
        let mut read = |sound: usize| -> Result<Vec<f32>> {
            let row = kit.rows[sound].as_ref().ok_or("Missing drum row")?;
            let mut matches = files
                .iter()
                .filter(|v| v["placements"][0] == id && v["definition"] == row.block);
            let v = matches
                .next()
                .ok_or("The export combined separate drum parts")?;
            let filename = v["file"].as_str().ok_or("Check the drum filename")?;
            let frames = if i == 2 { 96000 } else { 120000 };
            need(
                matches.next().is_none()
                    && v["start_frame"] == start
                    && v["tracks"][1] == row.track
                    && v["name"] == SOUNDS[sound].name()
                    && v["frames"] == frames,
                "The exported drum lost its row or its placement",
            )?;
            let raw = wave(&folder.join("Parts").join(filename))?;
            need(
                raw.len() == 2 * frames && high(&raw) > 0.025,
                "An exported drum is silent or the wrong length",
            )?;
            split.push(json!({"clip":id,"definition":row.block,"name":SOUNDS[sound].name(),"file":filename,"start":start}));
            Ok(raw)
        };
        let kick = read(0)?;
        let snare = read(2)?;
        let beat = if i == 2 { 24000 } else { 30000 };
        let cue = beat * 4 / 5;
        let fresh = high(&kick[2 * cue..2 * (cue + 1024)]);
        let onset = high(&snare[2 * beat..2 * (beat + 1024)]);
        need(
            high(&kick[..2048]) > 0.025
                && high(&snare[..2 * beat]) == 0.
                && onset > 0.025
                && kick != snare,
            "Kick and snare files do not contain distinct drum hits",
        )?;
        need(
            if i == 2 { fresh < 0.001 } else { fresh > 0.025 },
            "The changed kick was missing or leaked into the fill",
        )?;
        early.push(fresh);
    }
    let master = wave(&folder.join("Mix.wav"))?;
    let err_stems = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    let mapped = formats::read_midi(&folder.join("Kit.mid"))?;
    let literal = formats::read_midi(&folder.join("Pitches.mid"))?;
    let events = |p: &Project| {
        p.blocks
            .values()
            .map(|b| b.notes_ref().len())
            .sum::<usize>()
    };
    let kits = mapped
        .blocks
        .values()
        .filter(|b| matches!(b.kind, Kind::Group { .. }))
        .count();
    need(
        kits == 2
            && mapped.tempos == p.tempos
            && events(&mapped) == 87
            && events(&literal) == 87
            && literal
                .blocks
                .values()
                .all(|b| matches!(b.kind, Kind::Notes { .. })),
        "The two MIDI settings lost notes or wrote unexpected channels",
    )?;
    need(
        monitor.len() == 336000
            && master == monitor.as_flattened()
            && err_stems < 2e-6
            && high(&master) > 0.03
            && high(&master) < 0.89
            && bytes == fs::read(file).map_err(err)?
            && !r.app.session.dirty()
            && !r.app.active(),
        "Reopened song, master or session bytes changed",
    )?;
    Ok(
        json!({"version":2,"frames":monitor.len(),"rate":RATE,"starts":[a,b,c],
            "groups":3,"with_tails":3,"parts":files.len(),"stems":3,"swing":60,"midi_notes":events(&mapped),"midi_kits":kits,
            "tempo":[96,120],"linked":2,"independent":1,"kick_peaks":early,"separate_drums":split,
            "peak":high(&master),"stem_error":err_stems,"monitor_matches":true,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_the_beat_make_a_fill_and_verify_real_parts() {
        let dir = crate::scratch::dir("beat-song");
        let report = verify(&dir.join("Kit")).unwrap();
        assert_eq!(report["starts"], json!([0, 120000, 240000]));
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for view in VIEWS {
                let name = format!("{view}.png");
                fs::copy(dir.join("Kit").join(&name), Path::new(&path).join(&name)).unwrap();
            }
            fs::write(
                Path::new(&path).join("grid-check.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }
}
