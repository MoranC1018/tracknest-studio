//! Device-free acoustic regression tests for the source-channel stage.
use serde_json::{json, Value};
use tracknest::{commands::*, project::*, render::Renderer};

fn test_signal() -> Vec<[f32; 2]> {
    let mut v = vec![[0.; 2]; 96];
    v[3] = [0.375, 0.];
    v[7] = [0., -0.25];
    v[11] = [0.125, -0.125];
    v[13] = [0.25, 0.0625];
    v
}

fn pair() -> (Session, Id, Id) {
    let mut p = Project::new();
    p.master_db = 0.;
    let source = p
        .add_audio("Pair", Asset::pcm(test_signal(), RATE, 2).unwrap())
        .unwrap();
    let t = p.add_track(0, "Pair").unwrap();
    let clip = p.place(t, source, 0).unwrap();
    p.refresh_locks(&Project::new());
    (Session::from_project(p), source, clip)
}

fn render(p: &Project) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(p, 0).unwrap();
    let mut v = vec![[0.; 2]; r.end as usize];
    r.fill(&mut v).unwrap();
    v
}

fn request(s: &mut Session, id: Id, edit: Value) -> Result<Id> {
    let mut block = serde_json::to_value(&s.p.blocks[&id]).unwrap();
    block["kind"]["channels"] = edit;
    let command = Command::Edit(serde_json::from_value(block).map_err(|e| e.to_string())?);
    s.dispatch(
        &Request {
            version: 1,
            project: s.p.id,
            revision: s.rev,
            request: 701,
            command,
        },
        Grant::Edit,
    )
}

#[test]
fn a_swapped_impulse_reaches_the_opposite_speaker_after_a_versioned_edit() {
    let (mut s, b, _) = pair();
    assert_eq!(render(&s.p), test_signal());
    request(&mut s, b, json!({"matrix":[[0,1],[1,0]]})).unwrap();
    assert_eq!(render(&s.p)[3], [0., 0.375]);
    assert_eq!(render(&s.p)[7], [-0.25, 0.]);
    assert!(s.undo());
    assert_eq!(render(&s.p), test_signal());
    assert!(s.redo());
    assert_eq!(render(&s.p)[11], [-0.125, 0.125]);
}

#[test]
fn an_unsafe_matrix_is_rejected_atomically() {
    let (mut s, b, _) = pair();
    let before = s.rev;
    assert!(request(&mut s, b, json!({"matrix":[[1,0],[0,2000]]})).is_err());
    assert_eq!(s.rev, before);
    assert!(!s.can_undo());
    assert_eq!(render(&s.p), test_signal());
}

use std::{fs, sync::atomic::AtomicBool};
use tracknest::{
    channels::{Layout, Route, Span, DIRECT, SWAPPED},
    formats::{self, Output},
    storage,
};

fn change(s: &mut Session, id: Id, f: impl FnOnce(&mut Route)) {
    let mut b = s.p.blocks[&id].clone();
    f(b.route_mut().unwrap());
    s.apply(Command::Edit(b)).unwrap();
}

fn isolated(p: &Project, id: Id) -> Vec<[f32; 2]> {
    let mut q = p.clone();
    q.tracks.clear();
    let t = q.add_track(0, "One").unwrap();
    q.place(t, id, 0).unwrap();
    render(&q)
}

