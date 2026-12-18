//! Exercise the same timeline and mixer controls as the native UI.
use eframe::egui::{vec2, Event, Key, Modifiers, Pos2};
use tracknest::{check::Rig, commands::Command, project::*, studio::Page};

fn setup(w: f32, h: f32) -> (Rig, Id, Id, Id) {
    let mut r = Rig::new(w, h);
    let p = &mut r.app.session.p;
    let one = p.add_track(0, "Dry lead").unwrap();
    let two = p.add_track(0, "Rhythm section").unwrap();
    let data = (0..120000)
        .map(|i| {
            let z = i as f32 / 48000.;
            let a = (z * 3.).fract();
            [
                (z * 217.).sin() * (1. - a) * 0.5,
                (z * 315.).sin() * (1. - a) * 0.35,
            ]
        })
        .collect();
    let b = p
        .add_audio("Pulse", Asset::pcm(data, RATE, 2).unwrap())
        .unwrap();
    p.place(one, b, 0).unwrap();
    let c = p.place(two, b, 0).unwrap();
    p.place(two, b, BAR).unwrap();
    p.refresh_locks(&Project::new());
    r.frame(vec![]);
    r.await_job().unwrap();
    r.frame(vec![]);
    (r, one, two, c)
}
fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
    r.frame(vec![]);
}
fn point(r: &Rig, beat: f32, gain: f32) -> Pos2 {
    let area = r.hit("volume-plot").unwrap();
    area.left_bottom() + vec2(42. * beat, -area.height() * gain.sqrt() / 2.)
}
fn snapshot(r: &Rig, id: Id) -> Vec<(u64, f32)> {
    r.app
        .session
        .p
        .track(id)
        .unwrap()
        .volume
        .points
        .iter()
        .map(|p| (p.at, p.gain))
        .collect()
}

#[test]
fn draw_and_nudge_in_arrange_without_deleting_the_selected_clip() {
    for (w, h) in [(980., 640.), (1376., 830.)] {
        let (mut r, one, two, c) = setup(w, h);
        r.press(&format!("clip-{c}")).unwrap();
        let rev = r.app.session.rev;
        r.press("track-volume").unwrap();
        assert_eq!(rev, r.app.session.rev);
        let area = r.hit("volume-plot").unwrap();
        assert!((area.left() - r.hit(&format!("drop-{two}")).unwrap().left()).abs() < 0.01);
        assert!(area.height() >= 67.);
        for k in [
            "volume-add",
            "volume-bypass",
            "volume-done",
            "volume-clear",
            "volume-remove",
            "volume-prev",
            "volume-next",
            "volume-position",
            "volume-db",
        ] {
            let rect = r.hit(k).unwrap();
            assert!(
                rect.right() <= w && rect.bottom() < h - 29.,
                "{k} {rect:?} {w}"
            );
        }
        r.click(point(&r, 1., 1.));
        r.click(point(&r, 3., 0.25));
        r.click(point(&r, 5., 1.));
        assert_eq!(
            snapshot(&r, two),
            vec![(PPQ, 1.), (3 * PPQ, 0.25), (5 * PPQ, 1.)]
        );
        assert!(snapshot(&r, one).is_empty());
        let old = snapshot(&r, two);
        r.drag(point(&r, 3., 0.25), point(&r, 4., 0.5625));
        assert_eq!(snapshot(&r, two)[1], (4 * PPQ, 0.5625));
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(snapshot(&r, two), old);
        key(&mut r, Key::Y, Modifiers::COMMAND);
        assert_eq!(snapshot(&r, two)[1], (4 * PPQ, 0.5625));
        r.press("volume-bypass").unwrap();
        assert!(r.app.session.p.track(two).unwrap().volume.bypass);
        r.press("volume-bypass").unwrap();
        r.press("volume-prev").unwrap();
        r.press("volume-next").unwrap();
        key(&mut r, Key::ArrowRight, Modifiers::NONE);
        assert_eq!(snapshot(&r, two)[1].0, 4 * PPQ + 240);
        key(&mut r, Key::ArrowDown, Modifiers::NONE);
        assert!(snapshot(&r, two)[1].1 < 0.5625);
        if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            r.screenshot(&std::path::PathBuf::from(dir).join(format!("Volume-{w}.png")))
                .unwrap();
        }
        key(&mut r, Key::Delete, Modifiers::NONE);
        assert_eq!(snapshot(&r, two), vec![(PPQ, 1.), (5 * PPQ, 1.)]);
        assert!(r.app.session.p.clip(c).is_some());
        r.press("volume-clear").unwrap();
        assert!(snapshot(&r, two).is_empty());
        key(&mut r, Key::Delete, Modifiers::NONE);
        assert!(r.app.session.p.clip(c).is_some());
        r.press("volume-add").unwrap();
        assert_eq!(snapshot(&r, two), vec![(0, 1.)]);
        r.press("volume-done").unwrap();
        assert!(r.hit("volume-plot").is_err());
        key(&mut r, Key::A, Modifiers::NONE);
        assert!(r.hit("volume-plot").is_ok());
        key(&mut r, Key::Escape, Modifiers::NONE);
        assert!(r.hit("volume-plot").is_err());
        assert!(!r.app.active());
    }
}

