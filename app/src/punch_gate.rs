//! A dry vocal first, then backing, three stereo punches and one editable phrase.
use super::comp_gate::{add_backing, key, line, record, type_in};
use super::*;
use crate::{
    commands::Command,
    punch::{Lead, Punch},
};
use eframe::egui::Key;
use serde_json::{json, Value};
use std::f32::consts::FRAC_1_SQRT_2;

const HZ: u32 = 44100;
const IN: u64 = 90017;
const OUT: u64 = 240030;
const PERIOD: u64 = OUT - IN;
const START: u64 = 110003;
const ENDING: u64 = 214015;
const LENGTH: u64 = 384000;
const PARTIAL: usize = 49801;
const PIECES: [(u64, u64); 3] = [
    (0, START + 121),
    (START - 120, ENDING + 121),
    (ENDING - 120, LENGTH),
];

/// Independent source-clock arithmetic with a song-start lead-in.
fn sample(frame: u64) -> usize {
    (frame as f64 * f64::from(HZ) / 48000.).round() as usize
}
fn cuts() -> [usize; 4] {
    let at = |n| sample(IN + n * PERIOD) - sample(IN);
    [0, at(1), at(2), at(2) + PARTIAL]
}
fn generate() -> Vec<[f32; 2]> {
    let melody = line(HZ, true);
    let mut dry = Vec::new();
    for (i, pair) in cuts().windows(2).enumerate() {
        let level = [0.61, 0.83, 0.72][i];
        for n in 0..pair[1] - pair[0] {
            let at = sample(IN) + n;
            // Two intentionally distinct channels with a short time difference.
            dry.push([melody[at] * level, melody[at - 3 - i] * level * 0.89]);
        }
    }
    dry
}
fn sources(p: &Project, data: &[[f32; 2]], ids: &[Id]) -> Result<()> {
    need(
        ids.len() == 4,
        "Expected a main voice and three alternate passes",
    )?;
    for (i, pair) in cuts().windows(2).enumerate() {
        let c = p.clip(ids[1 + i]).ok_or("Missing recorded pass")?;
        let a = &p.media[p.blocks[&c.block].source().ok_or("Missing stereo source")?];
        need(
            c.mute
                && p.start(c) == IN
                && (a.rate, a.channels, a.frames) == (HZ, 2, (pair[1] - pair[0]) as u64),
            "A pass shifted, played or changed length",
        )?;
        let mut read = a.reader()?;
        for (j, v) in data[pair[0]..pair[1]].iter().enumerate() {
            need(
                read.get(j as u64)? == *v,
                "Punch changed a dry source frame",
            )?;
        }
    }
    Ok(())
}
fn perform(folder: &Path, window: &[f32], data: &[[f32; 2]]) -> Result<(Project, Vec<Id>, usize)> {
    let mut r = Rig::new(1280., 964.);
    r.frame(vec![]);
    r.frame(vec![]);
    need(
        r.app.session.p.blocks.is_empty() && r.app.session.p.tracks.is_empty(),
        "Start with a blank song",
    )?;
    r.app
        .session
        .apply(Command::Name("Morning Signal".into()))?;
    let main = record(&mut r, window, RATE, true)?;
    r.app.session.apply(Command::Tempo {
        at: BAR,
        bpm: 120000,
    })?;
    add_backing(&mut r.app.session)?;
    r.frame(vec![]);
    r.await_job()?;
    let rev = r.app.session.rev;
    let previous = r.app.session.p.tracks.clone();
    r.press("punch-open")?;
    r.app.checked_ports(device::Endpoints {
        input: "Generated duet".into(),
        input_channels: 2,
        input_rate: HZ,
        output: "Silent rehearsal".into(),
        output_channels: 2,
        binding: None,
        output_rate: RATE,
    });
    r.frame(vec![]);
    r.frame(vec![]);
    let rect = r.hit("punch-ruler")?;
    let pt = |f: f32| rect.left_center() + vec2(f * rect.width(), 0.);
    r.drag(pt(0.21), pt(0.65));
    r.press("punch-frames")?;
    type_in(&mut r, "punch-in", &IN.to_string())?;
    type_in(&mut r, "punch-out", &OUT.to_string())?;
    r.press("punch-more")?;
    r.press("punch-more")?;
    r.press("punch-backing")?;
    r.press("input-stereo")?;
    r.press("punch-preview")?;
    r.press("record-confirm")?;
    need(
        !r.app.active() && r.app.session.rev == rev,
        "Preparation must never open a stream during rehearsal",
    )?;
    r.screenshot(&folder.join("Choose range.png"))?;
    let range = Punch {
        from: IN,
        to: OUT,
        passes: 3,
        lead: Lead::Backing,
        main: Some(main),
    };
    let guide = device::rehearse_punch(&r.app.session, range, HZ, 257)?;
    let guide_count = ((IN + 3 * PERIOD) * u64::from(HZ)).div_ceil(u64::from(RATE)) as usize;
    need(
        guide.len() == guide_count && guide.iter().flatten().all(|v| v.is_finite()),
        "Unexpected rehearsal duration or level",
    )?;
    r.app.simulate_checked_take(data.as_flattened())?;
    r.frame(vec![]);
    r.frame(vec![]);
    r.hit("punch-progress-3")?;
    r.hit("simulated-input")?;
    r.screenshot(&folder.join("Third pass.png"))?;
    r.press("transport-play")?;
    r.await_job()?;
    let ids = r.app.selected().to_vec();
    need(
        !r.app.active()
            && r.app.session.rev == rev + 1
            && ids.first() == Some(&main)
            && r.app.notice().contains("partial"),
        "Stopping must preserve a partial third pass",
    )?;
    sources(&r.app.session.p, data, &ids)?;
    let recorded = r.app.session.p.tracks.clone();
    need(
        recorded.starts_with(&previous),
        "Original or backing changed",
    )?;
    r.screenshot(&folder.join("Recordings.png"))?;
    let take_file = folder.join("Morning Signal passes.nest");
    storage::save(&r.app.session.p, &take_file)?;
    let before = fs::read(&take_file).map_err(err)?;
    let opened = storage::open(&take_file)?;
    sources(&opened, data, &ids)?;
    need(opened.tracks == recorded, "Reopening changed the passes")?;
    // One comp action from the auto-selected stack. No separate search for takes.
    r.press("comp-open")?;
    r.frame(vec![]);
    r.press("comp-frames")?;
    let id = ids[2];
    let lane = r.hit(&format!("take-lane-{id}"))?;
    r.drag(
        lane.left_center() + vec2(35., 0.),
        lane.right_center() - vec2(35., 0.),
    );
    type_in(&mut r, "comp-from", &START.to_string())?;
    type_in(&mut r, "comp-to", &ENDING.to_string())?;
    r.press("comp-apply")?;
    r.frame(vec![]);
    r.screenshot(&folder.join("Punch comp.png"))?;
    r.press("comp-commit")?;
    r.frame(vec![]);
    need(r.app.session.rev == rev + 2, "The phrase did not commit")?;
    let result = r.app.session.p.tracks.clone();
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(r.app.session.p.tracks == recorded, "Undo lost a take")?;
    key(&mut r, Key::Z, Modifiers::COMMAND);
    need(
        r.app.session.p.tracks == previous && r.app.session.p.media.len() == 1,
        "Undo failed to restore the original",
    )?;
    key(&mut r, Key::Y, Modifiers::COMMAND);
    key(&mut r, Key::Y, Modifiers::COMMAND);
    need(
        r.app.session.p.tracks == result,
        "Redo changed the clip IDs",
    )?;
    let path = folder.join("Morning Signal punch.nest");
    storage::save(&r.app.session.p, &path)?;
    let mut reopened = Rig::new(1160., 740.);
    reopened.app.launch_file(path);
    reopened.await_job()?;
    let p = reopened.app.session.p;
    sources(&p, data, &ids)?;
    need(
        p.tracks == result
            && result.len() == 7
            && result[6].clips.len() == 3
            && p.clip(main).is_some_and(|c| c.mute)
            && p.media.len() == 4
            && fs::read(take_file).map_err(err)? == before,
        "A recording or placement changed during comping",
    )?;
    Ok((p, ids, guide_count))
}

