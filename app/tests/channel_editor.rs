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
