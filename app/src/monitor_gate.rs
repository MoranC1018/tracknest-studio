//! Use actual monitor controls on the same synthetic song as the pan and send
//! tests. The two listening paths are compared with the exported stereo file.
use super::comp_gate::key;
use super::excerpt_gate::{deliver, wave};
use super::*;
use eframe::egui::Key;
use serde_json::{json, Value};

const VIEWS: [&str; 2] = ["Quiet start", "Check the guide in mono"];
fn shot(r: &mut Rig, folder: &Path, slot: usize) -> Result<()> {
    settle(r)?;
    need(
        !r.app.notice().contains(['\\', '/']) && !r.app.active(),
        "Unexpected path or endpoint in the monitor check",
    )?;
    r.screenshot(&folder.join(format!("{}.png", VIEWS[slot])))
}
fn proof(path: &Path, pcm: &[[f32; 2]]) -> Result<()> {
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            sample_format: hound::SampleFormat::Float,
            bits_per_sample: 32,
        },
    )
    .map_err(err)?;
    for value in pcm.as_flattened() {
        w.write_sample(*value).map_err(err)?;
    }
    w.finalize().map_err(err)
}
fn quiet(r: &mut Rig) -> Result<()> {
    settle(r)?;
    find_gate::action(r, "headphones", "monitor")?;
    r.hit("monitor-focused")?;
    for _ in 0..18 {
        key(r, Key::ArrowLeft, Modifiers::NONE);
    }
    press(r, "monitor-mute", false)?;
    r.hit("monitor-muted")?;
    Ok(())
}
pub(super) fn verify(folder: &Path, source: &Path) -> Result<Value> {
    fs::create_dir(folder).map_err(err)?;
    let mut compact = Rig::new(980., 640.);
    quiet(&mut compact)?;
    let bounds = compact.hit("monitor-window")?;
    for task in [
        "blank-record",
        "blank-pattern",
        "blank-beat",
        "blank-import",
    ] {
        need(
            !bounds.intersects(compact.hit(task)?),
            "A starter is covered by the monitor",
        )?;
    }
    shot(&mut compact, folder, 0)?;
    let mut r = Rig::new(1420., 850.);
    quiet(&mut r)?;
    let file = source.join("Side Street.nest");
    let before = fs::read(&file).map_err(err)?;
    r.app.launch_file(file.clone());
    settle(&mut r)?;
    r.hit("monitor-muted")?;
    let guide = r
        .app
        .session
        .p
        .tracks
        .iter()
        .find(|t| t.motion.pan.points.len() == 8)
        .ok_or("Expected automated guide")?
        .id;
    let original = serde_json::to_vec(&r.app.session.p).map_err(err)?;
    let reference = wave(&source.join("Mix.wav"))?;
    let (quiet, muted) = r.app.rehearse_monitor(211)?;
    need(
        !quiet.is_empty()
            && quiet.iter().all(|x| *x == [0.; 2])
            && muted.delivered_frames == 432000,
        "Mute leaked the mix or stopped the clock",
    )?;
    press(&mut r, "page-Mixer", false)?;
    press(&mut r, &format!("mix-lane-pan-{guide}"), false)?;
    press(&mut r, "fit", false)?;
    press(&mut r, "monitor", false)?;
    press(&mut r, "monitor-mono", false)?;
    press(&mut r, "monitor-mute", false)?;
    let (heard, health) = r.app.rehearse_monitor(480)?;
    let mut delta = 0f32;
    let mut peak = 0f32;
    let gain = 10_f64.powf(-18. / 20.);
    for (v, raw) in heard.iter().zip(reference.as_chunks::<2>().0) {
        let expected = ((f64::from(raw[0]) + f64::from(raw[1])) * 0.5 * gain) as f32;
        need(
            v[0] == v[1] && v[0].is_finite(),
            "Mono did not reach both ears",
        )?;
        delta = delta.max((expected - v[0]).abs());
        peak = peak.max(v[0].abs());
    }
    need(
        heard.len() * 2 == reference.len()
            && delta < 1.0e-7
            && peak > 0.003
            && health.callbacks == 900
            && health.delivered_frames == 432000
            && health.missing_frames == 0
            && health.invalid_frames == 0,
        "Listening level or transfer count changed",
    )?;
    proof(&folder.join("Mono check.wav"), &heard)?;
    proof(&folder.join("Muted check.wav"), &quiet)?;
    settle(&mut r)?;
    r.hit("monitor-last")?;
    shot(&mut r, folder, 1)?;
    press(&mut r, "monitor-mute", false)?;
    press(&mut r, "monitor", false)?;
    press(&mut r, "page-Export", false)?;
    press(&mut r, "export-tail", false)?;
    press(&mut r, "export-float", false)?;
    deliver(&mut r, folder, "Stereo print.wav")?;
    let identical = fs::read(folder.join("Stereo print.wav")).map_err(err)?
        == fs::read(source.join("Mix.wav")).map_err(err)?;
    need(
        identical
            && serde_json::to_vec(&r.app.session.p).map_err(err)? == original
            && fs::read(&file).map_err(err)? == before
            && !r.app.session.can_undo(),
        "Monitor settings changed export, history or source",
    )?;
    Ok(
        json!({"mono_db":-18,"max_error":delta,"peak":peak,"silenced":muted,"mono":health,"stereo_export_unchanged":identical,"hardware":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitor_both_ears_in_mono_then_export_original_stereo_under_mute() {
        let root = crate::scratch::dir("headphones");
        let source = root.join("Source");
        motion_gate::verify(&source).unwrap();
        let folder = root.join("Output");
        let report = verify(&folder, &source).unwrap();
        assert_eq!(report["mono"]["missing_frames"], 0);
        assert_eq!(
            wave(&folder.join("Muted check.wav")).unwrap(),
            vec![0.; 864000]
        );
        if let Some(out) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            for view in VIEWS {
                let name = format!("{view}.png");
                fs::copy(folder.join(&name), Path::new(&out).join(&name)).unwrap();
            }
            fs::write(
                Path::new(&out).join("monitor.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }
}
