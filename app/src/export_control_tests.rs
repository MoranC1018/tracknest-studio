use super::*;
use crate::check::{key, type_in, Rig};
use egui::{Key, Modifiers};
use formats::Excerpt;
use std::fs;
fn available(r: &Rig, name: &str) {
    let rect = r.hit(name).unwrap();
    assert!(
        rect.top() > 0. && rect.left() > 0. && rect.right() <= 980. && rect.bottom() < 610.,
        "{name} {rect:?}"
    );
}
fn setup() -> (Rig, Id, Id) {
    let mut r = Rig::new(980., 640.);
    let mut p = Project::new();
    let mut dry = vec![[0.07, -0.03]; 67017];
    dry[61001] = [-0.8, 0.1];
    let a = p
        .add_audio("Second performance", Asset::pcm(dry, RATE, 2).unwrap())
        .unwrap();
    let track = p.add_track(0, "Voice").unwrap();
    let first = p.place(track, a, PPQ).unwrap();
    let second = p.place(track, a, 4 * PPQ).unwrap();
    p.tracks[0].clips[1].mute = true;
    p.refresh_locks(&Project::new());
    r.app.session = Session::from_project(p);
    r.app.select_clip(first, false);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("page-Export").unwrap();
    (r, first, second)
}
fn image(r: &mut Rig, title: &str) {
    if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(path).join(format!("{title}.png")))
            .unwrap();
    }
}
#[test]
fn compact_range_is_precise_focused_and_scoped_to_the_measurement() {
    let (mut r, _, _) = setup();
    r.press("export-flac").unwrap();
    let tracks = r.app.session.p.tracks.clone();
    assert_eq!(r.app.master_scope(), (None, 96000));
    r.press("export-range").unwrap();
    assert_eq!(
        r.app.master_scope(),
        (
            Some(Excerpt {
                start: 30000,
                end: 97017
            }),
            0
        )
    );
    r.press("range-frames").unwrap();
    type_in(&mut r, "range-in", "44005").unwrap();
    type_in(&mut r, "range-out", "95110").unwrap();
    r.press("range-hear").unwrap();
    assert!(!r.app.active());
    for _ in 0..56 {
        if r.hit("check-master-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("check-master-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.await_job().unwrap();
    let m = r.app.current_check().unwrap();
    assert_eq!(
        (m.start_frame, m.frames, m.peak_frame),
        (44005, 51105, Some(91001))
    );
    image(&mut r, "Compact range");
    for field in [
        "range-in",
        "range-out",
        "range-frames",
        "range-hear",
        "check-master",
        "master-peak",
        "export-destination",
        "export-midi",
    ] {
        available(&r, field);
    }
    r.press("master-peak").unwrap();
    assert_eq!(
        (r.app.page, r.app.cursor()),
        (Page::Arrange, r.app.session.p.tick(91001))
    );
    r.press("page-Export").unwrap();
    r.press("master-waveform").unwrap();
    assert!(r.app.cursor().abs_diff(r.app.session.p.tick(69557)) <= 4);
    r.press("page-Export").unwrap();
    r.press("export-tail").unwrap();
    assert!(r.app.current_check().is_none());
    r.press("export-tail").unwrap();
    assert!(r.app.current_check().is_some());
    type_in(&mut r, "range-out", "44004").unwrap();
    assert!(r.app.current_check().is_none());
    assert!(r.hit("export-ready").is_err());
    r.press("check-master").unwrap();
    assert!(!r.app.working());
    r.press("range-selected").unwrap();
    assert_eq!(
        r.app.master_scope(),
        (
            Some(Excerpt {
                start: 30000,
                end: 97017
            }),
            0
        )
    );
    r.press("export-stems").unwrap();
    assert!(r.hit("check-master").is_err());
    r.press("export-song").unwrap();
    assert_eq!(r.app.master_scope(), (None, 96000));
    r.press("export-midi").unwrap();
    assert!(r.hit("export-range").is_err() && r.hit("export-selected").is_err());
    assert_eq!(r.app.session.p.tracks, tracks);
    assert!(!r.app.session.dirty() && !r.app.active());
}
#[test]
fn selected_mutes_require_intent_for_this_selection_and_empty_never_prints_everything() {
    let (mut r, first, second) = setup();
    let root = std::env::temp_dir().join(format!("Tracknest-selected-{}", Project::new().id));
    let before = r.app.session.p.tracks.clone();
    r.app.select_clip(second, false);
    r.press("export-blocks").unwrap();
    r.press("export-selected").unwrap();
    assert!(!r.app.delivery.include_muted);
    r.press("export-unmute").unwrap();
    r.press("export-tail").unwrap();
    r.press("hear-item").unwrap();
    assert!(!r.app.active());
    assert!(r.app.delivery.include_muted);
    image(&mut r, "Compact take");
    for field in [
        "export-unmute",
        "hear-item",
        "export-destination",
        "export-selected",
        "export-midi",
    ] {
        available(&r, field);
    }
    r.app.export_to(root.clone());
    r.await_job().unwrap();
    let m: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let item = &m["files"][0];
    assert_eq!(item["placements"][0], second);
    assert_eq!(item["frames"], 67017);
    assert_eq!(item["rendered_muted"], false);
    let f = root.join(item["file"].as_str().unwrap());
    assert_eq!(
        hound::WavReader::open(f)
            .unwrap()
            .samples::<f32>()
            .next()
            .unwrap()
            .unwrap(),
        0.07
    );
    fs::remove_dir_all(&root).unwrap();
    r.app.select_clip(first, false);
    r.frame(vec![]);
    assert!(!r.app.delivery.include_muted);
    r.app.view.selected.clear();
    r.frame(vec![]);
    assert!(r.hit("export-ready").is_err());
    r.app.export_to(root.clone());
    r.await_job().unwrap();
    assert!(!root.exists());
    r.press("export-all").unwrap();
    r.hit("export-ready").unwrap();
    assert_eq!(r.app.session.p.tracks, before);
    assert!(!r.app.session.dirty() && !r.app.active());
}
#[test]
fn nested_selection_follows_the_occurrence_and_rejects_unplaced_groups() {
    let (mut r, first, second) = setup();
    let group = r
        .app
        .session
        .apply(Command::Group {
            clips: vec![first, second],
            name: "Verse".into(),
        })
        .unwrap();
    let linked = r
        .app
        .session
        .apply(Command::Copy {
            clip: group,
            deep: false,
            at: BAR * 3,
        })
        .unwrap();
    let definition = r.app.session.p.clip(group).unwrap().block;
    r.app.select_clip(linked, false);
    r.app.edit(definition);
    r.app.select_clip(second, false);
    r.frame(vec![]);
    r.press("page-Export").unwrap();
    r.press("export-parts").unwrap();
    r.press("export-selected").unwrap();
    r.hit("export-ready").unwrap();
    assert_eq!(r.app.selection_paths().unwrap(), vec![vec![linked, second]]);
    r.app.view.trail.clear();
    r.frame(vec![]);
    assert!(r.app.selection_paths().is_err() && r.hit("export-ready").is_err());
}
