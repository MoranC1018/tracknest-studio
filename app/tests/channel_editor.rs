use eframe::egui::vec2;
use tracknest::{
    channels::{Layout, SWAPPED},
    check::Rig,
    project::*,
    render::Renderer,
};

fn open_editor(width: f32, height: f32) -> (Rig, Id) {
    let mut r = Rig::new(width, height);
    let mut signal = vec![[0.125, -0.25]; 48000];
    signal[500] = [0.75, 0.];
    signal[36000] = [0., -0.875];
    let id = r
        .app
        .session
        .p
        .add_audio("Two mics", Asset::pcm(signal, RATE, 2).unwrap())
        .unwrap();
    r.app.session.p.master_db = 0.;
    r.app.edit(id);
    r.frame(vec![]);
    r.await_job().unwrap();
    r.frame(vec![]);
    (r, id)
}

#[test]
fn stereo_editor_shows_distinct_lanes_and_channel_actions_at_both_sizes() {
    for (w, h) in [(980., 640.), (1420., 850.)] {
        let (mut r, id) = open_editor(w, h);
        let left = r.hit("channel-wave-0").unwrap();
        let right = r.hit("channel-wave-1").unwrap();
        if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let file = std::path::PathBuf::from(dir).join(format!("Source-{w}.png"));
            assert!(!file.exists());
            r.screenshot(&file).unwrap();
        }
        assert!(
            left.bottom() <= right.top() && left.width() > 400. && left.width() == right.width(),
            "left {left:?}, right {right:?}, width {w}"
        );
        for key in [
            "channel-wave-1",
            "trim-time",
            "trim-units",
            "channel-mix",
            "channel-range",
            "channel-gain-0",
            "channel-gain-1",
        ] {
            let rect = r.hit(key).unwrap();
            assert!(
                rect.left() >= 0. && rect.right() < w && rect.bottom() <= h - 25.,
                "{key} {rect:?}"
            );
        }
        r.press("channel-solo-0").unwrap();
        assert!(r.app.session.p.blocks[&id].route().unwrap().inputs[0].solo);
        r.press("channel-mute-1").unwrap();
        assert!(r.app.session.p.blocks[&id].route().unwrap().inputs[1].mute);
        r.press("channel-mix").unwrap();
        if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let file = std::path::PathBuf::from(dir).join(format!("Routing-{w}.png"));
            assert!(!file.exists());
            r.screenshot(&file).unwrap();
        }
        for key in [
            "channel-swap",
            "channel-direct",
            "channel-split",
            "channel-mono",
            "matrix-0-0",
            "matrix-1-0",
            "matrix-0-1",
            "matrix-1-1",
        ] {
            let rect = r.hit(key).unwrap();
            assert!(
                rect.left() >= 0. && rect.right() < w && rect.bottom() <= h - 25.,
                "{key} {rect:?}"
            );
        }
        r.press("channel-swap").unwrap();
        assert_eq!(r.app.session.p.blocks[&id].route().unwrap().matrix, SWAPPED);
        r.press("channel-split").unwrap();
        let left = r.app.focus();
        assert_ne!(left, id);
        assert_eq!(
            r.app.session.p.blocks[&left].route().unwrap().layout,
            Layout::LeftPart
        );
        assert_eq!(r.app.session.p.blocks.len(), 3);
        r.press("channel-join").unwrap();
        let new = r.app.focus();
        assert_eq!(
            r.app.session.p.blocks[&new].route().unwrap().layout,
            Layout::Stereo
        );
        assert_eq!(
            r.app.session.p.blocks[&new].route().unwrap().matrix,
            SWAPPED
        );
        assert_eq!(r.app.session.p.media.len(), 1);
        assert!(r.app.session.undo());
        assert_eq!(r.app.session.p.blocks.len(), 3);
        assert!(r.app.session.undo());
        assert_eq!(r.app.session.p.blocks.len(), 1);
        assert!(!r.app.active());
    }
}

