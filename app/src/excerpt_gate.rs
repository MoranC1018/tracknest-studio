//! Continue the synthetic vocal-led performance from the saved punch project.
//! The only substituted interaction here is the native file chooser.
use super::comp_gate::{key, type_in};
use super::*;
use eframe::egui::Key;
use formats::Excerpt;
use serde_json::{json, Value};

const IN: u64 = 110003;
const OUT: u64 = 214015;
const N: u64 = OUT - IN;
const VIEWS: [&str; 3] = ["Selected take", "Measure passage", "Aligned passage"];

fn load_song(path: &Path, width: f32, height: f32) -> Result<(Rig, Id)> {
    let mut r = Rig::new(width, height);
    r.frame(vec![]);
    r.app.launch_file(path.to_owned());
    r.await_job()?;
    r.frame(vec![]);
    need(
        r.app.session.p.tracks.len() == 7,
        "Open Morning Signal after the punch comp",
    )?;
    let p = &r.app.session.p;
    let alt = p.tracks[4].clips[0].id;
    need(
        p.tracks[6].clips[1].block != p.tracks[4].clips[0].block
            && p.blocks[&p.tracks[6].clips[1].block].source()
                == p.blocks[&p.tracks[4].clips[0].block].source()
            && p.tracks[4].clips[0].mute,
        "Find the original second pass",
    )?;
    r.press("fit")?;
    r.frame(vec![]);
    let hit = format!("clip-{alt}");
    for _ in 0..7 {
        if r.hit(&hit).is_ok() {
            break;
        }
        r.wheel(r.hit("arrange-canvas")?.center(), -1.);
    }
    r.press(&hit)?;
    need(r.app.selected() == [alt], "Select just the second pass")?;
    r.press("page-Export")?;
    Ok((r, alt))
}
fn scope(r: &mut Rig) -> Result<()> {
    r.press("export-range")?;
    r.press("range-frames")?;
    type_in(r, "range-in", &IN.to_string())?;
    type_in(r, "range-out", &OUT.to_string())?;
    r.press("range-hear")?;
    need(!r.app.active(), "A silent range check opened a device")
}
fn shot(r: &mut Rig, folder: &Path, index: usize) -> Result<()> {
    need(
        !r.app.notice().contains(['\\', '/']),
        "Keep local paths out of the image",
    )?;
    let rect = r.hit("export-ready")?;
    need(
        rect.bottom() < r.screen.bottom() - 30. && rect.right() < r.screen.right(),
        "Destination is outside the visible page",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[index])))
}
pub(super) fn deliver(r: &mut Rig, folder: &Path, file: &str) -> Result<()> {
    let path = folder.join(file);
    r.hit("export-ready")?;
    r.app.export_to(path.clone());
    r.await_job()?;
    if !path.exists() {
        return Err(format!("Missing {file}. {}", r.app.notice()));
    }
    need(
        !r.app.active() && !r.app.session.dirty(),
        "Export edited the session or played through an endpoint",
    )
}
pub(super) fn manifest(dir: &Path) -> Result<Value> {
    serde_json::from_slice(&fs::read(dir.join("manifest.json")).map_err(err)?).map_err(err)
}
pub(super) fn wave(path: &Path) -> Result<Vec<f32>> {
    let mut f = hound::WavReader::open(path).map_err(err)?;
    let s = f.spec();
    need(
        s.channels == 2 && s.sample_rate == RATE && s.sample_format == hound::SampleFormat::Float,
        "Expected stereo float WAV",
    )?;
    f.samples::<f32>().map(|v| v.map_err(err)).collect()
}
fn pcm(path: &Path) -> Result<Vec<i32>> {
    let mut f = hound::WavReader::open(path).map_err(err)?;
    need(
        f.spec().bits_per_sample == 24 && f.spec().channels == 2 && f.spec().sample_rate == RATE,
        "Expected stereo PCM24 WAV",
    )?;
    f.samples::<i32>().map(|v| v.map_err(err)).collect()
}
fn selected(folder: &Path, path: &Path) -> Result<(Id, u64, f32)> {
    let (mut r, alt) = load_song(path, 1160., 840.)?;
    let p = r.app.session.p.clone();
    r.press("export-blocks")?;
    r.press("export-selected")?;
    r.press("export-tail")?;
    r.press("export-unmute")?;
    r.press("hear-item")?;
    shot(&mut r, folder, 0)?;
    deliver(&mut r, folder, "Alternate")?;
    need(
        p.tracks == r.app.session.p.tracks,
        "File override changed a placement",
    )?;
    let dir = folder.join("Alternate");
    let m = manifest(&dir)?;
    let items = m["files"].as_array().ok_or("Missing chosen takes")?;
    let [one] = items.as_slice() else {
        return Err("Expected one take".into());
    };
    need(
        m["scope"]["paths"] == json!([[alt]])
            && one["muted"] == true
            && one["rendered_muted"] == false
            && one["start_frame"] == 90017,
        "Alternate mute or alignment changed",
    )?;
    let printed = wave(&dir.join(one["file"].as_str().ok_or("Missing filename")?))?;
    let (q, w) = formats::preview_item(&p, &[vec![alt]], false, true)?;
    let heard = device::rehearse_excerpt(&q, w, 0, RATE, 181)?;
    let n = w.end - w.start;
    need(
        printed == heard.as_flattened() && heard.len() == n as usize && one["frames"] == n,
        "The clip audition differs from the selected file",
    )?;
    let c = p.clip(alt).ok_or("Pass missing")?;
    let source = &p.media[p.blocks[&c.block].source().ok_or("Source missing")?];
    let mut reader = source.reader()?;
    let mut worst = 0f32;
    let mut energy = 0f32;
    for (i, actual) in heard.iter().enumerate() {
        let at = i as f64 * 44100. / 48000.;
        let a = reader.get(at as u64)?;
        let b = reader.get((at as u64 + 1).min(source.frames - 1))?;
        for ch in 0..2 {
            let expected = a[ch] + (b[ch] - a[ch]) * at.fract() as f32;
            worst = worst.max((expected - actual[ch]).abs());
            energy = energy.max(actual[ch].abs());
        }
    }
    need(
        energy > 0.05 && worst < 0.000002,
        &format!("Alternate sample error {worst}, peak {energy}"),
    )?;
    Ok((alt, n, worst))
}
fn stems(folder: &Path, prior: &Path, project: &Project, master: &[f32]) -> Result<f32> {
    let dir = folder.join("Stems");
    let m = manifest(&dir)?;
    need(
        m["scope"]["start_frame"] == IN
            && m["scope"]["end_frame"] == OUT
            && m["scope"]["frames"] == N
            && m["tail_frames"] == 0
            && m["scope"]["end_exclusive"] == true,
        "Wrong stem time range",
    )?;
    let entries = m["files"].as_array().ok_or("Missing stem entries")?;
    need(
        entries.len() == 8,
        "Expected seven direct files and one return",
    )?;
    let mut sum = vec![0f32; master.len()];
    let mut wet = 0;
    for item in entries {
        let name = item["file"].as_str().ok_or("Missing stem name")?;
        let slice = wave(&dir.join(name))?;
        let full = wave(&prior.join("Stems").join(name))?;
        need(
            item["start_frame"] == IN
                && item["frames"] == N
                && slice == full[(2 * IN) as usize..(2 * OUT) as usize],
            "A stem diverged from the full song",
        )?;
        if name == "return-delay.wav" {
            need(
                slice[..1024].iter().any(|v| v.abs() > 1e-7),
                "Missing pre-roll in the return",
            )?;
            wet += 1;
        }
        for (left, right) in sum.iter_mut().zip(slice) {
            *left += right;
        }
    }
    let gain = crate::render::amp(project.master_db);
    let error = sum
        .iter()
        .zip(master)
        .fold(0f32, |worst, (a, b)| worst.max((a * gain - b).abs()));
    need(
        wet == 1 && error < 2e-6,
        "Direct files and wet return do not reconstruct the excerpt",
    )?;
    Ok(error)
}
pub(super) fn verify(folder: &Path, prior: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let file = prior.join("Morning Signal punch.nest");
    let before = fs::read(&file).map_err(err)?;
    let (alt, dry_frames, sample_error) = selected(folder, &file)?;
    let (mut r, _) = load_song(&file, 1240., 900.)?;
    r.press("export-flac")?;
    scope(&mut r)?;
    for _ in 0..72 {
        if r.hit("check-master-focus").is_ok() {
            break;
        }
        key(&mut r, Key::Tab, Modifiers::NONE);
        r.frame(vec![]);
    }
    r.hit("check-master-focus")?;
    key(&mut r, Key::Enter, Modifiers::NONE);
    r.await_job()?;
    let check = r.app.current_check().ok_or("Missing excerpt check")?;
    need(
        check.start_frame == IN
            && check.frames == N
            && check.peak_frame.is_some_and(|f| (IN..OUT).contains(&f)),
        "Measured a different interval",
    )?;
    shot(&mut r, folder, 1)?;
    deliver(&mut r, folder, "Phrase.flac")?;
    r.press("export-wav")?;
    deliver(&mut r, folder, "Phrase.wav")?;
    r.press("export-float")?;
    deliver(&mut r, folder, "Mix.wav")?;
    let master = wave(&folder.join("Mix.wav"))?;
    let p = &r.app.session.p;
    let heard = device::rehearse_excerpt(
        p,
        Excerpt {
            start: IN,
            end: OUT,
        },
        0,
        RATE,
        127,
    )?;
    need(
        heard.len() == N as usize && master == heard.as_flattened(),
        "The heard passage changed on export",
    )?;
    let expected = pcm(&prior.join("Delivery.wav"))?;
    let cut = pcm(&folder.join("Phrase.wav"))?;
    need(
        cut == expected[(2 * IN) as usize..(2 * OUT) as usize],
        "The 24-bit master changed in the passage",
    )?;
    let mut decoded =
        crate::decode::read(&folder.join("Phrase.flac"), &AtomicBool::new(false))?.reader()?;
    for (i, pair) in cut.as_chunks::<2>().0.iter().enumerate() {
        need(
            decoded.get(i as u64)?.map(|x| (x * 8388608.) as i32) == *pair,
            "The FLAC phrase differs from the 24-bit WAV",
        )?;
    }
    let (mut short, _) = load_song(&file, 980., 720.)?;
    short.press("export-stems")?;
    scope(&mut short)?;
    shot(&mut short, folder, 2)?;
    deliver(&mut short, folder, "Stems")?;
    let stem_error = stems(folder, prior, p, &master)?;
    need(
        fs::read(&file).map_err(err)? == before,
        "Export modified the saved project",
    )?;
    Ok(
        json!({"start":IN,"end":OUT,"frames":N,"tempo":[96,120],"stems":8,"wet":1,"stem_error":stem_error,
    "selected":alt,"source_start":90017,"dry_frames":dry_frames,"sample_error":sample_error,"measured":check,
    "pcm_match":true,"monitor_match":true,"source_preserved":true,"keyboard":true,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_saved_punch_session_delivers_one_take_and_a_measured_transition() {
        let target =
            std::env::temp_dir().join(format!("Tracknest-song-range-{}", Project::new().id));
        fs::create_dir(&target).unwrap();
        let punch = target.join("Punch");
        let dest = target.join("Excerpts");
        punch_gate::verify(&punch).unwrap();
        let v = verify(&dest, &punch).unwrap_or_else(|e| panic!("{} {e}", target.display()));
        if let Some(path) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for view in VIEWS {
                let file = format!("{view}.png");
                let to = std::path::PathBuf::from(&path).join(&file);
                assert!(!to.exists());
                fs::copy(dest.join(file), to).unwrap();
            }
            println!("{v}");
        }
        fs::remove_dir_all(target).unwrap();
    }
}
