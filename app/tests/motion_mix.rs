//! Independent sample calculations for pan, bus trim and the echo input.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use tracknest::{
    automation::{Curve, Parameter::*, Point},
    commands::*,
    device,
    project::*,
    render::Renderer,
};

fn song(channels: u16, n: usize) -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    p.return_db = 0.;
    let id = p.add_track(0, "Line").unwrap();
    let sample = if channels == 1 {
        [0.25, 0.25]
    } else {
        [0.25, -0.125]
    };
    let b = p
        .add_audio("Note", Asset::pcm(vec![sample; n], RATE, channels).unwrap())
        .unwrap();
    let c = p.place(id, b, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), id, c)
}
fn lane(
    s: &mut Session,
    strip: Id,
    parameter: tracknest::automation::Parameter,
    keys: &[(u64, f32)],
    bypass: bool,
) {
    let points = keys
        .iter()
        .map(|&(at, gain)| Point { at, gain })
        .collect::<Vec<_>>()
        .into();
    s.apply(Command::Automate {
        strip,
        parameter,
        curve: Curve { points, bypass },
    })
    .unwrap();
}
fn close(frame: u64, x: [f32; 2], y: [f64; 2]) {
    assert!(
        x.into_iter()
            .zip(y)
            .all(|(a, b)| (a as f64 - b).abs() < 2e-7),
        "frame {frame} got {x:?}, expected {y:?}"
    );
}
fn mono(x: f64) -> [f64; 2] {
    let a = (1. + x.clamp(-1., 1.)) * FRAC_PI_4;
    [0.25 * a.cos(), 0.25 * a.sin()]
}
fn stereo(x: [f64; 2], pan: f64) -> [f64; 2] {
    [
        x[0] * (pan.max(0.) * FRAC_PI_2).cos(),
        x[1] * ((-pan).max(0.) * FRAC_PI_2).cos(),
    ]
}
#[test]
fn mono_uses_one_equal_power_position_with_clip_offset_across_each_tempo_section() {
    let (mut s, t, c) = song(1, 190000);
    let mut clip = s.p.clip(c).unwrap().clone();
    clip.pan = 0.125;
    s.apply(Command::Adjust(clip)).unwrap();
    s.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })
    .unwrap();
    assert_eq!(s.p.frame(BAR), 120000);
    assert_eq!(s.p.frame(BAR + 2 * PPQ), 168000);
    s.p.track_mut(t).unwrap().mix.pan = 0.75;
    let shape = &[(2 * PPQ, -1.), (6 * PPQ, 1.)];
    lane(&mut s, t, Pan, shape, false);
    let mut r = Renderer::new(&s.p, 0).unwrap();
    let mut buf = vec![[0.; 2]; 190000];
    r.fill(&mut buf).unwrap();
    for (i, &v) in buf.iter().enumerate() {
        let x = match i {
            0..60000 => -1.,
            60000..120000 => -1. + (i - 60000) as f64 / 60000.,
            120000..168000 => (i - 120000) as f64 / 48000.,
            _ => 1.,
        };
        close(i as u64, v, mono(x + 0.125));
    }
    assert!(device::rehearse(&s.p, RATE, 137).unwrap() == buf);
    let passes = device::rehearse_loop(&s.p, RATE, 137, 3 * PPQ, 3).unwrap();
    assert!(passes == buf[90000..].repeat(3));
    lane(&mut s, t, Pan, shape, true);
    close(
        0,
        Renderer::new(&s.p, 0).unwrap().next_frame().unwrap(),
        mono(0.875),
    );
    assert_eq!(s.p.track(t).unwrap().mix.pan, 0.75);
}

