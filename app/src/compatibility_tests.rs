use super::*;
use crate::check::{key, Rig};
use egui::{Key, Modifiers};

#[test]
fn future_open_cancel_keeps_the_session_path_undo_and_file_intact() {
    let folder = crate::scratch::dir("future-launch");
    let path = folder.join("Future.nest");
    let bytes = b"TRACKN75not a readable manifest";
    std::fs::write(&path, bytes).unwrap();
    let mut r = Rig::new(980., 640.);
    let old = folder.join("Mine.nest");
    storage::save(&r.app.session.p, &old).unwrap();
    r.app.path = Some(old.clone());
    let id = r.app.session.p.id;
    r.app
        .session
        .apply(Command::Name("Keep my edit".into()))
        .unwrap();
    for escape in [true, false] {
        r.app.launch_file(path.clone());
        r.await_job().unwrap();
        r.frame(vec![]);
        let b = r.hit("future-cancel").unwrap();
        assert!(b.bottom() < 610.);
        assert!(
            r.app.notice().contains("75")
                && r.app
                    .notice()
                    .contains(&format!("up to {}", storage::LATEST))
        );
        if escape {
            key(&mut r, Key::Escape, Modifiers::NONE)
        } else {
            r.press("future-cancel").unwrap()
        }
        r.frame(vec![]);
        assert!(r.hit("future-cancel").is_err());
        assert_eq!(r.app.session.p.id, id);
        assert_eq!(r.app.session.p.name, "Keep my edit");
        assert_eq!(r.app.path.as_ref(), Some(&old));
        assert!(r.app.session.dirty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    assert!(r.app.session.undo());
    assert_ne!(r.app.session.p.name, "Keep my edit");
}