#[test]
fn mixer_shortcut_selects_the_right_track_and_local_group_edits_do_not_leak() {
    let (mut r, one, two, c) = setup(980., 640.);
    r.press("page-Mixer").unwrap();
    r.press(&format!("mix-volume-{two}")).unwrap();
    assert_eq!(r.app.page, Page::Arrange);
    r.click(point(&r, 2., 0.25));
    assert_eq!(snapshot(&r, two), vec![(2 * PPQ, 0.25)]);
    assert!(snapshot(&r, one).is_empty());
    let wrapper = r
        .app
        .session
        .apply(Command::Group {
            clips: vec![c],
            name: "Verse".into(),
        })
        .unwrap();
    r.frame(vec![]);
    let group = r.app.session.p.clip(wrapper).unwrap().block;
    let child = r.app.session.p.tracks_in(group).unwrap()[0].id;
    r.app.edit(group);
    r.frame(vec![]);
    r.press("track-volume").unwrap();
    r.click(point(&r, 1., 0.5625));
    assert_eq!(snapshot(&r, child)[0], (PPQ, 0.5625));
    assert_eq!(snapshot(&r, two), vec![(2 * PPQ, 0.25)]);
    r.press("back").unwrap();
    assert_eq!(r.app.scope(), 0);
    assert!(r.hit("volume-plot").is_ok());
    r.click(point(&r, 3., 1.));
    assert_eq!(snapshot(&r, two).len(), 2);
    assert_eq!(snapshot(&r, child).len(), 2);
}

fn type_in(r: &mut Rig, control: &str, value: &str) {
    r.press(control).unwrap();
    key(r, Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text(value.into())]);
    key(r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
}

#[test]
fn exact_position_and_gain_use_keyboard_input_and_fit_retains_far_points() {
    let (mut r, _, t, c) = setup(980., 640.);
    r.press(&format!("clip-{c}")).unwrap();
    r.press("track-volume").unwrap();
    r.click(point(&r, 2., 1.));
    type_in(&mut r, "volume-position", "2.3.012");
    assert_eq!(snapshot(&r, t), vec![(6 * PPQ + 12, 1.)]);
    type_in(&mut r, "volume-db", "-9.3");
    assert!((snapshot(&r, t)[0].1 - 10_f32.powf(-9.3 / 20.)).abs() < 1e-6);
    key(&mut r, Key::ArrowRight, Modifiers::SHIFT);
    assert_eq!(snapshot(&r, t)[0].0, 6 * PPQ + 13);
    type_in(&mut r, "volume-position", "37.1");
    let far = 36 * BAR;
    assert_eq!(snapshot(&r, t)[0].0, far);
    r.press("fit").unwrap();
    let far_pos = r.hit(&format!("volume-point-{far}")).unwrap();
    assert!(r.hit("volume-plot").unwrap().contains(far_pos.center()));
    assert!(r.app.session.p.clip(c).is_some());
    assert_eq!(r.app.session.p.length(0), 2 * BAR);
}

