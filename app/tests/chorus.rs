use std::{fs, sync::atomic::AtomicBool};
use tracknest::{
    commands::{Command, Session},
    device,
    effects::ChorusSettings,
    formats::{self, Output},
    project::*,
    render::{Excerpt, Renderer},
    storage,
};
#[path = "../src/scratch.rs"]
mod scratch;

fn impulse(at: usize, frames: usize) -> Session {
    let mut s = Session::new();
    s.p.master_db = 0.;
    s.p.return_db = 0.;
    let mut v = vec![[0.; 2]; frames];
    v[at] = [0.3, -0.125];
    let b =
        s.p.add_audio("Strike", Asset::pcm(v, RATE, 2).unwrap())
            .unwrap();
    s.apply(Command::PlaceAudio {
        block: b,
        frame: 0,
        trim: 0,
    })
    .unwrap();
    s
}
fn moving() -> ChorusSettings {
    ChorusSettings {
        on: true,
        rate_hz: 0.25,
        depth_ms: 2.5,
        wet: 1.,
    }
}
fn change(s: &mut Session, track: Id, chorus: ChorusSettings) {
    s.apply(Command::Mix {
        track,
        value: Mix {
            chorus,
            ..Default::default()
        },
    })
    .unwrap();
}
fn play(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 1200).unwrap();
    let mut out = vec![[0.; 2]; r.end as usize];
    r.fill(&mut out).unwrap();
    out
}
fn wav(path: &std::path::Path) -> Vec<f32> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<f32>()
        .map(|v| v.unwrap())
        .collect()
}
#[test]
fn chorus_settings_survive_bypass_undo_and_a_safe_upgrade() {
    let s = impulse(48000, 48008);
    let track = s.p.tracks[0].id;
    let dir = scratch::dir("moving");
    let old = dir.join("Source.nest");
    storage::save(&s.p, &old).unwrap();
    let original = fs::read(&old).unwrap();
    assert_eq!(&original[..8], b"TRACKN02");
    let mut s = Session::from_project(storage::open(&old).unwrap());
    let dry = play(&s.p);
    change(&mut s, track, moving());
    let wet = play(&s.p);
    assert_eq!(wet[48000], [0.; 2]);
    assert!(wet[48600][0] > 0.28 && wet[48360][1] < -0.115);
    assert!(s.undo());
    assert_eq!(play(&s.p), dry);
    assert!(s.redo());
    assert!(storage::save(&s.p, &old).is_err());
    assert_eq!(fs::read(&old).unwrap(), original);
    let new = dir.join("With chorus.nest");
    storage::save(&s.p, &new).unwrap();
    let mut bytes = fs::read(&new).unwrap();
    assert_eq!(&bytes[..8], b"TRACKN19");
    assert_eq!(play(&storage::open(&new).unwrap()), wet);
    bytes[..8].copy_from_slice(b"TRACKN18");
    let mislabeled = dir.join("Mislabeled.nest");
    fs::write(&mislabeled, bytes).unwrap();
    assert!(storage::open(&mislabeled).is_err());
    let off = ChorusSettings {
        on: false,
        ..moving()
    };
    change(&mut s, track, off);
    assert_eq!(play(&s.p), dry);
    assert_eq!(storage::required_version(&s.p), 19);
    let path = dir.join("Bypassed.nest");
    storage::save(&s.p, &path).unwrap();
    assert_eq!(storage::open(&path).unwrap().tracks[0].mix.chorus, off);
    change(&mut s, track, Default::default());
    assert_eq!(storage::required_version(&s.p), 2);
}