#[test]
fn range_drag_is_a_selection_then_silence_only_edits_the_chosen_source_samples() {
    let (mut r, id) = open_editor(1260., 820.);
    let hash = r.app.session.p.blocks[&id].source().unwrap().to_owned();
    r.press("put").unwrap();
    r.app.edit(id);
    r.frame(vec![]);
    r.press("channel-range").unwrap();
    r.press("range-L").unwrap();
    let rev = r.app.session.rev;
    let left = r.hit("channel-wave-0").unwrap();
    r.drag(
        left.left_center() + vec2(left.width() * 0.25, 0.),
        left.left_center() + vec2(left.width() * 0.5, 0.),
    );
    assert_eq!(r.app.session.rev, rev);
    r.press("range-silence").unwrap();
    assert_eq!(r.app.session.rev, rev + 1);
    let ranges = &r.app.session.p.blocks[&id].route().unwrap().inputs;
    assert!(ranges[1].envelope.is_empty());
    let span = ranges[0].envelope[0];
    assert_eq!((span.from, span.to), (12000, 24000));
    let mut rendered = vec![[0.; 2]; 48000];
    Renderer::new(&r.app.session.p, 0)
        .unwrap()
        .fill(&mut rendered)
        .unwrap();
    assert_eq!(rendered[11999], [0.125, -0.25]);
    assert_eq!(rendered[12000], [0., -0.25]);
    assert_eq!(rendered[23999], [0., -0.25]);
    assert_eq!(rendered[24000], [0.125, -0.25]);
    r.press("range-Both").unwrap();
    r.press("range-fade-in").unwrap();
    let lanes = &r.app.session.p.blocks[&id].route().unwrap().inputs;
    assert_eq!(lanes[0].envelope, lanes[1].envelope);
    assert!(r.app.session.undo());
    assert!(r.app.session.undo());
    assert!(r.app.session.p.blocks[&id].route().unwrap().neutral());
    assert_eq!(r.app.session.p.media[&hash].hash().unwrap(), hash);
    assert!(!r.app.active());
}

#[test]
fn phase_cancelled_guide_yields_notes_from_the_chosen_input_only() {
    let mut r = Rig::new(1280., 800.);
    let samples = (0..RATE)
        .map(|i| {
            let a = 0.25 * (i as f32 * std::f32::consts::TAU * 220. / RATE as f32).sin();
            [a, -a]
        })
        .collect();
    let id = r
        .app
        .session
        .p
        .add_audio("Guide", Asset::pcm(samples, RATE, 2).unwrap())
        .unwrap();
    r.app.edit(id);
    r.frame(vec![]);
    r.await_job().unwrap();
    r.frame(vec![]);
    r.press("channel-solo-0").unwrap();
    r.press("extract").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    assert_eq!(r.app.session.p.blocks.len(), 2, "{}", r.app.notice());
    let melody = &r.app.session.p.blocks[&r.app.focus()];
    assert!(melody.notes_ref().iter().any(|n| n.key == 57));
    assert_eq!(melody.source(), r.app.session.p.blocks[&id].source());
    assert!(!r.app.active());
}

#[test]
fn a_muted_side_stays_editable_after_split_and_solo_is_no_longer_needed() {
    let (mut r, id) = open_editor(980., 640.);
    r.press("channel-solo-1").unwrap();
    r.press("channel-split").unwrap();
    let part = r.app.focus();
    assert_ne!(part, id);
    assert!(r.app.session.p.blocks[&part].route().unwrap().inputs[0].mute);
    assert!(r.hit("channel-solo-0").is_err());
    r.press("channel-mute-0").unwrap();
    assert!(!r.app.session.p.blocks[&part].route().unwrap().inputs[0].mute);
    assert!(r.app.session.p.blocks[&id].route().unwrap().inputs[1].solo);
}

