//! Resume the same two dry performances in another window, try a new join
//! and take a copy through the actual project reader and export actions.
use super::comp_gate::{add_backing, key, line, record, type_in};
use super::excerpt_gate::deliver;
use super::*;
use crate::{commands::Command, comp::Comp};
use eframe::egui::Key;
use serde_json::{json, Value};

fn heading(r: &mut Rig, name: &str, update: bool) -> Result<()> {
    press(r, "comp-keep", false)?;
    r.press("draft-title")?;
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(name.into())]);
    settle(r)?;
    press(r, if update { "draft-update" } else { "draft-add" }, true)
}

fn choose(r: &mut Rig, main: Id, alt: Id, lo: u64, hi: u64) -> Result<()> {
    let lane = r.hit(&format!("take-lane-{alt}"))?;
    let at = |f| lane.left_center() + vec2(lane.width() * f as f32 / 384000., 0.);
    r.drag(at(lo), at(hi));
    type_in(r, "comp-from", &lo.to_string())?;
    type_in(r, "comp-to", &hi.to_string())?;
    press(r, "comp-apply", false)?;
    need(
        !r.app.session.p.clip(main).unwrap().mute,
        "Choosing muted the guide",
    )
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut r = Rig::new(980., 640.);
    settle(&mut r)?;
    need(
        r.app.session.p.tracks.is_empty() && r.app.session.p.media.is_empty(),
        "Expected blank draft study",
    )?;
    r.app
        .session
        .apply(Command::Name("Morning Signal".into()))?;
    r.app.session.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    let a = line(RATE, false);
    let b = line(44100, true);
    let main = record(&mut r, &a, RATE, true)?;
    let alt = record(&mut r, &b, 44100, false)?;
    add_backing(&mut r.app.session)?;
    settle(&mut r)?;
    let before = r.app.session.p.tracks.clone();
    r.press(&format!("clip-{main}"))?;
    let pos = r.hit(&format!("clip-{alt}"))?.center();
    for pressed in [true, false] {
        r.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::SHIFT,
            },
        ]);
    }
    settle(&mut r)?;
    need(r.app.selected() == [main, alt], "Select two takes in order")?;
    press(&mut r, "comp-open", false)?;
    press(&mut r, "comp-frames", false)?;
    choose(&mut r, main, alt, 48000, 144000)?;
    press(&mut r, "comp-linked", false)?;
    press(&mut r, "comp-hard", false)?;
    press(&mut r, "comp-keep", false)?;
    r.press("draft-title")?;
    key(&mut r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("First answer".into())]);
    settle(&mut r)?;
    r.screenshot(&folder.join("Keep a vocal draft.png"))?;
    press(&mut r, "draft-add", true)?;
    let first = r
        .app
        .session
        .p
        .comp_drafts()
        .first()
        .ok_or("No vocal draft")?
        .id;
    let mut rough = Comp::new(vec![main, alt]);
    rough.deep = false;
    rough.fade = 0;
    rough.choose(alt, 48000, 144000)?;
    need(
        r.app.session.p.resume_comp(first)? == rough && r.app.session.p.tracks == before,
        "A kept choice changed the music",
    )?;
    let early = folder.join("One phrase.nest");
    storage::save(&r.app.session.p, &early)?;
    let bytes = fs::read(&early).map_err(err)?;
    need(&bytes[..8] == b"TRACKN13", "Check the draft file version")?;
    let mut r = Rig::new(1280., 768.);
    r.app.launch_file(early.clone());
    settle(&mut r)?;
    press(&mut r, "comp-drafts", false)?;
    press(&mut r, &format!("draft-resume-{first}"), false)?;
    press(&mut r, "comp-frames", false)?;
    choose(&mut r, main, alt, 240000, 336000)?;
    press(&mut r, "comp-deep", false)?;
    press(&mut r, "comp-20", false)?;
    heading(&mut r, "Last chorus", false)?;
    let second = r
        .app
        .session
        .p
        .comp_drafts()
        .get(1)
        .ok_or("Missing second vocal draft")?
        .id;
    press(&mut r, "comp-drafts", false)?;
    press(&mut r, &format!("draft-resume-{second}"), false)?;
    press(&mut r, "comp-5", false)?;
    heading(&mut r, "Two answers", true)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app.session.p.resume_comp(second)?.fade == 960,
        "Undo changed the other version",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    let mut chosen = rough.clone();
    chosen.deep = true;
    chosen.fade = 240;
    chosen.choose(alt, 240000, 336000)?;
    need(
        r.app.session.p.tracks == before && r.app.session.p.resume_comp(second)? == chosen,
        "Redo failed to restore the updated choices",
    )?;
    let two = folder.join("Both versions.nest");
    storage::save(&r.app.session.p, &two)?;
    let mut r = Rig::new(980., 640.);
    r.app.launch_file(two.clone());
    settle(&mut r)?;
    press(&mut r, "comp-drafts", false)?;
    r.screenshot(&folder.join("Choose a version.png"))?;
    press(&mut r, &format!("draft-resume-{second}"), false)?;
    press(&mut r, "comp-backing", false)?;
    press(&mut r, "comp-hear-result", false)?;
    r.screenshot(&folder.join("Resume the vocal.png"))?;
    press(&mut r, "comp-commit", true)?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app.session.p.tracks == before && r.app.session.p.resume_comp(second)? == chosen,
        "Undo must keep both choices",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    let final_file = folder.join("Morning Signal drafts.nest");
    storage::save(&r.app.session.p, &final_file)?;
    let p = storage::open(&final_file)?;
    need(
        p.comp_drafts().len() == 2
            && p.resume_comp(first)? == rough
            && p.resume_comp(second)? == chosen
            && p.tracks.len() == 5
            && p.tracks[4].clips.len() == 5
            && p.media.len() == 2
            && p.clip(main).unwrap().mute
            && p.clip(alt).unwrap().mute
            && fs::read(early).map_err(err)? == bytes,
        "Finished comp lost choices or changed the earlier file",
    )?;
    let mut original = p.tracks[4]
        .clips
        .iter()
        .map(|c| c.block)
        .collect::<Vec<_>>();
    original.sort();
    original.dedup();
    need(
        original.len() == 2
            && original
                .iter()
                .all(|b| *b != p.clip(main).unwrap().block && *b != p.clip(alt).unwrap().block),
        "Deep Copy leaked into a dry take",
    )?;

    let saved = fs::read(&final_file).map_err(err)?;
    let mut r = Rig::new(1280., 768.);
    r.app.launch_file(final_file.clone());
    settle(&mut r)?;
    need(
        r.app.session.p.tracks == p.tracks && r.app.session.p.resume_comp(second)? == chosen,
        "Opening the revised song changed a clip",
    )?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    for (action, file) in [
        ("export-wav", "Delivery.wav"),
        ("export-flac", "Delivery.flac"),
        ("export-stems", "Stems"),
        ("export-blocks", "Blocks"),
    ] {
        press(&mut r, action, false)?;
        deliver(&mut r, folder, file)?;
    }
    let track = &p.tracks[4];
    let (error, sum) = super::comp_gate::check_exports(&p, folder, &a, &b)?;
    need(
        sum < 1e-6 && fs::read(final_file).map_err(err)? == saved,
        "The saved result or the aligned mix changed",
    )?;
    Ok(
        json!({"drafts":[first,second],"takes":[main,alt],"track":track.id,"version":13,"hardware":false,"frames":384000,"tempo":[96,120],"fade":240,"sample_error":error,"stem_error":sum,"dry":p.media.keys().collect::<Vec<_>>()}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_resume_fork_and_render_two_voices_with_aligned_reusable_parts() {
        let root = crate::scratch::dir("vocal-drafts");
        let folder = root.join("Drafts");
        let info = verify(&folder).unwrap_or_else(|e| panic!("{} {e}", folder.display()));
        assert_eq!(info["version"], 13);
        assert_eq!(info["hardware"], false);
        assert_eq!(info["drafts"].as_array().unwrap().len(), 2);
        for name in ["Keep a vocal draft", "Choose a version", "Resume the vocal"] {
            let png = format!("{name}.png");
            assert!(folder.join(&png).is_file());
            if let Some(out) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
                let target = std::path::PathBuf::from(out).join(&png);
                assert!(!target.exists());
                fs::copy(folder.join(png), target).unwrap();
            }
        }
    }
}