#[test]
fn chorus_rejects_invalid_settings_even_on_a_muted_or_bypassed_bus() {
    let mut s = impulse(11, 300);
    let t = s.p.tracks[0].id;
    let b = s
        .apply(Command::Bus {
            name: "Air".into(),
            inputs: vec![t],
        })
        .unwrap();
    let rev = s.rev;
    for id in [t, b] {
        for bad in [
            ChorusSettings {
                wet: 1.01,
                ..moving()
            },
            ChorusSettings {
                rate_hz: 0.,
                ..moving()
            },
            ChorusSettings {
                rate_hz: 2.01,
                ..moving()
            },
            ChorusSettings {
                depth_ms: f32::NAN,
                ..moving()
            },
            ChorusSettings {
                depth_ms: 5.1,
                on: false,
                ..moving()
            },
        ] {
            assert!(s
                .apply(Command::Mix {
                    track: id,
                    value: Mix {
                        chorus: bad,
                        mute: true,
                        ..Default::default()
                    }
                })
                .is_err());
        }
    }
    assert_eq!(s.rev, rev);
}

#[test]
fn chorus_bus_and_track_feeds_share_the_preview_and_export_clock() {
    let mut s = impulse(48000, 48031);
    let t = s.p.tracks[0].id;
    let b = s
        .apply(Command::Bus {
            name: "Voices".into(),
            inputs: vec![t],
        })
        .unwrap();
    change(&mut s, b, moving());
    let dir = scratch::dir("moving-bus");
    let out = dir.join("Mix.wav");
    let stems = dir.join("Stems");
    let feeds = dir.join("Feeds");
    let cancel = AtomicBool::new(false);
    for (mode, path) in [
        (Output::Float, &out),
        (Output::Stems, &stems),
        (Output::TrackFeeds, &feeds),
    ] {
        formats::export(&s.p, path, mode, 1200, &cancel).unwrap();
    }
    let bus = wav(&stems.join(format!("bus-001-{b}.wav")));
    let track = wav(&feeds.join(format!("track-001-{t}.wav")));
    let master = wav(&out);
    assert_eq!(bus, master);
    assert_eq!(track[96000], 0.3);
    assert_eq!(bus[96000], 0.);
    assert!(bus[97200] > 0.28);
    assert!(wav(&stems.join("return-delay.wav"))
        .iter()
        .all(|s| *s == 0.));
    let start = 47500;
    let adapter =
        device::rehearse_excerpt(&s.p, Excerpt { start, end: 48031 }, 1200, RATE, 317).unwrap();
    assert_eq!(adapter.as_flattened(), &master[start as usize * 2..]);
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(stems.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(json["chorus"][b.to_string()]["depth_ms"], 2.5);
    assert_eq!(json["version"], 7);
}

#[test]
fn chorus_on_a_child_rings_after_the_clip_and_follows_song_time_in_isolation() {
    let mut s = impulse(40, 60);
    let old = s.p.tracks[0].clips[0].id;
    let c = s
        .apply(Command::Group {
            clips: vec![old],
            name: "Echo".into(),
        })
        .unwrap();
    let definition = s.p.clip(c).unwrap().block;
    let inner = s.p.tracks_in(definition).unwrap()[0].id;
    change(&mut s, inner, moving());
    let copy = s
        .apply(Command::Copy {
            clip: c,
            at: PPQ * 2,
            deep: false,
        })
        .unwrap();
    let wave = play(&s.p);
    let item = s.p.clip(copy).unwrap();
    let p = formats::isolated_project(&s.p, item).unwrap();
    let mut one = Renderer::isolated(&p, 1200).unwrap();
    let from = one.cursor as usize;
    assert!(from > 40000);
    let mut cut = vec![[0.; 2]; (one.end - one.cursor) as usize];
    one.fill(&mut cut).unwrap();
    assert_eq!(&wave[from..from + cut.len()], cut);
    assert!(cut[300..700].iter().any(|x| x[0].abs() > 0.15));
    assert_eq!(storage::required_version(&s.p), 19);
    s.apply(Command::Delete(c)).unwrap();
    s.apply(Command::Delete(copy)).unwrap();
    assert_eq!(storage::required_version(&s.p), 19);
}