#[test]
fn zoomed_source_selection_and_single_frame_edits_obey_visible_bounds() {
    for (w, h) in [(980., 640.), (1410., 850.)] {
        let (mut rig, id) = open_editor(w, h);
        let revision = rig.app.session.rev;
        for key in [
            "wave-fit",
            "wave-zoom-in",
            "wave-zoom-out",
            "wave-zoom-range",
            "wave-samples",
        ] {
            let rect = rig.hit(key).unwrap();
            assert!(
                rect.left() >= 219. && rect.right() <= w - 8. && rect.bottom() < 240.,
                "{key} {rect:?}"
            );
        }
        assert!(
            (rig.hit("wave-fit").unwrap().center().y - rig.hit("wave-samples").unwrap().center().y)
                .abs()
                < 2.
        );
        rig.press("channel-range").unwrap();
        rig.press("range-L").unwrap();
        let select = |r: &mut Rig, from: f32, to: f32| {
            let lane = r.hit("channel-wave-0").unwrap();
            let at = |t: f32| lane.left_center() + vec2(lane.width() * t, 0.);
            r.drag(at(from), at(to));
        };
        select(&mut rig, 0.25, 0.5);
        rig.press("wave-zoom-range").unwrap();
        rig.await_job().unwrap();
        rig.frame(vec![]);
        select(&mut rig, 0.25, 0.75);
        assert_eq!(
            rig.app.session.rev, revision,
            "View changes should not dirty a song"
        );
        rig.press("range-silence").unwrap();
        let edit = &rig.app.session.p.blocks[&id].route().unwrap().inputs;
        assert_eq!(
            (edit[0].envelope[0].from, edit[0].envelope[0].to),
            (15_000, 21_000)
        );
        assert!(edit[1].envelope.is_empty());
        assert!(rig.app.session.undo());
        let rev = rig.app.session.rev;
        rig.press("wave-samples").unwrap();
        rig.await_job().unwrap();
        rig.frame(vec![]);
        for key in [
            "wave-pan-left",
            "wave-pan-right",
            "wave-page",
            "range-silence",
            "range-out",
        ] {
            let rect = rig.hit(key).unwrap();
            assert!(
                rect.left() >= 219. && rect.right() <= w - 8. && rect.bottom() <= h - 25.,
                "{key} {rect:?}"
            );
        }
        rig.press("wave-pan-right").unwrap();
        rig.press("wave-pan-left").unwrap();
        rig.await_job().unwrap();
        assert_eq!(rig.app.session.rev, rev);
        let wave = rig.hit("channel-wave-0").unwrap();
        rig.click(wave.left_center() + vec2(wave.width() * 17.5 / 64., 0.));
        rig.press("range-silence").unwrap();
        let lane = &rig.app.session.p.blocks[&id].route().unwrap().inputs[0];
        assert_eq!(
            (lane.envelope[0].from, lane.envelope[0].to),
            (17_985, 17_986)
        );
        assert_eq!(lane.level(17984), 1.);
        assert_eq!(lane.level(17985), 0.);
        assert_eq!(lane.level(17986), 1.);
        if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let path = std::path::PathBuf::from(dir).join(format!("Samples-{w}.png"));
            assert!(!path.exists());
            rig.screenshot(&path).unwrap();
        }
        rig.press("wave-fit").unwrap();
        rig.frame(vec![]);
        assert!(rig.hit("wave-page").is_err());
        assert!(rig.app.session.undo());
        assert!(rig.app.session.p.blocks[&id].route().unwrap().neutral());
        assert!(!rig.app.active());
    }
}

