use super::*;
use crate::check::{key, type_in, Rig};
use egui::{Key, Modifiers};
fn press(r: &mut Rig, key: &str) {
    r.press(key).unwrap();
    r.frame(vec![]);
}
fn mixer(w: f32, h: f32) -> (Rig, [Id; 3]) {
    let mut r = Rig::new(w, h);
    let mut s = Session::new();
    let b = s.p.add(Block::notes(
        "Part",
        "soft-keys",
        BAR,
        vec![Note::new(64, 0, PPQ)],
    ));
    let ids = ["High voice", "Low voice", "Keys"].map(|name| {
        let id = s.p.add_track(0, name).unwrap();
        s.p.place(id, b, 0).unwrap();
        id
    });
    r.app.session = s;
    r.frame(vec![]);
    press(&mut r, "page-Mixer");
    (r, ids)
}
#[test]
fn effects_are_directly_reachable_and_each_drag_undoes_once() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let (mut r, [lead, ..]) = mixer(w, h);
        let p = r.hit(&format!("reverb-send-{lead}")).unwrap();
        assert!(p.bottom() < h - 25., "{p:?}");
        let a = p.center();
        r.drag(a, a + egui::vec2(41., 0.));
        assert!(r.app.session.p.track(lead).unwrap().mix.reverb > 0.);
        press(&mut r, "mix-effects");
        for key in [
            format!("reverb-send-{lead}"),
            format!("delay-send-{lead}"),
            "return-level".into(),
        ] {
            let rect = r.hit(&key).unwrap();
            assert!(
                rect.bottom() < h - 38.,
                "{key} hidden under footer {rect:?}"
            );
        }
        for k in [
            "echo-enable",
            "echo-time",
            "echo-feedback",
            "echo-wet",
            "room-enable",
            "room-pre",
            "room-decay",
            "room-damping",
            "room-wet",
            "effects-order",
        ] {
            let p = r.hit(k).unwrap();
            assert!(p.bottom() < h - 25. && p.right() < w, "{k}: {p:?}");
        }
        let old = r.app.session.p.effects;
        let a = r.hit("room-decay").unwrap().center();
        r.drag(a, a + egui::vec2(32., 0.));
        assert!(r.app.session.p.effects.decay > old.decay);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        r.frame(vec![]);
        assert_eq!(r.app.session.p.effects, old);
        press(&mut r, "room-enable");
        assert!(!r.app.session.p.effects.reverb_on);
        press(&mut r, "echo-mode");
        press(&mut r, "echo-eighth");
        assert_eq!(r.app.session.p.effects.sync, crate::effects::Sync::Eighth);
        press(&mut r, "effects-order");
        press(&mut r, "effects-echo-room");
        assert_eq!(
            r.app.session.p.effects.order,
            crate::effects::Order::DelayThenRoom
        );
        press(&mut r, "room-enable");
        assert!(r.app.session.p.effects.reverb_on);
        capture(
            &mut r,
            if w < 1000. {
                "Compact sends"
            } else {
                "Room and echo"
            },
        );
        press(&mut r, "effects-reset");
        assert_eq!(r.app.session.p.effects, old);
        assert!(r.app.session.p.track(lead).unwrap().mix.reverb > 0.);
    }
}

