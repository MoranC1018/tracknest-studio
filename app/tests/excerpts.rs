use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tracknest::{
    automation::Point,
    device,
    formats::{self, Excerpt, Output},
    project::*,
    storage,
};

struct Files(PathBuf);
impl Files {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("Tracknest-window-{}", Project::new().id));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn info(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path.join("manifest.json")).unwrap()).unwrap()
}
fn wave(dir: &Path, item: &Value) -> Vec<[f32; 2]> {
    let mut r = hound::WavReader::open(dir.join(item["file"].as_str().unwrap())).unwrap();
    let pcm = r.samples::<f32>().map(|v| v.unwrap()).collect::<Vec<_>>();
    pcm.as_chunks::<2>().0.to_vec()
}
fn signal(n: usize) -> Project {
    let mut p = Project::new();
    let mut raw = vec![[0f32; 2]; n];
    raw[29] = [0.8, -0.6];
    if n > 13937 {
        raw[13937] = [-0.7, 0.3];
    }
    let a = p
        .add_audio("Lead", Asset::pcm(raw, RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Take").unwrap();
    p.place(t, a, 0).unwrap();
    p.refresh_locks(&Project::new());
    p.master_db = 0.;
    p.return_db = 0.;
    p.tracks[0].mix.send = 0.55;
    p
}
fn keys(p: &mut Project, later: bool) {
    let mut notes = vec![Note::new(56, 0, PPQ * 2)];
    if later {
        notes.push(Note::new(74, PPQ, PPQ));
    }
    let block = p.add(Block::notes("Keys", "soft-keys", BAR, notes));
    let t = p.add_track(0, "Keys").unwrap();
    p.place(t, block, 0).unwrap();
    p.refresh_locks(&Project::new());
}
fn floats(path: &Path) -> Vec<f32> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<f32>()
        .map(|x| x.unwrap())
        .collect()
}
fn pcm(path: &Path) -> Vec<i32> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i32>()
        .map(|x| x.unwrap())
        .collect()
}
fn print(p: &Project, path: &Path, mode: Output, w: Excerpt, tail: u64) -> formats::Report {
    formats::export_range(p, path, mode, w, tail, &AtomicBool::new(false)).unwrap()
}
#[test]
fn clipped_song_matches_full_mix_and_each_stem_including_history_and_dither() {
    let mut p = signal(67019);
    p.tempos.push(Tempo {
        at: PPQ,
        bpm: 120000,
    });
    p.tracks[0].mix.eq = [-2., 2., -1.];
    p.tracks[0].mix.compression = true;
    p.tracks[0].mix.pan = 0.23;
    p.tracks[0].volume.points = vec![
        Point { at: 133, gain: 0.8 },
        Point {
            at: 1387,
            gain: 0.22,
        },
    ]
    .into();
    keys(&mut p, true);
    let files = Files::new();
    let song = files.path("Earlier.nest");
    storage::save(&p, &song).unwrap();
    let p = storage::open(&song).unwrap();
    let before = fs::read(&song).unwrap();
    let cancel = AtomicBool::new(false);
    let span = Excerpt {
        start: 11983,
        end: 34357,
    };
    let frames = span.end - span.start;
    let index = 2 * span.start as usize..2 * span.end as usize;
    for mode in [Output::Float, Output::Master, Output::Stems] {
        let a = files.path(&format!("{mode:?}-full"));
        let b = files.path(&format!("{mode:?}-range"));
        formats::export(&p, &a, mode, 0, &cancel).unwrap();
        let report = print(&p, &b, mode, span, 0);
        assert_eq!(report.frames, frames);
        match mode {
            Output::Float => {
                let sliced = floats(&b);
                assert!(floats(&a)[index.clone()] == sliced);
                let monitor = device::rehearse_excerpt(&p, span, 0, RATE, 131).unwrap();
                assert!(monitor.as_flattened() == sliced);
                let hz = 44100;
                assert_eq!(
                    device::rehearse_excerpt(&p, span, 0, hz, 89).unwrap().len() as u64,
                    (frames * hz as u64).div_ceil(RATE as u64)
                );
            }
            Output::Master => {
                assert!(pcm(&a)[index.clone()] == pcm(&b));
                let flac = print(&p, &files.path("Excerpt.flac"), Output::Flac, span, 0);
                assert_eq!((flac.frames, flac.peak), (frames, report.peak));
            }
            Output::Stems => {
                let m = info(&b);
                assert_eq!(m["version"], 3);
                assert_eq!(m["scope"]["start_frame"], span.start);
                assert_eq!(m["scope"]["end_frame"], span.end);
                assert_eq!(m["scope"]["frames"], frames);
                let list = m["files"].as_array().unwrap();
                assert_eq!((report.files, list.len()), (3, 3));
                let mut sum = vec![0f32; frames as usize * 2];
                for item in list {
                    assert_eq!(item["start_frame"], span.start);
                    assert_eq!(item["frames"], frames);
                    let slice = wave(&b, item);
                    assert!(wave(&a, item).as_flattened()[index.clone()] == *slice.as_flattened());
                    if item["file"] == "return-delay.wav" {
                        assert!(slice[46][0].abs() > 0.02);
                    }
                    for (z, v) in sum.iter_mut().zip(slice.as_flattened()) {
                        *z += v;
                    }
                }
                assert!(sum
                    .iter()
                    .zip(floats(&files.path("Float-range")))
                    .all(|(a, b)| (*a - b).abs() < 1e-6));
            }
            _ => unreachable!(),
        }
    }
    assert!(before == fs::read(song).unwrap());
}
#[test]
fn optional_tail_releases_held_keys_stops_audio_and_excludes_the_next_event() {
    let root = Files::new();
    let w = Excerpt {
        start: 25983,
        end: 30000,
    };
    let tail = 31001;
    let mut ref_p = signal(59000);
    keys(&mut ref_p, false);
    let mut p = ref_p.clone();
    let b = p
        .blocks
        .values_mut()
        .find(|b| !b.notes_ref().is_empty())
        .unwrap();
    let mut event = Note::new(74, PPQ, PPQ);
    event.id = p.next;
    p.next += 1;
    b.notes_mut().unwrap().push(event);
    let later = p
        .add_audio("Next line", Asset::mono(vec![0.6; 14000], RATE).unwrap())
        .unwrap();
    let t = p.tracks[0].id;
    p.place(t, later, PPQ).unwrap();
    p.refresh_locks(&ref_p);
    let path = root.path("Held.wav");
    let control = root.path("Control.wav");
    let report = print(&p, &path, Output::Float, w, tail);
    print(&ref_p, &control, Output::Float, w, tail);
    assert_eq!(report.frames, tail + w.end - w.start);
    let audio = floats(&path);
    assert!(floats(&control) == audio);
    let boundary = (w.end - w.start) as usize * 2;
    assert!(audio[boundary..boundary + 400]
        .iter()
        .any(|x| x.abs() > 0.0002));
    let monitor = device::rehearse_excerpt(&p, w, tail, RATE, 61).unwrap();
    assert!(monitor.as_flattened() == audio);
    let whole = root.path("All.wav");
    formats::export(&ref_p, &whole, Output::Float, 0, &AtomicBool::new(false)).unwrap();
    let all = floats(&whole);
    assert!(audio[..boundary] == all[2 * w.start as usize..2 * w.end as usize]);
    assert!(audio[boundary..] != all[2 * w.end as usize..2 * (w.end + tail) as usize]);
    let noisy = signal(25000);
    let part = Excerpt {
        start: 11999,
        end: 13937,
    };
    let stem = root.path("Fade");
    print(&noisy, &stem, Output::Stems, part, 18002);
    let list = info(&stem);
    let direct = wave(&stem, &list["files"][0]);
    assert!(direct.iter().all(|v| *v == [0.; 2]));
    let wet = wave(&stem, &list["files"][1]);
    assert!(wet[30][0].abs() > 0.1);
    assert!(wet[12030][0].abs() > 0.01);
    assert!(wet[(13937 + 12000 - 11999) as usize][0].abs() < 0.00001);
    assert_eq!(list["scope"]["frames"], direct.len());
}
#[test]
fn meter_uses_absolute_positions_and_short_ranges_can_be_one_frame() {
    let mut p = signal(14000);
    p.tracks[0].mix.send = 0.;
    p.tracks[0].mix.db = 6.;
    let root = Files::new();
    let stop = AtomicBool::new(false);
    for w in [
        Excerpt {
            start: 13937,
            end: 13938,
        },
        Excerpt {
            start: 9001,
            end: 13980,
        },
    ] {
        let reading = formats::measure_range(&p, w, 0, &stop).unwrap();
        assert_eq!(
            (reading.start_frame, reading.frames),
            (w.start, w.end - w.start)
        );
        assert_eq!(
            (reading.first_clip, reading.peak_frame),
            (Some(13937), Some(13937))
        );
        let bin = (13937 - w.start) * reading.overview.len() as u64 / reading.frames;
        assert!(reading.overview[bin as usize][0] < -1.);
        let path = root.path("Existing.wav");
        fs::write(&path, b"previous").unwrap();
        assert!(formats::export_range(&p, &path, Output::Master, w, 0, &stop).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        assert_eq!(
            print(&p, &path, Output::Float, w, 0).frames,
            w.end - w.start
        );
    }
    let w = Excerpt {
        start: 30,
        end: 13937,
    };
    let quiet = formats::measure_range(&p, w, 0, &stop).unwrap();
    assert_eq!(
        (quiet.first_clip, quiet.peak_frame, quiet.sample_dbfs),
        (None, None, None)
    );
    print(&p, &root.path("Silent.wav"), Output::Master, w, 0);
}
#[test]
fn invalid_or_cancelled_range_never_replaces_a_file_or_publishes_a_folder() {
    let root = Files::new();
    let p = signal(48000);
    let file = root.path("Saved.wav");
    fs::write(&file, b"preserve").unwrap();
    let valid = Excerpt {
        start: 33,
        end: 799,
    };
    let no = AtomicBool::new(false);
    for w in [
        Excerpt { start: 42, end: 42 },
        Excerpt { start: 5, end: 4 },
        Excerpt {
            start: 47,
            end: 48001,
        },
        Excerpt {
            start: 1,
            end: u64::MAX,
        },
    ] {
        assert!(formats::export_range(&p, &file, Output::Float, w, 1024, &no).is_err());
        assert!(
            formats::export_range(&p, &root.path("Stems"), Output::Stems, w, 1024, &no).is_err()
        );
        assert!(formats::measure_range(&p, w, 1024, &no).is_err());
        assert!(device::rehearse_excerpt(&p, w, 1024, RATE, 211).is_err());
    }
    for m in [Output::Blocks, Output::Explode] {
        assert!(formats::export_range(&p, &root.path("Blocks"), m, valid, 0, &no).is_err());
    }
    assert!(
        formats::export_range(&p, &file, Output::Master, valid, 0, &AtomicBool::new(true)).is_err()
    );
    assert!(formats::export_range(&p, &file, Output::Master, valid, u64::MAX, &no).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn mix_inputs_sum_after_bus_compression_and_track_feeds_remain_separate() {
    use tracknest::{
        commands::{Command, Session},
        render::{amp, Renderer},
    };
    let mut p = signal(44231);
    keys(&mut p, true);
    p.master_db = -5.;
    p.return_db = -8.;
    p.tempos.push(Tempo {
        at: PPQ,
        bpm: 120000,
    });
    let lead = p.tracks[0].id;
    let line = p.tracks[0].clips[0].block;
    let double = p.add_track(0, "Double").unwrap();
    p.place(double, line, 0).unwrap();
    p.track_mut(double).unwrap().mix.db = -4.;
    let mut s = Session::from_project(p);
    let inner = s
        .apply(Command::Bus {
            name: "Pair".into(),
            inputs: vec![lead, double],
        })
        .unwrap();
    let outer = s
        .apply(Command::Bus {
            name: "Voices".into(),
            inputs: vec![inner],
        })
        .unwrap();
    for id in [inner, outer] {
        s.apply(Command::Mix {
            track: id,
            value: Mix {
                eq: [2., -1., 0.5],
                db: -1.,
                pan: 0.2,
                compression: true,
                threshold: -41.,
                send: 0.35,
                ..Default::default()
            },
        })
        .unwrap();
    }
    let temp = Files::new();
    let file = temp.path("Layered.nest");
    storage::save(&s.p, &file).unwrap();
    let p = storage::open(&file).unwrap();
    let stop = AtomicBool::new(false);
    for (i, scope) in [
        None,
        Some(Excerpt {
            start: 11344,
            end: 30017,
        }),
    ]
    .into_iter()
    .enumerate()
    {
        let start = scope.map_or(0, |w| w.start);
        let tail = 13124;
        let run = |dir: &Path, output| match scope {
            None => formats::export(&p, dir, output, tail, &stop).unwrap(),
            Some(w) => print(&p, dir, output, w, tail),
        };
        let master = temp.path(&format!("Master {i}.wav"));
        let n = run(&master, Output::Float).frames;
        let audio = floats(&master);
        let mix = temp.path(&format!("Stems {i}"));
        let tracks = temp.path(&format!("Feeds {i}"));
        assert_eq!(run(&mix, Output::Stems).files, 3);
        assert_eq!(run(&tracks, Output::TrackFeeds).files, 4);
        let m = info(&mix);
        let feeds = info(&tracks);
        assert_eq!(m["version"], 4);
        assert_eq!(m["mode"], "master-inputs");
        assert_eq!(feeds["mode"], "track-feeds");
        assert_eq!(feeds["routing"], m["routing"]);
        assert_eq!(feeds["routing"]["routes"][lead.to_string()], inner);
        assert_eq!(feeds["routing"]["routes"][inner.to_string()], outer);
        assert_eq!(feeds["return_db"], p.return_db);
        assert_eq!(m["tempo_millibpm"].as_array().unwrap().len(), 2);
        if scope.is_some() {
            assert_eq!(m["scope"]["start_frame"], start);
        }
        let mut sum = vec![0f32; n as usize * 2];
        let mut wet = Vec::new();
        let mut seen = 0;
        for item in m["files"].as_array().unwrap() {
            assert_eq!(item["start_frame"], start);
            assert_eq!(item["frames"], n);
            let v = wave(&mix, item);
            assert_eq!(v.len() as u64, n);
            if item["bus"].is_u64() {
                seen += 1;
                assert_eq!(item["bus"], outer);
            } else if item["track"].is_u64() {
                assert_eq!(item["track"], p.tracks[1].id);
            } else {
                assert_eq!(item["file"], "return-delay.wav");
                wet.clone_from(&v);
            }
            for (dst, x) in sum.iter_mut().zip(v.as_flattened()) {
                *dst += x;
            }
        }
        assert_eq!(seen, 1);
        assert!(wet.iter().flatten().any(|x| x.abs() > 0.001));
        let level = amp(p.master_db);
        assert!(sum
            .iter()
            .zip(&audio)
            .all(|(x, y)| (x * level - y).abs() < 1e-6));
        let taps: Vec<_> = feeds["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| wave(&tracks, item))
            .collect();
        assert!(taps[3] == wet);
        let mut source = Renderer::new(&p, tail).unwrap();
        source.seek_forward(start).unwrap();
        let until = scope.map_or(source.end, |w| w.end);
        while source.cursor < until {
            let at = (source.cursor - start) as usize;
            source.next_frame().unwrap();
            for (tap, dry) in taps.iter().zip(&source.direct) {
                assert_eq!(tap[at], *dry);
            }
        }
        assert!(taps[0]
            .iter()
            .zip(&taps[1])
            .zip(&taps[2])
            .zip(&taps[3])
            .zip(audio.as_chunks::<2>().0)
            .any(
                |((((a, b), c), d), y)| ((a[0] + b[0] + c[0] + d[0]) * level - y[0]).abs() > 0.01
            ));
        let reject = temp.path(&format!("Cancel {i}"));
        assert!(
            formats::export(&p, &reject, Output::TrackFeeds, 0, &AtomicBool::new(true)).is_err()
                && !reject.exists()
        );
        assert!(formats::export(&p, &mix, Output::TrackFeeds, 0, &stop).is_err());
        assert_eq!(m, info(&mix));
    }
}
