use std::sync::atomic::AtomicBool;
use tracknest::{
    commands::{Command, Session},
    device,
    effects::{Order, Settings, Sync},
    formats::{self, Output},
    project::*,
    render::{Excerpt, Renderer},
    storage,
};
#[path = "../src/scratch.rs"]
mod scratch;

fn dry(at: usize, len: usize) -> Project {
    let mut p = Project::new();
    p.master_db = 0.;
    p.return_db = 0.;
    let mut data = vec![[0.; 2]; len];
    data[at] = [0.3, -0.16];
    let b = p
        .add_audio("Hit", Asset::pcm(data, RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Room").unwrap();
    p.place(t, b, 0).unwrap();
    p.refresh_locks(&Project::new());
    p
}
fn render(p: &Project, n: usize) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, n as u64).unwrap();
    let mut out = vec![[0.; 2]; n];
    r.fill(&mut out).unwrap();
    out
}
fn read(path: impl AsRef<std::path::Path>) -> Vec<f32> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<f32>()
        .map(|s| s.unwrap())
        .collect()
}
#[test]
fn sync_crosses_a_tempo_boundary_at_the_correct_beat_and_free_time_is_absolute() {
    let mut p = dry(105000, 170000);
    p.tracks[0].mix.send = 1.;
    p.tempos.push(Tempo {
        at: BAR,
        bpm: 120000,
    });
    p.effects.sync = Sync::Quarter;
    p.effects.feedback = 0.5;
    let y = render(&p, 170000);
    // 3.5 beats at 96 BPM. The next beat uses half each of 96 and 120.
    assert_eq!(y[105000], [0.3, -0.16]);
    assert_eq!(y[132000], [0.3, -0.16]);
    assert_eq!(y[156000], [0.15, -0.08]);
    assert_eq!(y[135000], [0.; 2]);
    p.effects.sync = Sync::Free;
    p.effects.delay_ms = 172.;
    assert_eq!(render(&p, 115000)[113256], [0.3, -0.16]);
}
#[test]
fn sequenced_effects_and_independent_bypass_keep_the_dry_path_once() {
    let mut p = dry(0, 100);
    p.tracks[0].mix.send = 1.;
    let a = render(&p, 33000);
    assert_eq!(a[12000], [0.3, -0.16]);
    assert_eq!(a[24000], [0.075, -0.04]);
    p.effects.order = Order::DelayThenRoom;
    let b = render(&p, 33000);
    assert_eq!(a[..12001], b[..12001]);
    assert_ne!(a, b);
    p.effects.reverb_on = false;
    assert_eq!(a, render(&p, 33000));
    p.effects.delay_on = false;
    p.tracks[0].mix.reverb = 1.;
    let off = render(&p, 33000);
    assert_eq!(off[0], a[0]);
    assert!(off[1..].iter().all(|x| *x == [0.; 2]));
    p.effects.reverb_on = true;
    let room = render(&p, 33000);
    p.effects.delay_on = true;
    p.effects.order = Order::RoomThenDelay;
    p.tracks[0].mix.send = 0.;
    let cascade = render(&p, 33000);
    assert_eq!(&room[..12000], &cascade[..12000]);
    assert_ne!(room, cascade);
    assert_eq!(room[0], a[0]);
}
#[test]
fn channel_eq_can_be_bypassed_and_the_compressor_can_work_before_it() {
    let mut p = dry(0, 6000);
    let clip = p
        .add_audio("Body", Asset::pcm(vec![[0.5, 0.4]; 6000], RATE, 2).unwrap())
        .unwrap();
    p.tracks[0].clips[0].block = clip;
    p.refresh_locks(&Project::new());
    let dry = render(&p, 6000);
    p.tracks[0].mix.eq = [4., -5., 1.];
    let eq = render(&p, 6000);
    assert_ne!(eq, dry);
    p.tracks[0].mix.eq_bypass = true;
    assert_eq!(dry, render(&p, 6000));
    p.tracks[0].mix.eq_bypass = false;
    p.tracks[0].mix.compression = true;
    p.tracks[0].mix.threshold = -18.;
    let after = render(&p, 6000);
    p.tracks[0].mix.compress_first = true;
    let before = render(&p, 6000);
    assert!(before[5900][0] - after[5900][0] > 0.02);
}
#[test]
fn sends_settings_and_tail_survive_undo_reopen_and_print_once() {
    let dir = scratch::dir("return");
    let mut p = dry(0, 12000);
    p.tracks[0].mix.reverb = 0.56;
    p.tracks[0].mix.send = 0.34;
    let mut s = Session::from_project(p);
    let settings = Settings {
        pre_ms: 27.,
        decay: 2.4,
        damping: 0.78,
        delay_ms: 141.,
        feedback: 0.33,
        echo_mix: 0.56,
        room_mix: 0.78,
        ..Default::default()
    };
    s.apply(Command::Effects(settings)).unwrap();
    assert!(s.undo());
    assert_eq!(s.p.effects, Settings::default());
    assert!(s.redo());
    assert_eq!(s.p.effects, settings);
    let rev = s.rev;
    for invalid in [
        Settings {
            feedback: 1.,
            ..settings
        },
        Settings {
            decay: f32::NAN,
            ..settings
        },
        Settings {
            damping: -0.1,
            ..settings
        },
    ] {
        assert!(s.apply(Command::Effects(invalid)).is_err())
    }
    assert_eq!(s.rev, rev);
    let path = dir.join("Echo.nest");
    storage::save(&s.p, &path).unwrap();
    assert_eq!(&std::fs::read(&path).unwrap()[..8], b"TRACKN15");
    let q = storage::open(&path).unwrap();
    assert_eq!(q.effects, settings);
    assert_eq!(q.tracks[0].mix.reverb, 0.56);
    let tail = q.tail_frames();
    assert!(tail > 2 * RATE as u64);
    let cancel = AtomicBool::new(false);
    let stems = dir.join("stems");
    let mix = dir.join("out.wav");
    formats::export(&q, &stems, Output::Stems, tail, &cancel).unwrap();
    formats::export(&q, &mix, Output::Float, tail, &cancel).unwrap();
    let master = read(mix);
    let wet = read(stems.join("return-effects.wav"));
    let raw = read(stems.join(format!("track-001-{}.wav", q.tracks[0].id)));
    assert_eq!(master.len(), 2 * (12000 + tail as usize));
    assert!(wet[25000..].iter().any(|v| v.abs() > 1e-6));
    for ((s, d), w) in master.iter().zip(raw).zip(wet) {
        assert!((*s - d - w).abs() < 1e-6);
    }
    let tested = device::rehearse_excerpt(
        &q,
        Excerpt {
            start: 0,
            end: 12000,
        },
        tail,
        RATE,
        239,
    )
    .unwrap();
    assert_eq!(master, tested.into_iter().flatten().collect::<Vec<_>>());
    let mut r = Renderer::new(&s.p, tail).unwrap();
    for &s in master.as_chunks::<2>().0 {
        assert_eq!(r.next_frame().unwrap(), s);
    }
}
