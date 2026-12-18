//! Rehearse the transition twice using the same gestures as a new song.
//! Every voice and take here is synthesized in memory. No endpoint opens.
use super::comp_gate::{key, type_in};
use super::excerpt_gate::{deliver, manifest, wave};
use super::*;
use crate::{regions::Span, render::Excerpt};
use eframe::egui::Key;
use serde_json::{json, Value};
const NAME: &str = "Window Seat rehearsal";
const VIEWS: [&str; 3] = [
    "Rehearse a transition",
    "Prepare another take",
    "Print the passage",
];
const IN: u64 = 60075;
const OUT: u64 = 267884;
const N: u64 = OUT - IN;
const PRECISE: Excerpt = Excerpt {
    start: IN,
    end: OUT,
};
const BEATS: Span = Span::Beats {
    start: 2 * PPQ,
    end: 10 * PPQ,
};
const PASSES: u64 = 3;
fn photo(r: &mut Rig, dir: &Path, slot: usize) -> Result<()> {
    settle(r)?;
    need(
        !r.app.notice().contains(['\\', '/']) && !r.app.active(),
        "Check the screenshot for file paths or open endpoints",
    )?;
    r.screenshot(&dir.join(format!("{}.png", VIEWS[slot])))
}
fn save_marks(r: &mut Rig) -> Result<[Id; 2]> {
    let before = r.app.session.p.tracks.clone();
    let origin = r.hit("timeline-ruler")?.left_top() + vec2(0., 10.);
    r.drag(origin + vec2(42. * 2., 0.), origin + vec2(42. * 10., 0.));
    settle(r)?;
    r.hit("cycle-strip")?;
    type_in(r, "cycle-name", "Verse into the beat")?;
    press(r, "cycle-save", true)?;
    let first = r
        .app
        .session
        .p
        .regions()
        .first()
        .ok_or("No verse range")?
        .clone();
    need(first.span == BEATS, "A beat range lost its snap")?;
    press(r, "cycle-time", false)?;
    press(r, "cycle-frames", false)?;
    type_in(r, "cycle-in", &IN.to_string())?;
    type_in(r, "cycle-out", &OUT.to_string())?;
    type_in(r, "cycle-name", "Close on the line")?;
    press(r, "cycle-save", true)?;
    let second = r
        .app
        .session
        .p
        .regions()
        .get(1)
        .ok_or("No precise range")?
        .clone();
    need(
        second.span == PRECISE.into() && second.id != first.id,
        "Save new overwrote or rounded the range",
    )?;
    let compare = |p: &Project, end: u64| -> Result<()> {
        need(
            p.region(first.id) == Some(&first)
                && p.region(second.id) == Some(&second)
                && first.span.playable(p)? == Excerpt { start: 60000, end }
                && second.span.playable(p)? == PRECISE,
            "Tempo changes must move the beat range alone",
        )
    };
    compare(&r.app.session.p, 276000)?;
    edge_gate::tempo(r, 4., "96")?;
    compare(&r.app.session.p, 300000)?;
    key(r, Key::Z, Modifiers::COMMAND);
    settle(r)?;
    compare(&r.app.session.p, 276000)?;
    need(
        r.app.session.p.tracks == before,
        "Saving passages modified the arrangement",
    )?;
    Ok([first.id, second.id])
}
fn recall(r: &mut Rig, id: Id, expected: Excerpt) -> Result<Box<Project>> {
    press(r, "cycle-list", false)?;
    press(r, &format!("cycle-load-{id}"), false)?;
    r.hit("loop-active")?;
    r.hit("cycle-strip")?;
    press(r, "transport-play", false)?;
    need(
        r.app.silent_span.take() == Some(expected),
        "Play used the wrong loop after reopening",
    )?;
    r.app
        .silent_preview
        .take()
        .ok_or("Play did not prepare a passage".into())
}
fn rehearse(p: &Project, full: &[[f32; 2]]) -> Result<f32> {
    let expected = &full[IN as usize..OUT as usize];
    need(
        expected[0][0].abs() > 1e-7
            && expected[0] != full[IN as usize - 1]
            && expected[0] != full[OUT as usize],
        "Need distinguishable cut samples",
    )?;
    let monitor = device::rehearse_marked(p, PRECISE, RATE, 181, PASSES)?;
    need(
        monitor.len() == (PASSES * N) as usize
            && monitor
                .chunks_exact(expected.len())
                .all(|part| part == expected),
        "A repeat changed the dry sound, included Out or skipped In",
    )?;
    // Compare every output sample with an independent periodic interpolation.
    // Dividing the song into separately rounded passes loses phase at 44.1 kHz.
    let mut worst = 0f32;
    for (hz, size) in [(44100, 257), (96000, 511)] {
        let audio = device::rehearse_marked(p, PRECISE, hz, size, PASSES)?;
        let rate = u64::from(hz);
        need(
            audio.len() as u64 == (PASSES * N * rate).div_ceil(u64::from(RATE)),
            "The rehearsal drifted in length",
        )?;
        for (i, sample) in audio.iter().enumerate() {
            let at = (i as u64) * u64::from(RATE);
            let index = at / rate;
            let fraction = (at % rate) as f64 / rate as f64;
            let a = expected[(index % N) as usize];
            let b = expected[((index + 1) % N) as usize];
            for c in 0..2 {
                let v = f64::from(a[c]) * (1. - fraction) + f64::from(b[c]) * fraction;
                need(
                    sample[c].is_finite(),
                    "Invalid sample in a repeated passage",
                )?;
                worst = worst.max((f64::from(sample[c]) - v).abs() as f32);
            }
        }
    }
    need(worst < 1e-6, "A rate conversion drifted across the loop")?;
    Ok(worst)
}
fn print(r: &mut Rig, dir: &Path, expected: &[f32]) -> Result<f32> {
    press(r, "page-Export", false)?;
    press(r, "export-flac", false)?;
    need(
        r.hit("range-in").is_err(),
        "Opening a project changed the default delivery",
    )?;
    press(r, "range-arrange", false)?;
    press(r, "range-frames", false)?;
    press(r, "check-master", false)?;
    let info = r.app.current_check().ok_or("Master check unavailable")?;
    need(
        info.start_frame == IN && info.frames == N,
        "The master check measured a different range",
    )?;
    photo(r, dir, 2)?;
    for (mode, name) in [
        ("flac", "Delivery.flac"),
        ("wav", "Delivery.wav"),
        ("float", "Mix.wav"),
        ("stems", "Stems"),
    ] {
        press(r, &format!("export-{mode}"), false)?;
        deliver(r, dir, name)?;
    }
    let actual = wave(&dir.join("Mix.wav"))?;
    need(
        actual == expected,
        "The delivered mix diverged from the dry pass",
    )?;
    let stems = dir.join("Stems");
    let m = manifest(&stems)?;
    let parts = m["files"].as_array().ok_or("No stem manifest")?;
    need(
        parts.len() == 4
            && m["scope"]["start_frame"] == IN
            && m["scope"]["end_frame"] == OUT
            && m["scope"]["end_exclusive"] == true
            && m["tail_frames"] == 0,
        "Wrong files or stem timing",
    )?;
    let mut sum = vec![0f32; actual.len()];
    let mut returns = 0;
    for part in parts {
        let name = part["file"].as_str().ok_or("No stem filename")?;
        returns += usize::from(name == "return-delay.wav");
        let stem = wave(&stems.join(name))?;
        need(
            stem.len() == sum.len() && part["start_frame"] == IN && part["frames"] == N,
            "Missing sample at the edge of a stem",
        )?;
        for (a, b) in sum.iter_mut().zip(stem) {
            *a += b;
        }
    }
    let gain = crate::render::amp(r.app.session.p.master_db);
    let error = sum
        .into_iter()
        .zip(actual)
        .fold(0f32, |worst, (a, b)| worst.max((a * gain - b).abs()));
    need(
        error < 2e-6 && returns == 1,
        "Stems and return do not reconstruct the passage",
    )?;
    Ok(error)
}
fn punch(r: &mut Rig, dir: &Path) -> Result<()> {
    press(r, "page-Arrange", false)?;
    find_gate::action(r, "punch", "punch")?;
    press(r, "punch-arrange", false)?;
    press(r, "punch-frames", false)?;
    press(r, "punch-backing", false)?;
    r.app.checked_ports(device::Endpoints {
        input: "Generated guide".into(),
        output: "Silent rehearsal".into(),
        input_rate: RATE,
        input_channels: 1,
        output_rate: RATE,
        output_channels: 2,
        binding: None,
    });
    photo(r, dir, 1)?;
    let before = r.app.session.p.tracks.clone();
    let mut data = Vec::new();
    let mut hashes = Vec::new();
    for alt in [false, true] {
        let mut line = comp_gate::line(RATE, alt);
        line.truncate(N as usize);
        data.extend_from_slice(&line);
        hashes.push(Asset::mono(line, RATE)?.hash()?);
    }
    r.app.simulate_checked_take(&data)?;
    settle(r)?;
    let p = &r.app.session.p;
    need(
        r.app.selected().len() == 2 && p.tracks.starts_with(&before),
        "The completed pair replaced a track or lost a pass",
    )?;
    for (i, &id) in r.app.selected().iter().enumerate() {
        let c = p.clip(id).ok_or("Missing take")?;
        let b = &p.blocks[&c.block];
        need(
            p.start(c) == IN
                && b.audio_frames(p) == Some(N)
                && c.mute == (i == 1)
                && b.source() == Some(hashes[i].as_str()),
            "The punched voice was shifted, trimmed or reordered",
        )?;
    }
    r.hit("comp-open")?;
    r.hit("cycle-strip")?;
    key(r, Key::Z, Modifiers::COMMAND);
    settle(r)?;
    need(
        !r.app.session.dirty() && r.app.session.p.tracks == before,
        "One undo did not restore the untouched arrangement",
    )
}
pub(super) fn verify(dir: &Path) -> Result<Value> {
    fs::create_dir(dir).map_err(err)?;
    let (mut from_blank, ids, hash) = edge_gate::arrange(NAME, None)?;
    let names = save_marks(&mut from_blank)?;
    let file = dir.join(format!("{NAME}.nest"));
    storage::save(&from_blank.app.session.p, &file)?;
    let bytes = fs::read(&file).map_err(err)?;
    need(
        bytes.starts_with(b"TRACKN12"),
        "Missing named-range format marker",
    )?;
    drop(from_blank);
    let mut r = Rig::new(1320., 820.);
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    let p = &r.app.session.p;
    edge_gate::verify_song(p, ids, &hash)?;
    need(
        p.regions().len() == 2
            && p.region(names[0])
                .is_some_and(|v| v.name == "Verse into the beat" && v.span == BEATS)
            && p.region(names[1])
                .is_some_and(|v| v.name == "Close on the line" && v.span == PRECISE.into())
            && r.hit("loop-active").is_err()
            && r.hit("cycle-strip").is_err(),
        "Reopening lost or automatically armed a named passage",
    )?;
    let full = device::rehearse(p, RATE, 149)?;
    press(&mut r, "fit", false)?;
    find_gate::action(&mut r, "loop range", "loop-range")?;
    let verse = recall(
        &mut r,
        names[0],
        Excerpt {
            start: 60000,
            end: 276000,
        },
    )?;
    need(
        verse.tracks == r.app.session.p.tracks,
        "Loop selection changed the monitor mix",
    )?;
    photo(&mut r, dir, 0)?;
    let precise = recall(&mut r, names[1], PRECISE)?;
    let rate_error = rehearse(&precise, &full)?;
    let stem_error = print(&mut r, dir, full[IN as usize..OUT as usize].as_flattened())?;
    punch(&mut r, dir)?;
    need(
        fs::read(&file).map_err(err)? == bytes && !r.app.active(),
        "Reading or printing a range touched the project or an endpoint",
    )?;
    Ok(
        json!({"version":12,"start":IN,"end":OUT,"frames":N,"rate":RATE,"passes":PASSES,"clock_hz":[44100,48000,96000],"rate_error":rate_error,
        "tempo_frames":[0,120000,216000,336000],"beat_out":[276000,300000,276000],"recalled":2,"simulated_takes":2,"stem_error":stem_error,"stems":4,
        "monitor_matches":true,"dry_sha256":hash,"hardware":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rehearse_then_deliver_a_marked_transition_from_a_blank_song() {
        let scratch = crate::scratch::dir("repeat-a-line");
        let dir = scratch.join("Ranges");
        let report = verify(&dir).unwrap();
        assert_eq!(report["frames"], 207809);
        if let Some(out) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for name in VIEWS {
                let file = format!("{name}.png");
                fs::copy(dir.join(&file), Path::new(&out).join(file)).unwrap();
            }
            fs::write(
                Path::new(&out).join("range-check.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }
}