#[test]
fn chorus_opens_from_the_mixer_menu_and_each_strip_without_an_implicit_edit() {
    for (w, h) in [(980., 640.), (1370., 835.)] {
        let (mut r, [lead, low, keys]) = mixer(w, h);
        let rev = r.app.session.rev;
        press(&mut r, "menu-Mixer");
        press(&mut r, "menu-item-chorus");
        for name in [
            "chorus-enable",
            "chorus-rate",
            "chorus-depth",
            "chorus-wet",
            "chorus-reset",
            "chorus-close",
        ] {
            let rect = r.hit(name).unwrap();
            assert!(
                rect.bottom() < h - 28. && rect.right() < w,
                "{name} clipped {rect:?}"
            );
        }
        assert_eq!(r.app.session.rev, rev);
        press(&mut r, "chorus-close");
        for id in [lead, low, keys] {
            press(&mut r, &format!("chorus-{id}"));
            let rect = r.hit(&format!("level-{id}")).unwrap();
            assert!(rect.bottom() < h - 28. && rect.right() < w, "{rect:?}");
        }
        assert_eq!(r.app.session.rev, rev);
        let settings = |r: &Rig, id| r.app.session.p.track(id).unwrap().mix.chorus;
        let dry = settings(&r, keys);
        assert!(!dry.on);
        press(&mut r, "chorus-enable");
        let before = settings(&r, keys);
        assert!(before.on);
        let drag = |r: &mut Rig, name| {
            let a = r.hit(name).unwrap().center();
            r.drag(a, a + egui::vec2(39., 0.));
            r.frame(vec![]);
        };
        drag(&mut r, "chorus-rate");
        assert!(settings(&r, keys).rate_hz > before.rate_hz);
        key(&mut r, Key::Z, Modifiers::COMMAND);
        r.frame(vec![]);
        assert_eq!(settings(&r, keys), before);
        type_in(&mut r, "chorus-rate", "0.023").unwrap();
        drag(&mut r, "chorus-depth");
        drag(&mut r, "chorus-wet");
        let changed = settings(&r, keys);
        assert_eq!(changed.rate_hz, 0.023);
        assert!(changed.depth_ms > before.depth_ms && changed.wet > before.wet);
        assert_eq!(settings(&r, lead), dry);
        assert_eq!(settings(&r, low), dry);
        capture(
            &mut r,
            if w < 1000. {
                "Compact chorus"
            } else {
                "Stereo chorus"
            },
        );
        press(&mut r, "chorus-enable");
        assert!(!settings(&r, keys).on);
        press(&mut r, "mix-effects");
        r.hit("room-decay").unwrap();
        assert!(r.hit("chorus-rate").is_err());
        press(&mut r, &format!("chorus-{keys}"));
        assert!(r.hit("room-decay").is_err());
        press(&mut r, "chorus-enable");
        assert_eq!(settings(&r, keys), changed);
        press(&mut r, "chorus-reset");
        assert_eq!(settings(&r, keys), dry);
    }
}

#[test]
fn changing_peaks_leave_the_chorus_target_in_place_and_menu_follows_selection() {
    let (mut r, [lead, low, ..]) = mixer(980., 640.);
    let button = format!("chorus-{low}");
    let before = r.hit(&button).unwrap();
    r.app.held.insert(low, 0.00002);
    r.frame(vec![]);
    assert_eq!(r.hit(&button).unwrap(), before);
    r.app.held.insert(low, 1.003);
    r.app.clipping.insert(low);
    r.frame(vec![]);
    assert_eq!(r.hit(&button).unwrap(), before);
    r.app.view.track = low;
    press(&mut r, "page-Arrange");
    press(&mut r, "menu-Mixer");
    press(&mut r, "menu-item-chorus");
    press(&mut r, "chorus-enable");
    assert!(r.app.session.p.track(low).unwrap().mix.chorus.on);
    assert!(!r.app.session.p.track(lead).unwrap().mix.chorus.on);
}

#[test]
fn a_bus_chorus_does_not_touch_its_sources_or_survive_a_removed_strip() {
    let (mut r, [lead, ..]) = mixer(980., 640.);
    press(&mut r, "add-bus");
    let bus = r.app.session.p.buses()[0].id;
    press(&mut r, &format!("route-to-{lead}"));
    press(&mut r, "mix-levels");
    press(&mut r, &format!("chorus-{bus}"));
    press(&mut r, "chorus-enable");
    assert!(r.app.session.p.bus(bus).unwrap().mix.chorus.on);
    assert!(!r.app.session.p.track(lead).unwrap().mix.chorus.on);
    for _ in 0..3 {
        key(&mut r, Key::Z, Modifiers::COMMAND);
        r.frame(vec![]);
    }
    assert!(r.app.session.p.buses().is_empty());
    assert!(r.hit("chorus-enable").is_err());
}

#[test]
fn a_blank_mixer_explains_why_there_is_no_insert_yet() {
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    r.frame(vec![]);
    press(&mut r, "menu-Mixer");
    r.hit("unavailable-chorus").unwrap();
}