#[test]
fn volume_button_in_a_compact_mixer_does_not_overlap_the_next_strip() {
    let (mut r, a, b, _) = setup(980., 640.);
    r.press("page-Mixer").unwrap();
    let first = r.hit(&format!("mix-volume-{a}")).unwrap();
    let second = r.hit(&format!("mix-volume-{b}")).unwrap();
    assert!(first.right() < second.left());
    assert!(first.bottom() < r.hit(&format!("mute-{a}")).unwrap().top());
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&std::path::PathBuf::from(dir).join("Mixer-980.png"))
            .unwrap();
    }
}

fn capture(r: &mut Rig, file: &str) {
    if let Some(dir) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&std::path::PathBuf::from(dir).join(format!("{file}.png")))
            .unwrap();
    }
}
fn automation_point(r: &Rig, beat: f32, fraction: f32) -> Pos2 {
    let area = r.hit("volume-plot").unwrap();
    area.left_bottom() + vec2(42. * beat, -area.height() * fraction)
}

#[test]
fn shape_pan_and_delay_by_mouse_and_keyboard_without_edits_crossing_lanes() {
    for (w, h) in [(980., 640.), (1376., 830.)] {
        let (mut r, a, t, c) = setup(w, h);
        r.press(&format!("clip-{c}")).unwrap();
        r.press("track-volume").unwrap();
        r.click(point(&r, 2., 0.25));
        let vol = snapshot(&r, t);
        let rev = r.app.session.rev;
        r.press("lane-pan").unwrap();
        assert_eq!(rev, r.app.session.rev);
        for name in [
            "lane-volume",
            "lane-pan",
            "lane-delay",
            "volume-position",
            "volume-add",
            "volume-next",
            "volume-done",
            "volume-plot",
        ] {
            let rect = r.hit(name).unwrap();
            assert!(
                rect.right() <= w && rect.bottom() < h - 26.,
                "{name} {rect:?} in {w}×{h}"
            );
        }
        r.click(automation_point(&r, 0., 0.));
        r.click(automation_point(&r, 2., 0.5));
        r.click(automation_point(&r, 5., 1.));
        let values = |r: &Rig| {
            r.app
                .session
                .p
                .track(t)
                .unwrap()
                .motion
                .pan
                .points
                .iter()
                .map(|p| (p.at, p.gain))
                .collect::<Vec<_>>()
        };
        assert_eq!(values(&r), vec![(0, -1.), (2 * PPQ, 0.), (5 * PPQ, 1.)]);
        let before = r.hit("volume-plot").unwrap();
        r.drag(
            automation_point(&r, 2., 0.5),
            automation_point(&r, 3., 0.25),
        );
        assert_eq!(
            before,
            r.hit("volume-plot").unwrap(),
            "plot must stay in place when dragging at width {w}"
        );
        assert_eq!(values(&r)[1], (3 * PPQ, -0.5));
        key(&mut r, Key::Z, Modifiers::COMMAND);
        assert_eq!(values(&r)[1], (2 * PPQ, 0.));
        key(&mut r, Key::Y, Modifiers::COMMAND);
        type_in(&mut r, "lane-value", "R 62.5");
        assert_eq!(values(&r)[1], (3 * PPQ, 0.625));
        key(&mut r, Key::ArrowDown, Modifiers::SHIFT);
        assert!((values(&r)[1].1 - 0.624).abs() < 0.00001);
        type_in(&mut r, "lane-value", "-45");
        assert_eq!(values(&r)[1].1, -0.45);
        type_in(&mut r, "lane-value", "Center");
        assert_eq!(values(&r)[1].1, 0.);
        capture(&mut r, &format!("Pan-{w}"));
        r.press("lane-delay").unwrap();
        key(&mut r, Key::Delete, Modifiers::NONE);
        assert!(r.app.session.p.clip(c).is_some());
        let pan = values(&r);
        r.press("volume-add").unwrap();
        type_in(&mut r, "lane-value", "12.5%");
        type_in(&mut r, "volume-position", "2.1");
        r.click(automation_point(&r, 5., 0.75));
        r.click(automation_point(&r, 6., 0.));
        let controls = |r: &Rig| r.app.session.p.track(t).unwrap().motion.delay.clone();
        let delay = controls(&r);
        assert_eq!(
            delay
                .points
                .iter()
                .map(|p| (p.at, p.gain))
                .collect::<Vec<_>>(),
            vec![(BAR, 0.125), (5 * PPQ, 0.75), (6 * PPQ, 0.)]
        );
        capture(&mut r, &format!("Delay-{w}"));
        r.press("volume-bypass").unwrap();
        assert!(controls(&r).bypass);
        assert!(r.app.session.p.track(t).unwrap().motion.pan.active());
        r.press("volume-clear").unwrap();
        assert!(controls(&r).empty());
        key(&mut r, Key::Z, Modifiers::COMMAND);
        r.press("volume-bypass").unwrap();
        assert_eq!(controls(&r), delay);
        assert_eq!(snapshot(&r, t), vol);
        assert_eq!(values(&r), pan);
        assert!(r.app.session.p.track(a).unwrap().motion.empty());
        r.press("page-Mixer").unwrap();
        assert!(r.hit(&format!("delay-send-{t}")).is_err());
        capture(&mut r, &format!("Read-{w}"));
        r.press(&format!("mix-lane-pan-{t}")).unwrap();
        assert_eq!(r.app.page, Page::Arrange);
        r.press("volume-bypass").unwrap();
        assert!(r.app.session.p.track(t).unwrap().motion.pan.bypass);
        r.press("page-Mixer").unwrap();
        r.press(&format!("mix-lane-delay-{t}")).unwrap();
        r.press("volume-clear").unwrap();
        assert!(controls(&r).empty());
        assert_eq!(values(&r), pan);
        assert!(!r.app.active());
    }
}

