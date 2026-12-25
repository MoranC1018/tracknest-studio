//! Use the same pointer and keyboard controls as a session, with generated takes.
use super::comp_gate::line;
use super::*;
use crate::comp::Comp;
use eframe::egui::Key;

fn idle(r: &mut Rig) {
    for _ in 0..3 {
        r.frame(vec![]);
    }
}
fn setup(w: f32, h: f32) -> (Rig, Comp) {
    let mut r = Rig::new(w, h);
    idle(&mut r);
    let mut ids = vec![];
    r.app
        .session
        .transaction(|p| {
            p.name = "River Walk".into();
            for (i, name) in ["Guide", "Second pass"].iter().enumerate() {
                let t = p.add_track(0, *name)?;
                let b = p.add_audio(*name, Asset::mono(line(RATE, i != 0), RATE)?)?;
                ids.push(p.place(t, b, 0)?);
            }
            Ok(ids[1])
        })
        .unwrap();
    idle(&mut r);
    let mut action = Comp::new(ids);
    action.choose(action.takes[1], 48000, 144000).unwrap();
    (r, action)
}

fn show(r: &mut Rig, a: &Comp) {
    let main = a.takes[0];
    let alt = a.takes[1];
    r.press(&format!("clip-{main}")).unwrap();
    let pos = r.hit(&format!("clip-{alt}")).unwrap().center();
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
    idle(r);
    assert_eq!(r.app.selected(), a.takes);
    r.press("comp-open").unwrap();
    idle(r);
    let buttons = ["comp-cancel", "comp-keep", "comp-commit"];
    for (i, b) in buttons.iter().enumerate() {
        let rect = r.hit(b).unwrap();
        assert!(r.screen.contains_rect(rect), "Off screen {b}");
        for other in &buttons[..i] {
            assert!(
                !rect.intersects(r.hit(other).unwrap()),
                "Overlapping {b} and {other}"
            );
        }
    }
    r.press("comp-frames").unwrap();
    let lane = r.hit(&format!("take-lane-{alt}")).unwrap();
    r.drag(
        lane.left_center() + vec2(lane.width() * 0.15, 0.),
        lane.left_center() + vec2(lane.width() * 0.35, 0.),
    );
    // A completed drag already selects a phrase. A typed boundary is
    // pending until the singer applies it or resets the range.
    let rev = r.app.session.rev;
    type_in(r, "comp-from", "48000").unwrap();
    r.hit("comp-reset").unwrap();
    r.press("comp-keep").unwrap();
    assert!(r.hit("draft-title").is_err());
    assert_eq!(rev, r.app.session.rev);
    type_in(r, "comp-to", "144000").unwrap();
    r.press("comp-apply").unwrap();
    idle(r);
}

fn title(r: &mut Rig, name: &str) {
    r.press("comp-keep").unwrap();
    idle(r);
    r.press("draft-title").unwrap();
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(name.into())]);
    idle(r);
}
fn recall(r: &mut Rig, id: Id) {
    r.press("comp-drafts").unwrap();
    idle(r);
    r.press(&format!("draft-resume-{id}")).unwrap();
    idle(r);
    r.hit("comp-keep").unwrap();
}

