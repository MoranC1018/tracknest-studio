//! Find from a blank song to three variations of the opening phrase of
//! Ode to Joy. The guide is synthesized locally. No device is requested.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::commands::Command;
use eframe::egui::Key;
use serde_json::{json, Value};
const VIEWS: [&str; 3] = ["Find from blank", "Choose a copy", "Find an export"];
const TITLE: &str = "Opening phrase";

fn search(r: &mut Rig, query: &str, task: &str) -> Result<()> {
    key(r, Key::K, Modifiers::COMMAND);
    r.hit("find-focused")?;
    r.frame(vec![Event::Text(query.into())]);
    settle(r)?;
    r.hit(&format!("find-{task}"))
        .map_err(|_| format!("Missing search result for {query} on {:?}", r.app.page))?;
    Ok(())
}
pub(super) fn action(r: &mut Rig, query: &str, task: &str) -> Result<()> {
    search(r, query, task)?;
    r.hit(&format!("find-highlight-{task}"))
        .map_err(|_| format!("Unexpected first result for {query}"))?;
    choose(r, false)
}
fn choose(r: &mut Rig, shift: bool) -> Result<()> {
    key(
        r,
        Key::Enter,
        if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        },
    );
    settle(r)?;
    need(
        r.hit("find-input").is_err(),
        "Search did not close after Enter",
    )
}
fn capture(r: &mut Rig, folder: &Path, name: &str) -> Result<()> {
    for _ in 0..16 {
        r.frame(vec![]);
    }
    let rect = r.hit("find-panel")?;
    need(
        r.screen.contains_rect(rect),
        "Command choices outside the screen",
    )?;
    r.screenshot(&folder.join(format!("{name}.png")))
}
fn group_take(p: &Project, group: Id) -> Result<Id> {
    let tracks = p.tracks_in(group).ok_or("Missing group")?;
    need(tracks.len() == 2, "Expected two group parts")?;
    tracks
        .iter()
        .flat_map(|t| t.clips.iter())
        .find(|c| p.blocks[&c.block].is_audio())
        .map(|c| c.block)
        .ok_or("Missing group audio".into())
}
fn gain(p: &Project, id: Id) -> Result<f32> {
    Ok(p.blocks[&id]
        .route()
        .ok_or("Missing input controls")?
        .inputs[0]
        .db)
}
fn first(r: &Rig) -> Result<Id> {
    r.app
        .selected()
        .first()
        .copied()
        .ok_or("No placement selected".into())
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut r = Rig::new(980., 640.);
    settle(&mut r)?;
    need(
        !r.app.session.dirty()
            && r.app.session.p.tracks.is_empty()
            && r.app.session.p.blocks.is_empty(),
        "Expected a blank song",
    )?;
    r.press("find-open")?;
    settle(&mut r)?;
    capture(&mut r, folder, VIEWS[0])?;
    r.frame(vec![Event::Text("record a vocal".into())]);
    r.hit("find-highlight-vocal")?;
    choose(&mut r, false)?;
    r.hit("record-confirm")?;
    need(!r.app.session.dirty(), "Input preparation made an edit")?;
    r.app.session.apply(Command::Name(TITLE.into()))?;
    let dry = fixture::take()?.mono_region(0, 120_000)?;
    let hash = Asset::mono(dry.clone(), RATE)?.hash()?;
    r.app.inject_dry_fixture(&dry)?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.hit("simulated-input")?;
    r.press("transport-play")?;
    settle(&mut r)?;
    let take = r.app.focus();
    need(
        r.app.session.p.blocks[&take].source() == Some(hash.as_str()),
        "Changed input",
    )?;
    action(&mut r, "hum to notes", "extract")?;
    let pattern = r.app.focus();
    let pitches = r.app.session.p.blocks[&pattern]
        .notes_ref()
        .iter()
        .map(|n| n.key)
        .collect::<Vec<_>>();
    need(
        pitches == [64, 64, 65, 67],
        "Opening phrase transcription changed",
    )?;
    action(&mut r, "show timeline", "arrange")?;
    for id in [take, pattern] {
        let from = r.hit(&format!("bin-{id}"))?.center();
        let lane = r.hit("drop-0")?;
        r.drag(from, lane.left_center() + vec2(3., 0.));
        settle(&mut r)?;
    }
    key(&mut r, Key::A, Modifiers::COMMAND);
    need(r.app.selected().len() == 2, "Expected a take and pattern")?;
    action(&mut r, "group placements", "group")?;
    let a = first(&r)?;
    let shared = r.app.focus();
    need(
        group_take(&r.app.session.p, shared)? == take,
        "Group lost the guide",
    )?;
    search(&mut r, "copy", "linked")?;
    r.hit("find-deep")?;
    capture(&mut r, folder, VIEWS[1])?;
    choose(&mut r, false)?;
    let b = first(&r)?;
    key(&mut r, Key::End, Modifiers::NONE);
    need(
        r.app.cursor() == 2 * BAR,
        "Expected the end of the second phrase",
    )?;
    action(&mut r, "tempo", "tempo")?;
    r.hit("tempo-focused")?;
    key(&mut r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("80".into())]);
    need(
        r.app.session.p.tempos.len() == 1,
        "An incomplete tempo edit changed the song",
    )?;
    key(&mut r, Key::Enter, Modifiers::NONE);
    need(
        r.app.session.p.tempos.get(1)
            == Some(&Tempo {
                at: 2 * BAR,
                bpm: 80_000,
            }),
        "Entering the new tempo failed",
    )?;
    action(&mut r, "linked copy", "linked")?;
    let c = first(&r)?;
    need(
        r.app.session.p.uses(shared) == 3,
        "Linked placement has wrong identity",
    )?;
    action(&mut r, "open group", "edit")?;
    need(r.app.scope() == shared, "Group did not open")?;
    r.press(&format!("bin-{take}"))?;
    action(&mut r, "edit range", "range")?;
    type_in(&mut r, "channel-gain-0", "-3")?;
    need(
        gain(&r.app.session.p, take)? == -3.,
        "Shared gain was not applied",
    )?;
    action(&mut r, "back to parent", "back")?;
    need(first(&r)? == c, "Group lost the placement")?;
    search(&mut r, "make unique", "deep")?;
    choose(&mut r, true)?;
    let independent = r.app.focus();
    let ending = first(&r)?;
    need(
        independent != shared && r.app.session.p.clip(c).is_none(),
        "Last placement was not replaced",
    )?;
    let last = group_take(&r.app.session.p, independent)?;
    need(
        last != take && gain(&r.app.session.p, last)? == -3.,
        "Deep copy did not inherit independent content",
    )?;
    action(&mut r, "edit block", "edit")?;
    r.press(&format!("bin-{last}"))?;
    action(&mut r, "trim recording", "trim")?;
    type_in(&mut r, "channel-gain-0", "-9")?;
    need(
        gain(&r.app.session.p, last)? == -9. && gain(&r.app.session.p, take)? == -3.,
        "Independent edit leaked",
    )?;
    action(&mut r, "undo", "undo")?;
    need(
        gain(&r.app.session.p, last)? == -3.,
        "Undo lost the inherited level",
    )?;
    action(&mut r, "redo", "redo")?;
    action(&mut r, "back to parent", "back")?;
    let file = folder.join(format!("{TITLE}.nest"));
    storage::save(&r.app.session.p, &file)?;
    let before = fs::read(&file).map_err(err)?;
    let mut r = Rig::new(1250., 740.);
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    let p = r.app.session.p.clone();
    let starts = [a, b, ending]
        .into_iter()
        .map(|id| p.clip(id).map(|x| p.start(x)).ok_or("Missing section"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    need(
        p.uses(shared) == 2
            && p.uses(independent) == 1
            && starts == [0, 120000, 240000]
            && p.song_frames() == 384000,
        "Timing or copy links changed after reopening",
    )?;
    need(
        group_take(&p, shared)? == take
            && group_take(&p, independent)? == last
            && gain(&p, last)? == -9.
            && gain(&p, take)? == -3.,
        "Reopened edits changed",
    )?;
    need(
        p.media.len() == 1
            && p.media.get(&hash).ok_or("Lost take")?.hash()? == hash
            && p.blocks[&last].source() == Some(&hash),
        "Dry recording changed after reopening",
    )?;
    search(&mut r, "export", "stems")?;
    capture(&mut r, folder, VIEWS[2])?;
    r.press("find-stems")?;
    settle(&mut r)?;
    press(&mut r, "export-tail", false)?;
    deliver(&mut r, folder, "Stems")?;
    let error = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    for (query, task, name) in [
        ("float master", "float", "Mix.wav"),
        ("export blocks", "blocks", "Groups"),
        ("constituent blocks", "parts", "Parts"),
    ] {
        action(&mut r, query, task)?;
        deliver(&mut r, folder, name)?;
    }
    let mix = wave(&folder.join("Mix.wav"))?;
    let heard = device::rehearse(&p, RATE, 127)?;
    need(
        !heard.is_empty() && mix == heard.as_flattened() && mix.iter().any(|s| s.abs() > 0.02),
        "Float master disagreed with playback",
    )?;
    let files = |dir: &str| -> Result<usize> {
        Ok(manifest(&folder.join(dir))?["files"]
            .as_array()
            .ok_or("Expected an audio file list")?
            .len())
    };
    let groups = files("Groups")?;
    let parts = files("Parts")?;
    need(
        groups == 3 && parts == 6 && fs::read(file).map_err(err)? == before,
        "Selected exports or original changed",
    )?;
    Ok(
        json!({"frames":heard.len(),"tempo":[96,80],"pitches":pitches,"starts":starts,"groups":groups,"parts":parts,"shared":p.uses(shared),"independent":p.uses(independent),"dry_unchanged":true,"stem_error":error,"monitor_matches":true,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starting_with_a_guide_can_reach_a_mixed_export_using_find() {
        let temp = crate::scratch::dir("find");
        let folder = temp.join("Workflow");
        let check = verify(&folder).unwrap();
        assert_eq!(check["pitches"], json!([64, 64, 65, 67]));
        assert_eq!(check["starts"], json!([0, 120000, 240000]));
        assert_eq!(check["groups"], 3);
        assert_eq!(check["independent"], 1);
        assert_eq!(check["shared"], 2);
        assert_eq!(check["parts"], 6);
        assert_eq!(check["frames"], 384000);
        assert!(check["stem_error"].as_f64().unwrap() < 0.000002);
        assert_eq!(check["dry_unchanged"], true);
        assert_eq!(check["hardware"], false);
        if let Some(root) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in VIEWS {
                let file = format!("{name}.png");
                fs::copy(
                    folder.join(&file),
                    std::path::PathBuf::from(&root).join(&file),
                )
                .unwrap();
            }
        }
    }
}
