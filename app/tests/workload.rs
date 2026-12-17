//! Opt-in measurements. No microphone, speakers, network or external recordings.
//! Run just this test with --release -- --ignored --nocapture.
use serde_json::{json, Value};
use std::{fs, time::Instant};
use tracknest::{
    automation::{Point, Volume, LIMIT},
    check::Rig,
    commands::{Command, Session},
    project::*,
    render::Renderer,
    storage,
};
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    json!({"n":v.len(),"median_ms":v[v.len()/2],"p95_ms":v[(v.len()*95).div_ceil(100)-1],"max_ms":v.last().unwrap()})
}

fn timed_search(r: &mut Rig) -> Value {
    use eframe::egui::{Event, Key, Modifiers};
    let key = |r: &mut Rig, key: Key, modifiers: Modifiers| {
        for pressed in [true, false] {
            r.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
    };
    let revision = r.app.session.rev;
    let mut opening = Vec::with_capacity(25);
    let mut filtering = Vec::with_capacity(25);
    // Include both event frames for Ctrl+K. Each filter includes the text
    // event, the updated result list and a second complete draw.
    for i in 0..25 {
        let start = Instant::now();
        key(r, Key::K, Modifiers::COMMAND);
        opening.push(ms(start));
        r.hit("find-focused").unwrap();
        let (term, target) = [
            ("automation volume", "volume"),
            ("copy", "linked"),
            ("add bus", "add-bus"),
            ("stems", "stems"),
        ][i % 4];
        let start = Instant::now();
        r.frame(vec![Event::Text(term.into())]);
        r.frame(vec![]);
        filtering.push(ms(start));
        r.hit(&format!("find-highlight-{target}")).unwrap();
        key(r, Key::Escape, Modifiers::NONE);
        assert!(r.hit("find-input").is_err() && !r.app.active());
    }
    assert_eq!(r.app.session.rev, revision);
    json!({"first_open_ms":opening.remove(0),"first_filter_ms":filtering.remove(0),"open":stats(opening),"filter":stats(filtering),"events_per_observation":2})
}

fn dense(bars: u64) -> Project {
    let mut p = Project::new();
    p.master_db = -18.;
    let mut rows = Vec::new();
    for line in 0..4 {
        let pattern = p.add(Block::notes(
            format!("Line {line}"),
            "classic-keys",
            BAR,
            (0..8)
                .map(|j| Note::new(48 + line * 4 + (j % 3) as u8, j * PPQ / 2, PPQ / 3))
                .collect(),
        ));
        let mut t = Track::new(p.alloc(), format!("Layer {line}"));
        t.mix.db = -18.;
        t.clips.push(Placement::new(p.alloc(), pattern, 0));
        rows.push(t);
    }
    let layer = p.add(Block {
        id: 0,
        name: "Four parts".into(),
        length: BAR,
        kind: Kind::Group { tracks: rows },
    });
    let mut inner = Track::new(p.alloc(), "Inside");
    inner.clips.push(Placement::new(p.alloc(), layer, 0));
    let outer = p.add(Block {
        id: 0,
        name: "Phrase".into(),
        length: BAR,
        kind: Kind::Group {
            tracks: vec![inner],
        },
    });
    for line in 0..8 {
        let id = p.add_track(0, format!("Track {line}")).unwrap();
        for i in 0..bars {
            p.place(id, outer, i * BAR).unwrap();
        }
    }
    p.refresh_locks(&Project::new());
    p.validate().unwrap();
    p
}
// Same initial sound in a single phrase or in a long song. Each occurrence
// reads shared immutable points on its own clock. Stress an update every tick.
fn with_lanes(mut p: Project) -> Project {
    let draw = |t: &mut Track, length: u64| {
        let mut v = Volume::default();
        let points = std::sync::Arc::make_mut(&mut v.points);
        for i in 0..=(LIMIT as u64 - 1).min(length) {
            points.push(Point {
                at: i,
                gain: 0.75 + (i % 480) as f32 / 1920.,
            });
        }
        t.volume = v;
    };
    for t in &mut p.tracks {
        draw(t, 64 * BAR);
    }
    for block in p.blocks.values_mut() {
        if let Kind::Group { tracks } = &mut block.kind {
            for t in tracks {
                draw(t, block.length);
            }
        }
    }
    p.validate().unwrap();
    p
}
fn through_buses(p: &Project) -> Project {
    let mut mix = Session::from_project(p.clone());
    let mut inputs = Vec::new();
    for (index, pair) in p.tracks.chunks(2).enumerate() {
        let id = mix
            .apply(Command::Bus {
                name: format!("Pair {index}"),
                inputs: pair.iter().map(|t| t.id).collect(),
            })
            .unwrap();
        mix.apply(Command::Mix {
            track: id,
            value: Mix {
                db: -1.,
                compression: true,
                threshold: -26.,
                send: 0.14,
                eq: [-2., 1., 2.],
                ..Default::default()
            },
        })
        .unwrap();
        inputs.push(id);
    }
    let sum = mix
        .apply(Command::Bus {
            name: "Ensemble".into(),
            inputs,
        })
        .unwrap();
    mix.apply(Command::Mix {
        track: sum,
        value: Mix {
            db: -1.5,
            compression: true,
            threshold: -22.,
            eq: [1., -0.5, 0.],
            ..Default::default()
        },
    })
    .unwrap();
    assert_eq!(mix.p.buses().len(), 5);
    mix.p
}
fn moving_mix(p: &Project) -> Project {
    use tracknest::automation::Parameter;
    let shape = |delta: f32, center: f32| Volume {
        bypass: false,
        points: (0..LIMIT)
            .map(|i| Point {
                at: i as u64,
                gain: center + delta * ((i as f32 * 0.0015).sin()),
            })
            .collect::<Vec<_>>()
            .into(),
    };
    let pan = shape(0.6, 0.);
    let delay = shape(0.15, 0.2);
    let trim = shape(0.2, 0.75);
    let mut s = Session::from_project(through_buses(p));
    let mut commands = Vec::new();
    for id in
        s.p.all_tracks()
            .map(|t| t.id)
            .chain(s.p.buses().iter().map(|b| b.id))
    {
        for (parameter, curve) in [(Parameter::Pan, &pan), (Parameter::Delay, &delay)] {
            commands.push(Command::Automate {
                strip: id,
                parameter,
                curve: curve.clone(),
            });
        }
        if s.p.bus(id).is_some() {
            commands.push(Command::Automate {
                strip: id,
                parameter: Parameter::Volume,
                curve: trim.clone(),
            });
        }
    }
    s.apply(Command::Batch(commands)).unwrap();
    s.p
}

fn render(p: &Project) -> (Value, Vec<[f32; 2]>) {
    let start = Instant::now();
    let mut renderer = Renderer::new(p, 0).unwrap();
    let setup = ms(start);
    let mut output = vec![[0.; 2]; RATE as usize * 2];
    let mut times = Vec::new();
    let start = Instant::now();
    for chunk in output.chunks_mut(256) {
        let now = Instant::now();
        renderer.fill(chunk).unwrap();
        times.push(ms(now));
    }
    let elapsed = ms(start);
    assert!(output.iter().flatten().any(|v| v.abs() > 0.005));
    (
        json!({"setup_ms":setup,"two_seconds_ms":elapsed,"render_256_frames":stats(times)}),
        output,
    )
}

#[test]
#[ignore = "Generates ten minutes of stereo source and logs observations on a provisioned development machine"]
fn song_workload() {
    let root = std::env::temp_dir().join(format!("Tracknest-workload-{}", Project::new().id));
    fs::create_dir(&root).unwrap();
    let (short, expected) = render(&dense(1));
    let full = dense(64);
    let (nested, actual) = render(&full);
    assert!(
        actual == expected,
        "Future group copies changed the first two seconds"
    );
    let (short_levels, opening) = render(&with_lanes(dense(1)));
    let automating = with_lanes(full.clone());
    let (long_levels, automated) = render(&automating);
    assert_eq!(automated.len(), actual.len());
    assert!(
        opening == automated,
        "Silent future automation changed active groups"
    );
    assert!(actual != automated, "The measured lanes were inaudible");
    let (bus_metrics, bus_sound) = render(&through_buses(&automating));
    assert!(bus_sound != automated);
    assert!(bus_sound == render(&through_buses(&with_lanes(dense(1)))).1);
    let (moving_metrics, moving) = render(&moving_mix(&automating));
    assert!(
        moving != bus_sound,
        "Moving pan and delay must change the signal"
    );
    assert!(
        moving == render(&moving_mix(&with_lanes(dense(1)))).1,
        "Future grouped channel motion changed the first two seconds"
    );
    let mut lane = Rig::new(1240., 776.);
    lane.app.session = Session::from_project(automating);
    lane.frame(vec![]);
    lane.press("track-volume").unwrap();
    lane.press("fit").unwrap();
    lane.hit("volume-plot").unwrap();
    let lane_layout = stats(
        (0..50)
            .map(|_| {
                let t = Instant::now();
                lane.frame(vec![]);
                ms(t)
            })
            .collect(),
    );
    let mut r = Rig::new(1240., 776.);
    r.app.session = Session::from_project(full);
    r.frame(vec![]);
    r.press("fit").unwrap();
    let mut times = vec![];
    for _ in 0..50 {
        let t = Instant::now();
        r.frame(vec![]);
        times.push(ms(t));
    }
    let layout = stats(times);
    let mut times = vec![];
    for n in 0..24 {
        let t = Instant::now();
        r.app
            .session
            .apply(Command::Name(format!("Arrangement {n}")))
            .unwrap();
        r.frame(vec![]);
        times.push(ms(t));
    }
    let edits = stats(times);
    let command_search = timed_search(&mut r);
    let input = root.join("Ten minutes.wav");
    let mut writer = hound::WavWriter::create(
        &input,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    let frames = RATE * 600;
    for i in 0..frames {
        let x = (i % 1024) as i16 - 512;
        let l = if i == frames - 26248 { 28000 } else { x * 12 };
        writer.write_sample(l).unwrap();
        writer.write_sample(-x * 4).unwrap();
    }
    writer.finalize().unwrap();
    let mut r = Rig::new(980., 640.);
    r.frame(vec![]);
    let start = Instant::now();
    r.drop_files(vec![input.clone()]).unwrap();
    let load = ms(start);
    let id = r.app.focus();
    let asset = &r.app.session.p.media[r.app.session.p.blocks[&id].source().unwrap()];
    assert!(matches!(asset.data, Content::Indexed { .. }));
    assert_eq!(asset.frames, frames as u64);
    let mut times = vec![];
    for _ in 0..8 {
        let t = Instant::now();
        r.press("channel-peak-0").unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        times.push(ms(t));
        r.press("wave-fit").unwrap();
    }
    let zoom = stats(times);
    r.press("range-silence").unwrap();
    let lane = &r.app.session.p.blocks[&id].route().unwrap().inputs[0];
    assert_eq!(lane.envelope[0].from, (frames - 26248) as u64);
    let t = r.app.session.p.add_track(0, "Long take").unwrap();
    r.app.session.p.place(t, id, 0).unwrap();
    r.app.session.p.refresh_locks(&Project::new());
    let path = root.join("Long project.nest");
    let start = Instant::now();
    storage::save(&r.app.session.p, &path).unwrap();
    let save = ms(start);
    let start = Instant::now();
    let p = storage::open(&path).unwrap();
    let open = ms(start);
    assert_eq!(p.blocks, r.app.session.p.blocks);
    let mut stream = Renderer::new(&p, 0).unwrap();
    let start = Instant::now();
    stream.seek_forward(10 * RATE as u64).unwrap();
    let seek = ms(start);
    let report = json!({"version":env!("CARGO_PKG_VERSION"),"device":false,"rate":RATE,"wall_times":true,
        "moving_mix":moving_metrics,"five_buses":bus_metrics,"lane_one_bar":short_levels,"lane_sixty_four_bars":long_levels,"lane_egui_frame":lane_layout,
        "points_per_root":LIMIT,"points_per_nested_track":BAR+1,
        "one_bar":short,"sixty_four_bars":nested,"eight_tracks_nested_depth":2,"root_clips":512,"egui_frame":layout,
        "project_edit_and_frame":edits,"command_search":command_search,"long_stereo_frames":frames,"long_read_and_overview_ms":load,"peak_zoom":zoom,
        "portable_save_ms":save,"open_validate_ms":open,"seek_forward_10s_ms":seek});
    println!("WORKLOAD {report}");
    drop(stream);
    drop(p);
    drop(r);
    for file in [path, input] {
        fs::remove_file(file).unwrap()
    }
    fs::remove_dir(root).unwrap();
}