#[test]
fn draft_controls_one_song_edit_preserves_linked_and_independent_versions() {
    for (w, h) in [(980., 640.), (1400., 820.)] {
        let (mut r, a) = setup(w, h);
        let before = r.app.session.p.tracks.clone();
        let rev = r.app.session.rev;
        show(&mut r, &a);
        title(&mut r, "Verse");
        r.press("draft-add").unwrap();
        idle(&mut r);
        assert_eq!(r.app.session.rev, rev + 1);
        let id = r.app.session.p.comp_drafts()[0].id;
        assert_eq!(r.app.session.p.resume_comp(id).unwrap(), a);
        assert_eq!(r.app.session.p.tracks, before);
        assert!(!r.app.active());
        recall(&mut r, id);
        r.press("comp-cancel").unwrap();
        idle(&mut r);
        assert!(r.hit("comp-discard").is_err());
        recall(&mut r, id);
        r.press("comp-hard").unwrap();
        r.press("comp-linked").unwrap();
        r.press("comp-mute").unwrap();
        r.press("comp-cancel").unwrap();
        r.press("comp-discard").unwrap();
        idle(&mut r);
        assert_eq!(r.app.session.rev, rev + 1);
        assert_eq!(r.app.session.p.resume_comp(id).unwrap(), a);
        recall(&mut r, id);
        r.press("comp-hard").unwrap();
        r.press("comp-linked").unwrap();
        r.press("comp-mute").unwrap();
        title(&mut r, "Verse");
        r.press("draft-add").unwrap();
        assert_eq!(r.app.session.p.comp_drafts().len(), 1);
        assert!(r.hit("draft-title").is_ok());
        r.press("draft-title").unwrap();
        key(&mut r, Key::A, Modifiers::COMMAND);
        r.frame(vec![Event::Text("Rough version".into())]);
        r.press("draft-add").unwrap();
        idle(&mut r);
        let second = r.app.session.p.comp_drafts()[1].id;
        let mut b = a.clone();
        b.fade = 0;
        b.deep = false;
        b.mute_originals = false;
        assert_eq!(r.app.session.p.resume_comp(second).unwrap(), b);
        assert_eq!(r.app.session.p.resume_comp(id).unwrap(), a);
        recall(&mut r, second);
        r.press("comp-20").unwrap();
        title(&mut r, "Blend");
        r.press("draft-update").unwrap();
        idle(&mut r);
        assert_eq!(r.app.session.p.comp_draft(second).unwrap().name, "Blend");
        assert_eq!(r.app.session.p.resume_comp(second).unwrap().fade, 960);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.resume_comp(second).unwrap(), b);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.resume_comp(second).unwrap().fade, 960);
        assert_eq!(r.app.session.p.tracks, before);
        assert!(r.app.session.dirty());
        assert!(!r.app.active());
    }
}

#[test]
fn draft_controls_search_dismiss_and_clear_only_with_confirmation() {
    use crate::{commands::Command, comp_drafts::Edit};
    for (w, h) in [(980., 640.), (1400., 820.)] {
        let (mut r, a) = setup(w, h);
        let id = r
            .app
            .session
            .apply(Command::CompDraft(Edit::Add {
                name: "Option".into(),
                action: a.clone(),
            }))
            .unwrap();
        idle(&mut r);
        let button = r.hit("comp-drafts").unwrap();
        assert!(r.screen.contains_rect(button));
        key(&mut r, Key::K, Modifiers::COMMAND);
        idle(&mut r);
        r.frame(vec![Event::Text("comp drafts".into())]);
        idle(&mut r);
        r.hit("find-highlight-drafts").unwrap();
        key(&mut r, Key::Enter, Modifiers::NONE);
        idle(&mut r);
        r.press(&format!("draft-resume-{id}")).unwrap();
        idle(&mut r);
        title(&mut r, "Never kept");
        key(&mut r, Key::Escape, Modifiers::NONE);
        idle(&mut r);
        r.hit("comp-keep").unwrap();
        assert!(r.hit("draft-title").is_err());
        assert!(r.hit("comp-discard").is_err());
        key(&mut r, Key::Escape, Modifiers::NONE);
        idle(&mut r);
        assert_eq!(r.app.session.p.comp_draft(id).unwrap().name, "Option");
        r.app
            .session
            .apply(Command::AudioStart {
                clip: a.takes[1],
                frame: 13,
            })
            .unwrap();
        idle(&mut r);
        let before = r.app.session.p.tracks.clone();
        r.press("comp-drafts").unwrap();
        idle(&mut r);
        r.hit(&format!("draft-stale-{id}")).unwrap();
        assert!(r.hit(&format!("draft-resume-{id}")).is_err());
        r.press(&format!("draft-remove-{id}")).unwrap();
        idle(&mut r);
        assert!(r.app.session.p.comp_draft(id).is_some());
        key(&mut r, Key::Escape, Modifiers::NONE);
        idle(&mut r);
        r.press(&format!("draft-remove-{id}")).unwrap();
        idle(&mut r);
        r.press("draft-confirm-remove").unwrap();
        idle(&mut r);
        assert_eq!(r.app.session.p.tracks, before);
        assert!(r.app.session.p.comp_drafts().is_empty());
        assert!(r.hit("comp-drafts").is_err());
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert!(r.app.session.p.resume_comp(id).is_err());
        assert!(r.app.session.p.comp_draft(id).is_some());
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(r.app.session.p.resume_comp(id).unwrap(), a);
    }
}