#[test]
fn link_phases_follow_their_own_group_origins_and_parent_stereo_balance_is_applied_once() {
    let (mut s, t, c) = song(1, 60000);
    lane(&mut s, t, Pan, &[(0, -1.), (PPQ * 2, 1.)], false);
    let first = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Two beats".into(),
        })
        .unwrap();
    let wrapper = s.p.owner(first).unwrap().id;
    s.apply(Command::Copy {
        clip: first,
        deep: false,
        at: PPQ,
    })
    .unwrap();
    lane(&mut s, wrapper, Pan, &[(0, 0.), (PPQ * 3, 1.)], false);
    let mut r = Renderer::new(&s.p, 0).unwrap();
    assert_eq!(r.end, 90000);
    for i in 0..r.end {
        let mut signal = [0.; 2];
        for start in [0, 30000] {
            if (start..start + 60000).contains(&i) {
                let pair = mono((i - start) as f64 / 30000. - 1.);
                signal[0] += pair[0];
                signal[1] += pair[1];
            }
        }
        close(
            i,
            r.next_frame().unwrap(),
            stereo(signal, i as f64 / 90000.),
        );
    }
}

#[test]
fn track_and_bus_moves_feed_one_return_before_and_after_a_cut_and_parent_mute() {
    let (mut s, t, _) = song(2, 36000);
    let b = s
        .apply(Command::Bus {
            name: "Answer".into(),
            inputs: vec![t],
        })
        .unwrap();
    let parent = s
        .apply(Command::Bus {
            name: "Band".into(),
            inputs: vec![b],
        })
        .unwrap();
    s.p.track_mut(t).unwrap().mix.send = 1.;
    lane(&mut s, t, Delay, &[(0, 0.), (PPQ, 1.)], false);
    lane(&mut s, t, Pan, &[(0, -1.), (PPQ, 1.)], false);
    lane(&mut s, b, Volume, &[(0, 1.), (PPQ, 0.)], false);
    lane(&mut s, b, Pan, &[(0, 0.5), (PPQ, -0.5)], false);
    lane(&mut s, b, Delay, &[(0, 0.75), (PPQ, 0.)], false);
    lane(&mut s, parent, Volume, &[(0, 0.5)], false);
    lane(&mut s, parent, Delay, &[(0, 0.125)], false);
    let mut r = Renderer::new(&s.p, 36000).unwrap();
    let mut echoes = vec![[0.; 2]; 12000];
    for i in 0..r.end {
        let u = (i as f64 / 30000.).min(1.);
        let raw = if i < 36000 { [0.25, -0.125] } else { [0.; 2] };
        let track = stereo(raw, 2. * u - 1.);
        let voice = stereo(track, 0.5 - u).map(|x| x * (1. - u));
        let band = voice.map(|x| x * 0.5);
        let slot = (i % 12000) as usize;
        let wet = echoes[slot];
        let out = r.next_frame().unwrap();
        close(i, r.direct[0], track);
        close(i, r.bus_out[0], voice);
        close(i, r.bus_out[1], band);
        close(i, r.wet, wet);
        close(i, out, [band[0] + wet[0], band[1] + wet[1]]);
        for k in 0..2 {
            echoes[slot][k] =
                track[k] * u + voice[k] * 0.75 * (1. - u) + band[k] * 0.125 + wet[k] * 0.25;
        }
    }
    assert!(r.wet[1].abs() > 0.001);
    assert!(r.meters.len() >= 3);
    s.apply(Command::Mix {
        track: parent,
        value: Mix {
            mute: true,
            ..Default::default()
        },
    })
    .unwrap();
    let mut m = Renderer::new(&s.p, 36000).unwrap();
    assert!((0..m.end).all(|_| m.next_frame().unwrap() == [0.; 2] && m.wet == [0.; 2]));
}