#[test]
fn mono_zoom_keeps_dragged_trim_on_its_source_frame_through_undo_and_reopen() {
    let mut rig = Rig::new(1100., 720.);
    let samples = (0..96_000)
        .map(|v| if v == 48_000 { 0.93 } else { -0.07 })
        .collect();
    let id = rig
        .app
        .session
        .p
        .add_audio("Room", Asset::mono(samples, 48_000).unwrap())
        .unwrap();
    let hash = rig.app.session.p.blocks[&id].source().unwrap().to_owned();
    rig.app.edit(id);
    rig.frame(vec![]);
    rig.await_job().unwrap();
    rig.press("wave-samples").unwrap();
    rig.await_job().unwrap();
    rig.frame(vec![]);
    let wave = rig.hit("channel-wave-0").unwrap();
    assert!(rig.hit("channel-wave-1").is_err());
    rig.drag(
        wave.left_center() + vec2(wave.width() * 0.125, 0.),
        wave.left_center() + vec2(wave.width() * 0.375, 0.),
    );
    let bounds = |b: &Block| match &b.kind {
        Kind::Audio { from, to, .. } => (*from, *to),
        _ => panic!(),
    };
    assert_eq!(bounds(&rig.app.session.p.blocks[&id]), (47_992, 96_000));
    assert!(rig.app.session.undo());
    assert_eq!(bounds(&rig.app.session.p.blocks[&id]), (0, 96_000));
    assert!(!rig.app.session.can_undo());
    assert!(rig.app.session.redo());
    let dir = std::env::temp_dir().join(format!("Tracknest-zoom-{}", Project::new().id));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Detail.nest");
    tracknest::storage::save(&rig.app.session.p, &path).unwrap();
    let p = tracknest::storage::open(&path).unwrap();
    assert_eq!(bounds(&p.blocks[&id]), (47_992, 96_000));
    assert_eq!(p.media[&hash].hash().unwrap(), hash);
}

#[test]
fn peak_shortcuts_reach_actual_channel_samples_without_dirtying_the_source() {
    let (mut r, id) = open_editor(980., 640.);
    let revision = r.app.session.rev;
    for (control, channel, position) in [
        ("source-peak", 1, 36_000),
        ("channel-peak-0", 0, 500),
        ("channel-peak-1", 1, 36_000),
    ] {
        r.press(control).unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        r.hit("wave-page")
            .expect("Peak should jump to sample detail");
        assert!(
            r.hit("extract").unwrap().bottom() <= 597.,
            "Extraction should fit on compact screens"
        );
        assert!(!r.app.session.dirty());
        r.press("range-silence").unwrap();
        let lanes = &r.app.session.p.blocks[&id].route().unwrap().inputs;
        assert_eq!(lanes[channel].envelope.len(), 1);
        let edit = lanes[channel].envelope[0];
        assert_eq!((edit.from, edit.to), (position, position + 1));
        assert_eq!(edit.gain, [0.; 2]);
        assert!(lanes[1 - channel].envelope.is_empty());
        assert!(r.app.session.undo());
        assert!(!r.app.session.can_undo());
    }
    assert_eq!(r.app.session.rev, revision + 6);
    assert!(!r.app.active());
}

#[test]
fn compact_sample_view_keeps_transcription_accessible() {
    let (mut r, _) = open_editor(980., 640.);
    r.press("channel-range").unwrap();
    r.press("wave-samples").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    let rect = r.hit("extract").unwrap();
    assert!(
        rect.bottom() <= 597. && rect.right() < 976.,
        "Extraction clipped at {rect:?}"
    );
}