#[test]
fn draft_controls_pending_choices_never_apply_on_save_or_escape() {
    for (w, h) in [(980., 640.), (1400., 820.)] {
        let (mut r, a) = setup(w, h);
        settle(&mut r).unwrap();
        let dir = crate::scratch::dir("draft-key-save");
        let path = dir.join("River walk.nest");
        storage::save(&r.app.session.p, &path).unwrap();
        let before_bytes = fs::read(&path).unwrap();
        let mut r = Rig::new(w, h);
        r.app.launch_file(path.clone());
        settle(&mut r).unwrap();
        assert_eq!(r.app.saved_path(), Some(path.as_path()));
        r.app
            .session
            .apply(crate::commands::Command::Name("River walk edit".into()))
            .unwrap();
        idle(&mut r);
        show(&mut r, &a);
        title(&mut r, "A");
        let before = r.app.session.rev;
        r.save_known_path_shortcut();
        assert!(!r.file_job_pending());
        settle(&mut r).unwrap();
        r.hit("draft-title").unwrap();
        assert_eq!(r.app.session.rev, before);
        assert!(r.app.session.dirty());
        assert_eq!(fs::read(&path).unwrap(), before_bytes);
        assert!(!storage::backup_path(&path).exists());
        assert!(r.app.session.p.comp_drafts().is_empty());
        key(&mut r, Key::Escape, Modifiers::NONE);
        idle(&mut r);
        r.press("comp-cancel").unwrap();
        idle(&mut r);
        r.press("comp-stay").unwrap();
        idle(&mut r);
        r.press("comp-commit").unwrap();
        idle(&mut r);
        assert!(r.app.session.p.comp_drafts().is_empty());
        assert_eq!(r.app.session.p.tracks.len(), 3);
        assert!(r.app.session.p.tracks[0].clips[0].mute);
        assert_eq!(r.app.session.rev, before + 1);

        // With the editor closed the very same shortcut must save.
        r.save_known_path_shortcut();
        settle(&mut r).unwrap();
        assert!(!r.app.session.dirty(), "{}", r.app.notice());
        let reopened = storage::open(&path).unwrap();
        assert_eq!(reopened.name, "River walk edit");
        assert_eq!(reopened.tracks, r.app.session.p.tracks);
        assert!(reopened.comp_drafts().is_empty());
        assert_eq!(fs::read(storage::backup_path(&path)).unwrap(), before_bytes);
    }
}

#[test]
fn draft_controls_type_over_a_suggestion_and_confirm_a_new_name_with_enter() {
    for (w, h) in [(980., 640.), (1400., 820.)] {
        let (mut r, a) = setup(w, h);
        show(&mut r, &a);
        r.press("comp-keep").unwrap();
        idle(&mut r);
        r.frame(vec![Event::Text("Later chorus".into())]);
        key(&mut r, Key::Enter, Modifiers::NONE);
        idle(&mut r);
        let item = r
            .app
            .session
            .p
            .comp_drafts()
            .first()
            .expect("Enter should keep a new draft");
        assert_eq!(item.name, "Later chorus");
        let id = item.id;
        recall(&mut r, id);
        let rev = r.app.session.rev;
        r.press("comp-20").unwrap();
        r.press("comp-keep").unwrap();
        idle(&mut r);
        r.frame(vec![Event::Text("Other take".into())]);
        key(&mut r, Key::Enter, Modifiers::NONE);
        idle(&mut r);
        // A return in the name field must not replace the saved version.
        assert_eq!(r.app.session.rev, rev);
        assert_eq!(r.app.session.p.comp_draft(id).unwrap().name, "Later chorus");
        r.press("draft-add").unwrap();
        idle(&mut r);
        assert_eq!(r.app.session.p.comp_drafts()[1].name, "Other take");
        r.press("comp-drafts").unwrap();
        idle(&mut r);
        let col = r.hit(&format!("draft-name-{id}")).unwrap().left();
        let info = r.hit(&format!("draft-summary-{id}")).unwrap();
        assert!((col - info.left()).abs() <= 1.);
    }
}