// Independent expectation across the complete mono-to-stereo transition.
// Match a 5 ms overlap including the endpoints of each linear fade.
fn expected(i: usize, n: u64, main: &[f32], alt: &[[f32; 2]]) -> [f32; 2] {
    let (from, to) = PIECES[i];
    if !(from..to).contains(&n) {
        return [0.; 2];
    }
    let v = if i == 1 {
        let at = (n - IN) as f64 * f64::from(HZ) / 48000.;
        let j = at as usize;
        std::array::from_fn(|c| alt[j][c] + (alt[j + 1][c] - alt[j][c]) * at.fract() as f32)
    } else {
        [main[n as usize] * FRAC_1_SQRT_2; 2]
    };
    let before = if i == 0 {
        1.
    } else {
        ((n - from) as f32 / 240.).min(1.)
    };
    let after = if i == 2 {
        1.
    } else {
        ((to - n - 1) as f32 / 240.).min(1.)
    };
    v.map(|x| x * before * after)
}

fn check_file(path: &Path, piece: Option<usize>, main: &[f32], alt: &[[f32; 2]]) -> Result<f32> {
    let mut f = hound::WavReader::open(path).map_err(err)?;
    let (from, to) = piece.map_or((0, LENGTH), |i| PIECES[i]);
    need(
        f.duration() as u64 == to - from && f.spec().channels == 2 && f.spec().sample_rate == RATE,
        "Unexpected punch file length or layout",
    )?;
    let mut samples = f.samples::<f32>();
    let mut worst = 0f32;
    for n in from..to {
        let target = if let Some(i) = piece {
            expected(i, n, main, alt)
        } else {
            let a = expected(0, n, main, alt);
            let b = expected(1, n, main, alt);
            let c = expected(2, n, main, alt);
            [a[0] + b[0] + c[0], a[1] + b[1] + c[1]]
        };
        for want in target {
            let sample = samples.next().ok_or("Short file")?.map_err(err)?;
            let delta = (sample - want).abs();
            if !sample.is_finite() || delta > 0.000002 {
                return Err(format!("Pass mix mismatch at song frame {n} in {piece:?}. Got {sample}, expected {want}"));
            }
            worst = worst.max(delta);
        }
    }
    need(samples.next().is_none(), "Extra exported samples")?;
    Ok(worst)
}