#[test]
fn gain_curve_can_add_drag_remove_and_undo_one_gesture_without_touching_other_inputs() {
    for (w, h) in [(980., 640.), (1330., 790.)] {
        let (mut r, id) = open_editor(w, h);
        let rev = r.app.session.rev;
        r.press("channel-curve").unwrap();
        r.press("range-L").unwrap();
        assert_eq!(r.app.session.rev, rev);
        let row = r.hit("channel-wave-0").unwrap();
        let at = |x: f32, y: f32| row.min + vec2(row.width() * x, row.height() * y);
        r.click(at(0.25, 0.74));
        let get = |rig: &Rig, side: usize| {
            rig.app.session.p.blocks[&id].route().unwrap().inputs[side]
                .curve
                .clone()
        };
        let left = get(&r, 0);
        assert_eq!(left.len(), 1);
        assert!(left[0].frame.abs_diff(12000) <= 1 && left[0].gain < 0.5);
        assert!(get(&r, 1).is_empty());
        assert_eq!(r.app.session.rev, rev + 1);
        for key in [
            "curve-frame",
            "curve-level",
            "curve-remove",
            "curve-reset",
            "extract",
        ] {
            let rect = r.hit(key).unwrap();
            assert!(
                rect.bottom() < h - 39. && rect.right() < w - 10.,
                "{key} {rect:?}"
            );
        }
        r.click(at(0.25, 0.74));
        assert_eq!(r.app.session.rev, rev + 1, "Clicking a point selects it");
        r.drag(at(0.25, 0.74), at(0.5, 0.285));
        let moved = get(&r, 0);
        assert_eq!(moved.len(), 1);
        assert!(
            moved[0].frame.abs_diff(24000) <= 1 && moved[0].gain > 1.2,
            "{moved:?}"
        );
        assert!(r.app.session.undo());
        assert_eq!(get(&r, 0), left, "One drag is one edit");
        assert!(r.app.session.redo());
        assert_eq!(get(&r, 0), moved);
        r.frame(vec![]);
        r.press("curve-remove").unwrap();
        assert!(get(&r, 0).is_empty());
        r.press("range-Both").unwrap();
        r.click(at(0.15, 0.32));
        r.click(at(0.48, 0.68));
        r.click(at(0.84, 0.48));
        assert_eq!(get(&r, 0).len(), 3);
        assert_eq!(get(&r, 0), get(&r, 1));
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let path = std::path::PathBuf::from(folder).join(format!("Curve-{w}.png"));
            assert!(!path.exists());
            r.screenshot(&path).unwrap();
        }
        r.press("range-R").unwrap();
        r.press("curve-reset").unwrap();
        assert!(get(&r, 1).is_empty());
        assert_eq!(get(&r, 0).len(), 3);
        assert!(r.app.session.undo());
        assert_eq!(get(&r, 0), get(&r, 1));
        assert!(!r.app.active());
    }
}

#[test]
fn curve_edit_at_sample_scale_does_not_change_silenced_ranges_or_their_trim() {
    let (mut r, id) = open_editor(980., 640.);
    r.press("channel-peak-0").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    r.press("range-silence").unwrap();
    r.press("channel-curve").unwrap();
    let lane = r.hit("channel-wave-0").unwrap();
    r.click(lane.min + vec2(lane.width() * 32.5 / 64., lane.height() * 0.25));
    let block = &r.app.session.p.blocks[&id];
    let input = &block.route().unwrap().inputs[0];
    assert_eq!(input.curve[0].frame, 500);
    assert_eq!(input.source_gain(500, 48000), 0.);
    assert!(input.source_gain(499, 48000) > 1.);
    assert!(matches!(
        block.kind,
        Kind::Audio {
            from: 0,
            to: 48000,
            ..
        }
    ));
    r.press("curve-reset").unwrap();
    let lane = &r.app.session.p.blocks[&id].route().unwrap().inputs[0];
    assert!(lane.curve.is_empty());
    assert_eq!(lane.level(500), 0.);
    assert_eq!(lane.source_gain(499, 48000), 1.);
}