#[test]
fn input_trim_solo_mute_invert_crossfeed_and_width_are_independent() {
    let (mut s, b, _) = pair();
    let hash = s.p.blocks[&b].source().unwrap().to_owned();
    change(&mut s, b, |r| {
        r.inputs[0].db = -6.0206;
        r.inputs[1].invert = true;
        r.matrix = [[1., 0.5], [0.25, 1.]];
    });
    let a = render(&s.p);
    assert!((a[3][0] - 0.1875).abs() < 1e-6 && (a[3][1] - 0.046875).abs() < 1e-6);
    assert_eq!(a[7], [0.125, 0.25]);
    change(&mut s, b, |r| r.inputs[1].solo = true);
    assert_eq!(render(&s.p)[3], [0.; 2]);
    change(&mut s, b, |r| r.inputs[1].mute = true);
    assert!(render(&s.p).iter().all(|s| s == &[0.; 2]));
    change(&mut s, b, |r| {
        *r = Route::default();
        r.matrix = Route::width(0.);
    });
    assert_eq!(render(&s.p)[11], [0.; 2]);
    assert_eq!(render(&s.p)[13], [0.15625; 2]);
    change(&mut s, b, |r| r.matrix = Route::width(2.));
    assert_eq!(render(&s.p)[11], [0.25, -0.25]);
    assert_eq!(s.p.media[&hash].hash().unwrap(), hash);
    change(&mut s, b, |r| r.matrix = Route::width(1.));
    assert_eq!(render(&s.p), test_signal());
}

#[test]
fn replacing_part_of_an_envelope_keeps_the_outer_ramps_and_the_other_side() {
    let (mut s, b, _) = pair();
    change(&mut s, b, |r| {
        r.inputs[0].set(Span {
            from: 2,
            to: 15,
            gain: [0., 1.],
        })
    });
    let a = render(&s.p);
    assert_eq!(a[3], [0.03125, 0.]);
    change(&mut s, b, |r| {
        r.inputs[0].set(Span {
            from: 11,
            to: 12,
            gain: [0., 0.],
        })
    });
    let next = render(&s.p);
    for i in 0..96 {
        assert_eq!(next[i][1], test_signal()[i][1]);
        if i != 11 {
            assert!((next[i][0] - a[i][0]).abs() < 1e-7)
        }
    }
    assert_eq!(next[11], [0., -0.125]);
    assert!(s.undo());
    assert_eq!(render(&s.p), a);
    let rev = s.rev;
    let mut bad = s.p.blocks[&b].clone();
    bad.route_mut().unwrap().inputs[1].envelope = vec![Span {
        from: 0,
        to: 97,
        gain: [1., 1.],
    }];
    assert!(s.apply(Command::Edit(bad)).is_err());
    assert_eq!(s.rev, rev);
}

fn dir() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("Tracknest-pair-{}", Project::new().id));
    fs::create_dir(&path).unwrap();
    path
}