pub(super) fn verify(folder: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let main = line(RATE, false);
    let data = generate();
    let (p, ids, guide_count) = perform(folder, &main, &data)?;
    let alt = &data[cuts()[1]..cuts()[2]];
    let cancel = AtomicBool::new(false);
    for (name, mode) in [
        ("Stems", Output::Stems),
        ("Blocks", Output::Blocks),
        ("Delivery.wav", Output::Master),
        ("Delivery.flac", Output::Flac),
    ] {
        let result = formats::export(&p, &folder.join(name), mode, 0, &cancel)?;
        if mode != Output::Blocks {
            need(result.frames == LENGTH, "Unexpected punch master duration")?;
        }
    }
    let track = &p.tracks[6];
    let mut error = check_file(
        &folder.join(format!("Stems/track-007-{}.wav", track.id)),
        None,
        &main,
        alt,
    )?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("Blocks/manifest.json")).map_err(err)?)
            .map_err(err)?;
    for (i, c) in track.clips.iter().enumerate() {
        let (start, end) = PIECES[i];
        let name = format!("item-{}-block-{}.wav", c.id, c.block);
        need(
            p.start(c) == start
                && c.span == Some(end - start)
                && manifest["files"].as_array().is_some_and(|items| {
                    items.iter().any(|f| {
                        f["file"] == name && f["start_frame"] == start && f["frames"] == end - start
                    })
                }),
            "Punch placement metadata changed",
        )?;
        error = error.max(check_file(
            &folder.join("Blocks").join(name),
            Some(i),
            &main,
            alt,
        )?);
    }
    let sum = accept::reconstruction(&p, &folder.join("Stems"), 0)?;
    Ok(
        json!({"rate":HZ,"from":IN,"to":OUT,"passes":ids.len()-1,"cuts":cuts(),"lead":IN,"guide_frames":guide_count,
        "partial_frames":PARTIAL,"dry_frames":data.len(),"source_frames_checked":true,"tempo":[96,120],"frames":LENGTH,"chosen_pass":2,
        "phrase":[START,ENDING],"pieces":PIECES,"tracks":p.tracks.len(),"media":p.media.len(),"sample_error":error,"stem_error":sum,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_rolls_from_one_input_keep_the_original_and_reopen_an_editable_comp() {
        let target =
            std::env::temp_dir().join(format!("Tracknest-punch-check-{}", Project::new().id));
        let v = verify(&target).unwrap_or_else(|e| panic!("{} {e}", target.display()));
        assert_eq!(v["passes"], 3);
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in [
                "Choose range.png",
                "Third pass.png",
                "Recordings.png",
                "Punch comp.png",
            ] {
                let dest = std::path::PathBuf::from(&folder).join(name);
                assert!(!dest.exists());
                fs::copy(target.join(name), dest).unwrap();
            }
            println!("{v}");
        }
        fs::remove_dir_all(target).unwrap();
    }
}