#[test]
fn navigate_points_in_sample_view_without_touching_the_other_input() {
    let (mut r, id) = open_editor(980., 640.);
    r.press("channel-curve").unwrap();
    r.press("range-R").unwrap();
    let left = r.hit("channel-wave-0").unwrap();
    let row = r.hit("channel-wave-1").unwrap();
    let at = |x: f32, y: f32| row.min + vec2(row.width() * x, row.height() * y);
    let rev = r.app.session.rev;
    r.click(left.center());
    assert_eq!(rev, r.app.session.rev, "Ignore the inactive input");
    for x in [0.125, 0.5, 0.76] {
        r.click(at(x, 0.22))
    }
    let get = |rig: &Rig| {
        rig.app.session.p.blocks[&id].route().unwrap().inputs[1]
            .curve
            .clone()
    };
    let start = get(&r);
    let rev = r.app.session.rev;
    r.press("wave-samples").unwrap();
    r.await_job().unwrap();
    r.press("curve-prev").unwrap();
    r.await_job().unwrap();
    r.press("curve-prev").unwrap();
    r.await_job().unwrap();
    r.press("curve-next").unwrap();
    r.await_job().unwrap();
    assert_eq!(rev, r.app.session.rev);
    assert_eq!(r.hit("channel-wave-1").unwrap(), row);
    r.press("curve-unity").unwrap();
    let after = get(&r);
    assert_eq!(after[1].gain, 1.);
    assert_eq!((after[0], after[2]), (start[0], start[2]));
    assert!(r.app.session.undo());
    assert_eq!(get(&r), start);
    r.frame(vec![]);
    r.press("wave-fit").unwrap();
    r.drag(at(0.5, 0.22), at(0.9, 0.71));
    let end = get(&r);
    assert_eq!(end.len(), 3);
    assert_eq!(end[1].frame + 1, end[2].frame, "Do not cross a neighbour");
    assert_eq!((end[0], end[2]), (start[0], start[2]));
    assert!(r.app.session.undo());
    assert_eq!(get(&r), start);
    assert!(r.app.session.p.blocks[&id].route().unwrap().inputs[0]
        .curve
        .is_empty());
}

#[test]
fn repaired_copy_uses_its_own_peak_after_undo_redo_and_reopen() {
    use std::sync::atomic::AtomicBool;
    use tracknest::repair::{Action, Plan};
    let (mut r, id) = open_editor(980., 640.);
    r.press("channel-peak-0").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    assert!(r.app.notice().contains("frame 500"));
    let s = &mut r.app.session;
    let cmd = Plan::new(s, id, Some(0), 0..48_000, Action::Reverse)
        .unwrap()
        .run(&AtomicBool::new(false))
        .unwrap()
        .command(s)
        .unwrap();
    s.apply(cmd).unwrap();
    let check = |r: &mut Rig, expected: &str| {
        r.frame(vec![]);
        r.await_job().unwrap();
        r.frame(vec![]);
        r.press("channel-peak-0").unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        assert!(r.app.notice().contains(expected), "{}", r.app.notice());
        r.press("channel-peak-1").unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        assert!(r.app.notice().contains("frame 36000"));
    };
    check(&mut r, "frame 47499");
    assert!(r.app.session.undo());
    check(&mut r, "frame 500");
    assert!(r.app.session.redo());
    check(&mut r, "frame 47499");
    let path = std::env::temp_dir().join(format!("Tracknest-peak-{}.nest", r.app.session.p.id));
    tracknest::storage::save(&r.app.session.p, &path).unwrap();
    let mut after = Rig::new(980., 640.);
    after.app.launch_file(path.clone());
    after.await_job().unwrap();
    after.app.edit(id);
    check(&mut after, "frame 47499");
    drop(after);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn repair_workspace_is_reachable_at_compact_width_and_edits_one_input_only() {
    for (width, height) in [(980., 640.), (1240., 776.)] {
        let (mut r, id) = open_editor(width, height);
        let source = r.app.session.p.blocks[&id].source().unwrap().to_owned();
        let before = r.app.session.rev;
        r.press("channel-repair").unwrap();
        r.press("range-L").unwrap();
        let lane = r.hit("channel-wave-0").unwrap();
        r.drag(lane.left_center(), lane.center());
        for key in [
            "repair-reverse",
            "repair-normalize",
            "repair-dc",
            "repair-peak",
            "repair-reset",
            "range-in",
            "range-out",
            "extract",
        ] {
            let v = r.hit(key).unwrap();
            assert!(
                v.left() > 220. && v.right() < width - 10. && v.bottom() < height - 35.,
                "{key} {v:?}"
            );
        }
        assert_eq!(
            before, r.app.session.rev,
            "Clicking controls should not edit until Apply"
        );
        let apply = |r: &mut Rig, key: &str| {
            let rev = r.app.session.rev;
            r.press(key).unwrap();
            r.await_job().unwrap();
            r.frame(vec![]);
            r.await_job().unwrap();
            r.frame(vec![]);
            assert_eq!(r.app.session.rev, rev + 1, "{key} {}", r.app.notice());
            assert!(!r.app.active());
        };
        let values = |rig: &Rig, i: u64| {
            let route = rig.app.session.p.blocks[&id].route().unwrap();
            let mut reader = rig.app.session.p.media[&source].reader().unwrap();
            route.repaired_sample(&mut reader, i).unwrap()
        };
        apply(&mut r, "repair-reverse");
        assert_eq!(values(&r, 23499), [0.75, -0.25]);
        assert_eq!(values(&r, 500), [0.125, 0.]);
        apply(&mut r, "repair-dc");
        let d = values(&r, 23499)[0];
        assert!((d - (0.625 - 0.625 / 24000.)).abs() < 1e-6);
        assert_eq!(values(&r, 24001), [0.125, -0.25]);
        apply(&mut r, "repair-normalize");
        let peak = 10f32.powf(-1. / 20.);
        assert!((values(&r, 23499)[0] - peak).abs() < 2e-6);
        assert_eq!(values(&r, 36000), [0., -0.875]);
        assert!(!r.app.notice().is_empty());
        if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let p = std::path::PathBuf::from(dir).join(format!("Repair-{width}.png"));
            assert!(!p.exists());
            r.screenshot(&p).unwrap();
        }
        apply(&mut r, "repair-reset");
        assert_eq!(values(&r, 500), [0.75, 0.]);
        assert!(r.app.session.undo());
        assert!((values(&r, 23499)[0] - peak).abs() < 2e-6);
        assert_eq!(r.app.session.p.media[&source].hash().unwrap(), source);
        r.frame(vec![]);
        r.await_job().unwrap();
        r.frame(vec![]);
        r.press("channel-peak-0").unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        assert!(r.app.notice().contains("23499"));
        r.press("channel-repair").unwrap();
        let rev = r.app.session.rev;
        r.press("repair-reverse").unwrap();
        r.press("repair-dc").unwrap();
        assert_eq!(
            r.app.session.rev, rev,
            "Do not transform a one-frame DC or reverse selection"
        );
    }
}