#[test]
fn project_upgrade_backup_autosave_cancel_and_stale_writer_preserve_prior_bytes() {
    let (mut s, b, _) = pair();
    let folder = dir();
    let path = folder.join("Stereo.nest");
    storage::save(&s.p, &path).unwrap();
    let old = fs::read(&path).unwrap();
    assert_eq!(&old[..8], b"TRACKN02");
    let p2 = storage::open(&path).unwrap();
    assert_eq!(render(&p2), test_signal());
    change(&mut s, b, |r| r.matrix = SWAPPED);
    storage::save(&s.p, &path).unwrap();
    let new = fs::read(&path).unwrap();
    assert_eq!(&new[..8], b"TRACKN03");
    let prev = storage::backup_path(&path);
    assert_eq!(fs::read(&prev).unwrap(), old);
    assert!(storage::save(&p2, &path).is_err());
    assert!(storage::save(&p2, &storage::autosave_path(&path)).is_err());
    assert!(storage::save_checked(&s.p, &path, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read(&path).unwrap(), new);
    assert_eq!(fs::read(&prev).unwrap(), old);
    let mut wrong = new.clone();
    wrong[..8].copy_from_slice(b"TRACKN02");
    fs::write(folder.join("Wrong.nest"), wrong).unwrap();
    assert!(storage::open(&folder.join("Wrong.nest")).is_err());
    let p3 = storage::open(&path).unwrap();
    assert_eq!(render(&p3), render(&s.p));
    let auto = storage::autosave_path(&path);
    storage::save(&p3, &auto).unwrap();
    assert_eq!(render(&storage::open(&auto).unwrap()), render(&s.p));
    storage::save(&p3, &path).unwrap();
    assert_eq!(fs::read(&prev).unwrap(), new);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn linked_and_forked_channel_data_survive_reopen_without_duplicating_source() {
    let (mut s, b, c) = pair();
    let linked = s
        .apply(Command::Copy {
            clip: c,
            at: BAR,
            deep: false,
        })
        .unwrap();
    change(&mut s, b, |r| r.matrix = SWAPPED);
    let separate = s
        .apply(Command::Copy {
            clip: c,
            at: 2 * BAR,
            deep: true,
        })
        .unwrap();
    let fork = s.p.clip(separate).unwrap().block;
    assert_ne!(b, fork);
    change(&mut s, fork, |r| {
        r.inputs[0].mute = true;
        r.inputs[1].set(Span {
            from: 7,
            to: 8,
            gain: [0.; 2],
        })
    });
    assert_eq!(s.p.clip(linked).unwrap().block, b);
    assert_eq!(isolated(&s.p, b)[3], [0., 0.375]);
    assert_eq!(isolated(&s.p, fork)[3], [0., 0.]);
    assert!(s.undo());
    assert_eq!(isolated(&s.p, fork), isolated(&s.p, b));
    assert!(s.redo());
    let folder = dir();
    let file = folder.join("Three placements.nest");
    storage::save(&s.p, &file).unwrap();
    let p = storage::open(&file).unwrap();
    assert_eq!(p.media.len(), 1);
    assert_eq!(p.blocks, s.p.blocks);
    assert_eq!(p.tracks, s.p.tracks);
    assert_eq!(isolated(&p, b)[7], [-0.25, 0.]);
    assert_eq!(isolated(&p, fork)[7], [0.; 2]);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn after_reopening_the_render_bounce_and_wav_exports_use_one_source_matrix() {
    let (mut s, b, c) = pair();
    let folder = dir();
    let file = folder.join("Routing.nest");
    change(&mut s, b, |r| r.matrix = [[0.25, 0.75], [1., 0.]]);
    storage::save(&s.p, &file).unwrap();
    let p = storage::open(&file).unwrap();
    let expect: Vec<_> = test_signal()
        .into_iter()
        .map(|[a, b]| [0.25 * a + 0.75 * b, a])
        .collect();
    assert_eq!(render(&p), expect);
    let bounced = formats::bounce(&p, p.clip(c).unwrap(), 0).unwrap();
    let mut reader = bounced.reader().unwrap();
    assert_eq!(reader.get(3).unwrap(), expect[3]);
    for (mode, leaf) in [
        (Output::Float, "Master.wav"),
        (Output::Stems, "Stems"),
        (Output::Blocks, "Blocks"),
        (Output::Explode, "Parts"),
    ] {
        let name = folder.join(leaf);
        formats::export(&p, &name, mode, 0, &AtomicBool::new(false)).unwrap();
        let wav = if mode == Output::Float {
            name
        } else {
            let manifest: Value =
                serde_json::from_slice(&fs::read(name.join("manifest.json")).unwrap()).unwrap();
            if mode != Output::Stems {
                assert_eq!(
                    manifest["files"][0]["source_region"]["routing"]["matrix"][0][1],
                    0.75
                );
            }
            name.join(manifest["files"][0]["file"].as_str().unwrap())
        };
        let mut reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.spec().channels, 2);
        let printed: Vec<_> = reader.samples::<f32>().map(|v| v.unwrap()).collect();
        assert_eq!(printed, expect.as_flattened(), "{leaf}");
    }
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn unprocessed_mono_keeps_original_pan_and_rejects_phantom_second_inputs() {
    let mut p = Project::new();
    let b = p
        .add_audio("Voice", Asset::mono(vec![0.25; 128], RATE).unwrap())
        .unwrap();
    let t = p.add_track(0, "Vocal").unwrap();
    p.place(t, b, 0).unwrap();
    let mut s = Session::from_project(p);
    let old = render(&s.p);
    change(&mut s, b, |r| r.inputs[0].invert = true);
    assert_eq!(render(&s.p)[1], old[1].map(|x| -x));
    assert!(request(&mut s, b, json!({"matrix":SWAPPED})).is_err());
    assert_eq!(s.p.blocks[&b].route().unwrap().matrix, DIRECT);
    assert_eq!(s.p.blocks[&b].route().unwrap().layout, Layout::Stereo);
}

fn channel_action(s: &mut Session, id: Id, action: Value) -> Result<Id> {
    let c: Command = serde_json::from_value(json!({"Channels":{"block":id,"action":action}}))
        .map_err(|e| e.to_string())?;
    s.apply(c)
}

#[test]
fn split_and_join_preserve_two_editable_inputs_and_each_contribution() {
    let (mut s, b, _) = pair();
    change(&mut s, b, |r| {
        r.matrix = [[0.25, -0.5], [0.75, 1.]];
        r.inputs[0].invert = true;
    });
    let before = s.p.blocks[&b].clone();
    let left = channel_action(&mut s, b, json!("Split")).unwrap();
    let right =
        *s.p.blocks
            .iter()
            .find(|(_, b)| b.route().unwrap().layout == Layout::RightPart)
            .unwrap()
            .0;
    assert!(s.undo());
    assert_eq!(s.p.blocks.len(), 1);
    assert!(s.redo());
    assert_eq!(s.p.blocks.len(), 3);
    assert_eq!(s.p.media.len(), 1);
    assert_eq!(s.p.tracks.len(), 1);
    assert_eq!(s.p.tracks[0].clips.len(), 1);
    let l = isolated(&s.p, left);
    let r = isolated(&s.p, right);
    assert_eq!(l[7], [0.; 2]);
    assert_eq!(r[3], [0.; 2]);
    let sum: Vec<[f32; 2]> = l
        .iter()
        .zip(r)
        .map(|(a, c)| [a[0] + c[0], a[1] + c[1]])
        .collect();
    assert_eq!(sum, render(&s.p));
    change(&mut s, right, |r| {
        r.inputs[1].set(Span {
            from: 7,
            to: 8,
            gain: [0.; 2],
        })
    });
    let joined = channel_action(&mut s, right, json!({"Join":left})).unwrap();
    assert_eq!(s.p.blocks[&b], before);
    let edited = isolated(&s.p, joined);
    for i in 0..edited.len() {
        assert_eq!(edited[i], if i == 7 { [0.; 2] } else { sum[i] })
    }
    change(&mut s, left, |r| r.inputs[0].mute = true);
    assert_eq!(edited, isolated(&s.p, joined));
    let mut trimmed = s.p.blocks[&left].clone();
    if let Kind::Audio { from, .. } = &mut trimmed.kind {
        *from = 5
    }
    s.apply(Command::Edit(trimmed)).unwrap();
    let count = s.p.blocks.len();
    assert!(channel_action(&mut s, right, json!({"Join":left})).is_err());
    assert_eq!(count, s.p.blocks.len());
    let folder = dir();
    let path = folder.join("Separate.nest");
    storage::save(&s.p, &path).unwrap();
    let p = storage::open(&path).unwrap();
    assert_eq!(p.blocks, s.p.blocks);
    assert_eq!(p.media.len(), 1);
    assert_eq!(isolated(&p, joined), edited);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn extraction_keeps_one_input_and_a_deliberate_mono_mix_cancels_antiphase() {
    let (mut s, b, _) = pair();
    let l = channel_action(&mut s, b, json!("ExtractLeft")).unwrap();
    let r = channel_action(&mut s, b, json!("ExtractRight")).unwrap();
    let m = channel_action(&mut s, b, json!("Downmix")).unwrap();
    let left = isolated(&s.p, l);
    let right = isolated(&s.p, r);
    let mono = isolated(&s.p, m);
    assert_eq!(left[7], [0.; 2]);
    assert_eq!(right[3], [0.; 2]);
    assert_eq!(mono[11], [0.; 2]);
    for o in 0..2 {
        for i in 0..96 {
            let [a, b] = test_signal()[i];
            assert!((left[i][o] - a * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
            assert!((right[i][o] - b * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
            assert!((mono[i][o] - (a + b) * 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        }
    }
    assert_eq!(render(&s.p), test_signal());
    assert_eq!(s.p.media.len(), 1);
    assert!(channel_action(&mut s, l, json!("Split")).is_err());
    assert!(channel_action(&mut s, l, json!({"Join":r})).is_err());
}

#[test]
fn gain_points_keep_range_edits_and_source_bytes_under_versioned_reopen() {
    let (mut s, b, _) = pair();
    let input = &s.p.media[s.p.blocks[&b].source().unwrap()];
    let fingerprint = input.hash().unwrap();
    let prior = render(&s.p);
    let folder = dir();
    let path = folder.join("Shaped.nest");
    storage::save(&s.p, &path).unwrap();
    let old = fs::read(&path).unwrap();
    let edit = json!({"inputs":[{"envelope":[{"from":3,"to":4,"gain":[0.5,0.5]}],
        "curve":[{"frame":11,"gain":0.0},{"frame":15,"gain":2.0}]},{}]});
    request(&mut s, b, edit)
        .expect("the channel stage should accept ordered native-frame gain points");
    let shaped = render(&s.p);
    assert!((shaped[3][0] - 0.375 * 0.5 * 8. / 11.).abs() < 1e-7);
    assert_eq!(shaped[11][0], 0.);
    assert_eq!(shaped[13][0], 0.25);
    for (v, orig) in shaped.iter().zip(&prior) {
        assert_eq!(v[1], orig[1]);
    }
    assert!(s.undo());
    assert_eq!(render(&s.p), prior);
    assert!(s.redo());
    storage::save(&s.p, &path).unwrap();
    assert_eq!(fs::read(storage::backup_path(&path)).unwrap(), old);
    let mut body = fs::read(&path).unwrap();
    assert_eq!(&body[..8], b"TRACKN04");
    let again = storage::open(&path).unwrap();
    assert_eq!(render(&again), shaped);
    assert_eq!(again.media.len(), 1);
    assert_eq!(again.media[&fingerprint].hash().unwrap(), fingerprint);
    assert_eq!(again.blocks[&b], s.p.blocks[&b]);
    let recovery = storage::autosave_path(&path);
    storage::save(&again, &recovery).unwrap();
    assert_eq!(render(&storage::open(&recovery).unwrap()), shaped);
    for wrong in [b"TRACKN02", b"TRACKN03", b"LOOPRM02"] {
        body[..8].copy_from_slice(wrong);
        let copy = folder.join("Wrong header.nest");
        fs::write(&copy, &body).unwrap();
        assert!(storage::open(&copy).is_err());
        assert_eq!(fs::read(&copy).unwrap(), body)
    }
    assert!(s.undo());
    storage::save(&s.p, &path).unwrap();
    assert_eq!(&fs::read(&path).unwrap()[..8], b"TRACKN02");
    assert_eq!(render(&storage::open(&path).unwrap()), prior);
}

#[test]
fn gain_points_refuse_invalid_bounds_levels_and_colliding_frames_atomically() {
    for points in [
        json!([{"frame":96,"gain":1.}]),
        json!([{"frame":3,"gain":0.1},{"frame":3,"gain":2.0}]),
        json!([{"frame":7,"gain":1.0},{"frame":2,"gain":1.0}]),
        json!([{"frame":1,"gain":-0.1}]),
        json!([{"frame":6,"gain":4.001}]),
    ] {
        let (mut s, id, _) = pair();
        let before = render(&s.p);
        assert!(request(&mut s, id, json!({"inputs":[{},{"curve":points}]})).is_err());
        assert!(!s.dirty() && s.rev == 0 && !s.can_undo());
        assert_eq!(render(&s.p), before);
    }
}

#[test]
fn gain_points_use_inclusive_endpoint_samples_and_compose_with_swap_and_resampling() {
    let (mut s, b, _) = pair();
    request(&mut s,b,json!({"inputs":[{"curve":[{"frame":0,"gain":0.0},{"frame":3,"gain":2.0},{"frame":95,"gain":0.25}]},{}],"matrix":[[0,1],[1,0]]})).unwrap();
    let a = &s.p.media[s.p.blocks[&b].source().unwrap()];
    let proc = s.p.blocks[&b].route().unwrap().processor(a).unwrap();
    assert_eq!(proc.frame([0.5, 0.1], 0), [0.1, 0.]);
    assert_eq!(proc.frame([0.5, 0.1], 3), [0.1, 1.]);
    assert_eq!(proc.frame([0.5, 0.1], 95), [0.1, 0.125]);
    let mut read = a.reader().unwrap();
    assert_eq!(proc.read(&mut read, 3.5, a.frames).unwrap(), [0., 0.375]);
    let mut mono = Session::new();
    let id = mono
        .p
        .add_audio("Last", Asset::mono(vec![0.3], 48000).unwrap())
        .unwrap();
    request(
        &mut mono,
        id,
        json!({"inputs":[{"curve":[{"frame":0,"gain":2.0}]},{}]}),
    )
    .unwrap();
    let b = &mono.p.blocks[&id];
    let a = &mono.p.media[b.source().unwrap()];
    let proc = b.route().unwrap().processor(a).unwrap();
    assert_eq!(proc.frame([0.3; 2], 0), [0.6; 2]);
}

#[test]
fn gain_points_follow_linked_placements_but_not_an_independent_definition() {
    use tracknest::channels::Point;
    let (mut s, b, c) = pair();
    let link = s
        .apply(Command::Copy {
            clip: c,
            at: BAR,
            deep: false,
        })
        .unwrap();
    change(&mut s, b, |v| {
        v.inputs[0].curve.push(Point {
            frame: 3,
            gain: 0.5,
        })
    });
    let copy = s
        .apply(Command::Copy {
            clip: c,
            at: 2 * BAR,
            deep: true,
        })
        .unwrap();
    let independent = s.p.clip(copy).unwrap().block;
    assert_eq!(s.p.clip(link).unwrap().block, b);
    assert_ne!(independent, b);
    assert_eq!(isolated(&s.p, b)[3][0], 0.1875);
    assert_eq!(isolated(&s.p, independent)[3][0], 0.1875);
    change(&mut s, b, |r| r.inputs[0].curve[0].gain = 0.);
    assert_eq!(isolated(&s.p, s.p.clip(link).unwrap().block)[3][0], 0.);
    assert_eq!(isolated(&s.p, independent)[3][0], 0.1875);
    let mut v = s.p.blocks[&b].clone();
    v.route_mut().unwrap().inputs[1].curve =
        (0..4097).map(|frame| Point { frame, gain: 1. }).collect();
    let rev = s.rev;
    assert!(s.apply(Command::Edit(v)).is_err());
    assert_eq!(s.rev, rev);
    let folder = dir();
    let path = folder.join("Curves.nest");
    storage::save(&s.p, &path).unwrap();
    let reopened = storage::open(&path).unwrap();
    assert_eq!(reopened.media.len(), 1);
    assert_eq!(reopened.blocks, s.p.blocks);
    assert_eq!(reopened.clip(link).unwrap().block, b);
    assert_eq!(reopened.clip(copy).unwrap().block, independent);
    assert_eq!(isolated(&reopened, b)[3][0], 0.);
    assert_eq!(isolated(&reopened, independent)[3][0], 0.1875);
}