#[test]
fn stem_metadata_separates_fixed_sends_from_read_curves_on_song_group_and_bus() {
    use serde_json::Value;
    use std::{fs, sync::atomic::AtomicBool};
    use tracknest::formats::{self, Excerpt, Output};
    let (mut s, t, c) = song(2, 16000);
    s.p.track_mut(t).unwrap().mix.send = 0.25;
    lane(&mut s, t, Delay, &[(0, 0.), (PPQ, 1.)], false);
    let w = s
        .apply(Command::Group {
            clips: vec![c],
            name: "Loop".into(),
        })
        .unwrap();
    let root = s.p.owner(w).unwrap().id;
    let group = s.p.clip(w).unwrap().block;
    let child = s.p.tracks_in(group).unwrap()[0].id;
    s.apply(Command::RemoveTrack(t)).unwrap();
    let folder = std::env::temp_dir().join(format!("Tracknest-move-print-{}", s.p.id));
    fs::create_dir(&folder).unwrap();
    let silent = AtomicBool::new(false);
    let check = |p: &Project, name: &str, mode: Output| {
        let dest = folder.join(name);
        formats::export_range(
            p,
            &dest,
            mode,
            Excerpt {
                start: 4000,
                end: 14000,
            },
            0,
            &silent,
        )
        .unwrap();
        let data: Value =
            serde_json::from_slice(&fs::read(dest.join("manifest.json")).unwrap()).unwrap();
        for file in fs::read_dir(&dest).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
        fs::remove_dir(dest).unwrap();
        assert_eq!(data["scope"]["start_frame"], 4000);
        data
    };
    let plain = check(&s.p, "Group", Output::Stems);
    assert_eq!(plain["version"], 5);
    let nested = &plain["automation"]["tracks"][child.to_string()];
    assert_eq!(nested["group"], group);
    assert_eq!(nested["fixed_send"], 0.25);
    assert_eq!(nested["motion"]["delay"]["points"][0]["value"], 0.);
    assert!(plain["track_sends"].is_null());
    // An unplaced definition in the library must not appear in the print.
    let loose = s
        .apply(Command::Copy {
            clip: w,
            at: 0,
            deep: true,
        })
        .unwrap();
    let loose_block = s.p.clip(loose).unwrap().block;
    let loose_track = s.p.tracks_in(loose_block).unwrap()[0].id;
    let unused = s.p.owner(loose).unwrap().id;
    s.apply(Command::Delete(loose)).unwrap();
    s.apply(Command::RemoveTrack(unused)).unwrap();
    lane(&mut s, root, Pan, &[(0, -0.5), (PPQ, 0.25)], true);
    lane(&mut s, root, Delay, &[(0, 0.75)], false);
    let bus = s
        .apply(Command::Bus {
            name: "Band".into(),
            inputs: vec![root],
        })
        .unwrap();
    lane(&mut s, bus, Volume, &[(0, 0.75)], false);
    lane(&mut s, bus, Delay, &[(0, 0.5)], false);
    for mode in [Output::Stems, Output::TrackFeeds] {
        let data = check(&s.p, "Routed", mode);
        assert_eq!(data["version"], 5);
        assert!(data["track_sends"].is_null());
        assert_eq!(data["fixed_track_sends"][root.to_string()], 0.);
        let live = &data["automation"]["tracks"][root.to_string()];
        assert!(live["group"].is_null());
        assert_eq!(live["motion"]["pan"]["bypass"], true);
        assert_eq!(live["motion"]["delay"]["points"][0]["value"], 0.75);
        assert!(data["automation"]["tracks"]
            .get(loose_track.to_string())
            .is_none());
        assert_eq!(&data["automation"]["tracks"][child.to_string()], nested);
        let b = &data["routing"]["buses"][0];
        assert_eq!(b["volume"]["points"][0]["gain"], 0.75);
        assert_eq!(b["motion"]["delay"]["points"][0]["value"], 0.5);
        assert_eq!(data["return_db"], 0.);
    }
    let dest = folder.join("Canceled");
    assert!(formats::export(&s.p, &dest, Output::Stems, 0, &AtomicBool::new(true)).is_err());
    assert!(!dest.exists());
    fs::remove_dir(folder).unwrap();
}