#[test]
fn mono_repairs_keep_trim_and_do_not_fabricate_a_right_input() {
    let mut r = Rig::new(980., 640.);
    let mut data = vec![0.125; 64000];
    data[120] = 0.75;
    let id = r
        .app
        .session
        .p
        .add_audio("Line", Asset::mono(data, 44100).unwrap())
        .unwrap();
    r.app.edit(id);
    r.frame(vec![]);
    r.await_job().unwrap();
    r.frame(vec![]);
    r.press("channel-repair").unwrap();
    assert!(r.hit("range-R").is_err());
    r.press("repair-normalize").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    let b = &r.app.session.p.blocks[&id];
    assert!(matches!(
        b.kind,
        Kind::Audio {
            from: 0,
            to: 64000,
            ..
        }
    ));
    let channels = b.route().unwrap();
    assert!(!channels.inputs[0].repairs.empty());
    assert!(channels.inputs[1].repairs.empty());
    assert!(r.app.session.undo());
    assert!(r.app.session.p.blocks[&id].route().unwrap().neutral());
}

#[test]
fn before_and_after_buttons_are_available_without_modifying_or_playing_the_take() {
    let (mut r, id) = open_editor(980., 640.);
    r.press("channel-repair").unwrap();
    r.press("range-L").unwrap();
    r.press("repair-reverse").unwrap();
    r.await_job().unwrap();
    r.frame(vec![]);
    let rev = r.app.session.rev;
    let b = r.app.session.p.blocks[&id].clone();
    for key in ["repair-before", "repair-after"] {
        let rect = r.hit(key).unwrap();
        assert!(rect.bottom() < 568. && rect.right() < 970.);
        r.press(key).unwrap();
        assert_eq!(rev, r.app.session.rev);
        assert_eq!(b, r.app.session.p.blocks[&id]);
        assert!(!r.app.active());
    }
}