fn capture(r: &mut Rig, title: &str) {
    if let Some(root) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
        r.screenshot(&PathBuf::from(root).join(format!("{title}.png")))
            .unwrap();
    }
}
#[test]
fn route_the_two_voices_together_from_a_compact_keyboard_and_return_to_the_mix() {
    let (mut r, [lead, low, keys]) = mixer(980., 640.);
    capture(&mut r, "Faders before");
    assert!(r.hit("bus-name").is_err());
    for _ in 0..90 {
        if r.hit("add-bus-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("add-bus-focus").unwrap();
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.frame(vec![]);
    let bus = r.app.session.p.buses()[0].id;
    type_in(&mut r, "bus-name", "Backing voices").unwrap();
    assert_eq!(r.app.session.p.bus(bus).unwrap().name, "Backing voices");
    press(&mut r, &format!("route-to-{lead}"));
    press(&mut r, &format!("route-to-{low}"));
    assert_eq!(
        r.app.session.p.inputs(bus).collect::<Vec<_>>(),
        vec![lead, low]
    );
    assert_eq!(r.app.session.p.output(keys), None);
    capture(&mut r, "Voices together");
    let before = r.app.session.rev;
    press(&mut r, "remove-bus");
    assert_eq!(before, r.app.session.rev);
    key(&mut r, Key::Z, Modifiers::COMMAND);
    r.frame(vec![]);
    assert_eq!(r.app.session.p.output(low), None);
    key(&mut r, Key::Y, Modifiers::COMMAND);
    r.frame(vec![]);
    assert_eq!(r.app.session.p.output(low), Some(bus));
    press(&mut r, "mix-levels");
    for id in [bus, lead, low, keys] {
        for prefix in ["mute", "level", "mix-output"] {
            let x = r.hit(&format!("{prefix}-{id}")).unwrap();
            assert!(x.right() < 980. && x.bottom() < 610., "{prefix} {id} {x:?}");
        }
    }
    capture(&mut r, "Bus fader");
    press(&mut r, &format!("mute-{bus}"));
    assert!(r.app.session.p.bus(bus).unwrap().mix.mute);
    press(&mut r, &format!("solo-{bus}"));
    assert!(r.app.session.p.bus(bus).unwrap().mix.solo);
    press(&mut r, &format!("mix-output-{lead}"));
    assert_eq!(r.app.session.p.bus(bus).unwrap().name, "Backing voices");
    for id in [lead, low] {
        press(&mut r, &format!("route-to-{id}"));
    }
    assert_eq!(r.app.session.p.inputs(bus).count(), 0);
    press(&mut r, "remove-bus");
    assert!(r.app.session.p.buses().is_empty());
    assert!(r.app.session.undo());
    r.frame(vec![]);
    assert!(r.hit("bus-name").is_ok());
}
#[test]
fn nested_bus_is_editable_and_feedback_is_visible_before_any_change() {
    let (mut r, [a, b, c]) = mixer(1260., 790.);
    press(&mut r, "add-bus");
    type_in(&mut r, "bus-name", "Voices").unwrap();
    let inner = r.app.session.p.buses()[0].id;
    press(&mut r, &format!("route-to-{a}"));
    press(&mut r, &format!("route-to-{b}"));
    press(&mut r, "add-bus");
    let outer = r.app.session.p.buses()[1].id;
    type_in(&mut r, "bus-name", "Band").unwrap();
    press(&mut r, &format!("route-to-{inner}"));
    press(&mut r, &format!("route-to-{c}"));
    assert_eq!(r.app.session.p.output(inner), Some(outer));
    assert_eq!(r.app.session.p.output(c), Some(outer));
    press(&mut r, &format!("inspect-bus-{inner}"));
    let before = r.app.session.rev;
    let blocked = format!("blocked-{outer}");
    r.hit(&blocked).unwrap();
    press(&mut r, &blocked);
    assert_eq!(before, r.app.session.rev);
    capture(&mut r, "Routing path");
    press(&mut r, "mix-levels");
    press(&mut r, "mix-details");
    press(&mut r, &format!("compress-{inner}"));
    assert!(r.app.session.p.bus(inner).unwrap().mix.compression);
    capture(&mut r, "Bus processing");
    press(&mut r, "page-Export");
    press(&mut r, "export-feeds");
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::TrackFeeds));
    capture(&mut r, "Mix or feeds");
}
#[test]
fn no_routing_in_nested_editors_and_no_stale_feed_export_after_undo() {
    let (mut r, [a, b, _]) = mixer(980., 640.);
    press(&mut r, "add-bus");
    press(&mut r, "page-Export");
    press(&mut r, "export-feeds");
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::TrackFeeds));
    key(&mut r, Key::Z, Modifiers::COMMAND);
    r.frame(vec![]);
    assert!(r.app.session.p.buses().is_empty());
    assert!(r.hit("export-feeds").is_err());
    assert_eq!(r.app.render_mode, ExportKind::Audio(Output::Stems));
    let clips = [a, b]
        .map(|id| r.app.session.p.track(id).unwrap().clips[0].id)
        .to_vec();
    let c = r
        .app
        .session
        .apply(Command::Group {
            clips,
            name: "Pair".into(),
        })
        .unwrap();
    r.app.view.scope = r.app.session.p.clip(c).unwrap().block;
    press(&mut r, "page-Mixer");
    assert!(r.hit("add-bus").is_err() && r.hit("mix-routing").is_err());
}