#[test]
fn bus_lane_uses_the_correct_id_through_track_selection_and_bus_removal() {
    let (mut r, t, other, c) = setup(980., 640.);
    let b = r
        .app
        .session
        .apply(Command::Bus {
            name: "Choir".into(),
            inputs: vec![t, other],
        })
        .unwrap();
    r.frame(vec![]);
    r.press("page-Mixer").unwrap();
    r.press(&format!("mix-volume-{b}")).unwrap();
    r.click(point(&r, 1., 0.25));
    assert_eq!(r.app.session.p.bus(b).unwrap().volume.points[0].gain, 0.25);
    r.press("lane-pan").unwrap();
    r.click(automation_point(&r, 0., 0.25));
    r.click(automation_point(&r, 4., 0.75));
    r.press("lane-delay").unwrap();
    r.click(automation_point(&r, 1., 0.75));
    let after = r.app.session.p.bus(b).unwrap().clone();
    assert_eq!(after.motion.pan.points.len(), 2);
    assert_eq!(after.motion.delay.points.len(), 1);
    assert!(r.app.session.p.track(t).unwrap().motion.empty());
    capture(&mut r, "Bus-980");
    r.press(&format!("clip-{c}")).unwrap();
    r.click(automation_point(&r, 2., 0.25));
    assert_eq!(
        r.app.session.p.track(other).unwrap().motion.delay.points[0].gain,
        0.25
    );
    assert_eq!(r.app.session.p.bus(b).unwrap(), &after);
    r.press("page-Mixer").unwrap();
    capture(&mut r, "Bus mixer");
    r.press(&format!("mix-lane-pan-{b}")).unwrap();
    for strip in [t, other] {
        r.app
            .session
            .apply(Command::Route { strip, bus: None })
            .unwrap();
    }
    r.app.session.apply(Command::RemoveBus(b)).unwrap();
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(
        r.hit("volume-plot").is_err(),
        "a removed bus must not silently switch to a track"
    );
    assert!(r.app.session.p.clip(c).is_some());
    assert!(r.app.session.p.track(t).unwrap().motion.empty());
}