#[test]
fn the_output_actions_stay_in_one_column_and_long_names_do_not_push_them_out() {
    let (mut r, [a, b, c]) = mixer(980., 640.);
    r.app
        .session
        .apply(Command::TrackName {
            track: c,
            name: "A long response ".repeat(16),
        })
        .unwrap();
    press(&mut r, "add-bus");
    let inner = r.app.session.p.buses()[0].id;
    type_in(&mut r, "bus-name", "Choir one with the longer track name").unwrap();
    press(&mut r, &format!("route-to-{a}"));
    press(&mut r, "add-bus");
    let outer = r.app.session.p.buses()[1].id;
    press(&mut r, &format!("route-to-{b}"));
    capture(&mut r, "Long titles");
    let rect = |id| r.hit(&format!("route-to-{id}")).unwrap();
    let x = rect(b).center().x;
    for id in [a, b, c, inner] {
        assert!(
            (rect(id).center().x - x).abs() < 2. && rect(id).right() < 965.,
            "action for {id} at {:?}, expected {x}",
            rect(id)
        );
    }
    type_in(&mut r, "route-search", "long response").unwrap();
    assert!(r.hit(&format!("route-to-{a}")).is_err());
    press(&mut r, &format!("route-to-{c}"));
    assert_eq!(r.app.session.p.output(c), Some(outer));
    press(&mut r, "mix-levels");
    press(&mut r, &format!("bus-open-{inner}"));
    assert!(r.hit(&format!("route-to-{a}")).is_ok());
    press(&mut r, "bus-output");
    press(&mut r, &format!("bus-out-{outer}"));
    assert_eq!(r.app.session.p.output(inner), Some(outer));
    press(&mut r, "bus-output");
    press(&mut r, "bus-out-master");
    assert_eq!(r.app.session.p.output(inner), None);
}

#[test]
fn reveal_the_chosen_bus_in_a_song_wider_than_the_mixer() {
    let (mut r, [a, _, _]) = mixer(980., 640.);
    let mut latest = 0;
    for i in 0..15 {
        latest = r
            .app
            .session
            .apply(Command::Bus {
                name: format!("Set {i}"),
                inputs: vec![],
            })
            .unwrap();
    }
    r.frame(vec![]);
    r.app.inspect_bus(latest);
    r.frame(vec![]);
    press(&mut r, &format!("route-to-{a}"));
    press(&mut r, "bus-reveal");
    for _ in 0..30 {
        r.frame(vec![]);
    }
    let rect = r.hit(&format!("level-{latest}")).unwrap();
    assert!(rect.left() > 178. && rect.right() < 980., "{rect:?}");
    press(&mut r, &format!("mute-{latest}"));
    assert!(r.app.session.p.bus(latest).unwrap().mix.mute);
}
