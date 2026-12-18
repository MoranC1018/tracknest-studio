//! Offline bounces share exactly the renderer used for monitoring. Structural
//! exports intentionally exclude master processing and the count-in.
#[path = "lossless.rs"]
mod lossless;
#[path = "selection.rs"]
mod selection;
pub use crate::midi::{read_midi, write_midi};
pub use crate::render::Excerpt;
use crate::{
    project::*,
    render::Renderer,
    storage::{self, staged},
};
pub use selection::selected_bounds;
pub(crate) use selection::{bounds as clip_bounds, preview_item, selection_info, SelectionInfo};
use selection::{items, Selection};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Master,
    Flac,
    Float,
    /// Aligned master inputs, including outer buses and one wet return.
    Stems,
    /// Aligned post-track feeds, before bus processing, plus a reference return.
    TrackFeeds,
    Blocks,
    Explode,
}
#[derive(Default, Debug, Clone, Copy, serde::Serialize)]
pub struct Report {
    pub frames: u64,
    pub peak: f32,
    pub files: usize,
}
impl Report {
    fn observe(&mut self, s: [f32; 2]) -> Result<()> {
        for x in s {
            if !x.is_finite() {
                return Err("Render produced a non-finite sample".into());
            }
            self.peak = self.peak.max(x.abs())
        }
        Ok(())
    }
}
fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err("Export cancelled. The destination is unchanged.".into())
    } else {
        Ok(())
    }
}
/// Preserve the exact, dry input channels and original input sample rate when
/// an editing transaction could not retain it. Never run on an audio thread.
pub(crate) fn rescue_wave(audio: &Asset, path: &Path, cancel: &AtomicBool) -> Result<()> {
    if !(1..=2).contains(&audio.channels)
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        return Err("Choose a new WAV filename for this take.".into());
    }
    check(cancel)?;
    storage::stage_new(
        path,
        |f| {
            let mut w = hound::WavWriter::new(
                BufWriter::new(f),
                hound::WavSpec {
                    channels: audio.channels,
                    sample_rate: audio.rate,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )
            .map_err(err)?;
            let mut r = audio.reader()?;
            for frame in 0..audio.frames {
                if frame.is_multiple_of(4096) {
                    check(cancel)?;
                }
                let sample = r.get(frame)?;
                for &value in &sample[..audio.channels as usize] {
                    w.write_sample(value).map_err(err)?;
                }
            }
            w.finalize().map_err(err)
        },
        |tmp| {
            check(cancel)?;
            // Read the full staged WAV instead of accepting its header alone.
            let result = Asset::wav_checked(tmp, cancel)?;
            if result.stream(&mut std::io::sink(), cancel)?
                != audio.stream(&mut std::io::sink(), cancel)?
            {
                return Err(
                    "Saved samples differ from the original take. Choose another destination."
                        .into(),
                );
            }
            check(cancel)
        },
    )
}
type Writer = hound::WavWriter<BufWriter<File>>;
fn writer(file: File, frames: u64, float: bool) -> Result<Writer> {
    if frames == 0 || frames >= (u32::MAX as u64 - 128) / if float { 8 } else { 6 } {
        return Err("Empty or larger than a standard RIFF WAV. Shorten the arrangement.".into());
    }
    hound::WavWriter::new(
        BufWriter::new(file),
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: if float { 32 } else { 24 },
            sample_format: if float {
                hound::SampleFormat::Float
            } else {
                hound::SampleFormat::Int
            },
        },
    )
    .map_err(err)
}
fn checked_file(path: &Path, frames: u64) -> Result<()> {
    let w = hound::WavReader::open(path).map_err(err)?;
    if w.duration() as u64 != frames || w.spec().sample_rate != RATE || w.spec().channels != 2 {
        return Err("WAV verification failed".to_owned());
    }
    Ok(())
}
fn put(w: &mut Writer, s: [f32; 2]) -> Result<()> {
    for x in s {
        w.write_sample(x).map_err(err)?
    }
    Ok(())
}
/// The two integer masters share one deterministic TPDF dither pass.
struct Dither(u32);
impl Dither {
    /// Jump the same LCG by four draws per stereo frame. Exporting a
    /// passage renders the very same dither as cropping the full master.
    fn at(frame: u64) -> Self {
        let mut state = 41u32;
        let (mut mul, mut add) = (1664525u32, 1013904223u32);
        let mut draws = frame.wrapping_mul(4);
        while draws != 0 {
            if draws & 1 != 0 {
                state = state.wrapping_mul(mul).wrapping_add(add);
            }
            add = add.wrapping_mul(mul.wrapping_add(1));
            mul = mul.wrapping_mul(mul);
            draws >>= 1;
        }
        Self(state)
    }
    fn random(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f64 / 16777216.
    }
    fn convert(&mut self, sample: [f32; 2]) -> Result<[i32; 2]> {
        if sample.iter().any(|x| x.abs() >= 1.) {
            return Err(
                "The master reached 0 dBFS. Lower the master fader or export float WAV.".into(),
            );
        }
        Ok(sample.map(|x| {
            (x as f64 * 8_388_607. + self.random() - self.random())
                .round()
                .clamp(-8_388_608., 8_388_607.) as i32
        }))
    }
}
fn render_wav(mut r: Renderer, file: File, float: bool, cancel: &AtomicBool) -> Result<Report> {
    let mut report = Report {
        frames: r.end - r.cursor,
        files: 1,
        peak: 0.,
    };
    let mut wav = writer(file, report.frames, float)?;
    let mut dither = Dither::at(r.cursor);
    while r.cursor < r.end {
        if r.cursor.is_multiple_of(1024) {
            check(cancel)?
        }
        let sample = r.next_frame()?;
        report.observe(sample)?;
        if float {
            put(&mut wav, sample)?
        } else {
            for pcm in dither.convert(sample)? {
                wav.write_sample(pcm).map_err(err)?;
            }
        }
    }
    wav.finalize().map_err(err)?;
    check(cancel)?;
    Ok(report)
}
/// Keep the source timeline coordinates so tempo and percussion seeds survive isolation.
pub fn isolated_project(p: &Project, clip: &Placement) -> Result<Project> {
    let mut q = p.clone();
    q.master_db = 0.;
    q.legacy = false;
    q.tracks.clear();
    q.routing = Default::default();
    let t = q.add_track(0, "Block")?;
    let mut clip = clip.clone();
    clip.id = q.alloc();
    q.track_mut(t)?.clips.push(clip);
    q.validate()?;
    Ok(q)
}
pub fn bounce(p: &Project, clip: &Placement, tail: u64) -> Result<Asset> {
    let q = isolated_project(p, clip)?;
    let mut r = Renderer::isolated(&q, tail)?;
    if r.end - r.cursor > RATE as u64 * 1200 {
        return Err("For a bounce longer than 20 minutes use block export".into());
    }
    let mut buf = vec![[0.; 2]; (r.end - r.cursor) as usize];
    r.fill(&mut buf)?;
    Asset::pcm(buf, RATE, 2)
}
fn stems(
    p: &Project,
    folder: &Path,
    tail: u64,
    span: Option<Excerpt>,
    cancel: &AtomicBool,
    entries: &mut Vec<Value>,
    mode: Output,
) -> Result<Report> {
    enum Tap {
        Track(usize),
        Bus(usize),
        Wet,
    }
    let mut r = prepare(p, span, tail, cancel)?;
    let offset = r.cursor;
    let frames = r.end - offset;
    let feeds = mode == Output::TrackFeeds;
    let mut writers = vec![];
    let mut file_for = |tap, file: String, mut entry: Value| -> Result<()> {
        check(cancel)?;
        let stream = writer(
            File::create_new(folder.join(&file)).map_err(err)?,
            frames,
            true,
        )?;
        entry["file"] = json!(file);
        entry["start_frame"] = json!(offset);
        entry["frames"] = json!(frames);
        entries.push(entry);
        writers.push((tap, stream));
        Ok(())
    };
    for (i, t) in p.tracks.iter().enumerate() {
        if !feeds && p.output(t.id).is_some() {
            continue;
        }
        let role = if feeds {
            "track before song buses"
        } else {
            "post-fader direct"
        };
        file_for(
            Tap::Track(i),
            format!("track-{:03}-{}.wav", i + 1, t.id),
            json!({"track":t.id,"name":t.name,"role":role}),
        )?;
    }
    if !feeds {
        // Printing a child in addition to its parent would add it twice.
        for (i, b) in p.buses().iter().enumerate() {
            if p.output(b.id).is_none() {
                file_for(
                    Tap::Bus(i),
                    format!("bus-{:03}-{}.wav", i + 1, b.id),
                    json!({"bus":b.id,"name":b.name,"role":"post-fader bus to master"}),
                )?;
            }
        }
    }
    let role = if feeds {
        "wet return, reference only"
    } else {
        "wet return, add once"
    };
    let wet_name = if p.custom_effects() {
        "return-effects.wav"
    } else {
        "return-delay.wav"
    };
    file_for(Tap::Wet, wet_name.into(), json!({"role":role}))?;
    let mut report = Report {
        frames,
        files: writers.len(),
        peak: 0.,
    };
    while r.cursor < r.end {
        if r.cursor.is_multiple_of(1024) {
            check(cancel)?
        }
        r.next_frame()?;
        for (tap, w) in &mut writers {
            let sample = match tap {
                Tap::Track(i) => r.direct[*i],
                Tap::Bus(i) => r.bus_out[*i],
                Tap::Wet => r.wet,
            };
            report.observe(sample)?;
            put(w, sample)?;
        }
    }
    for ((_, w), entry) in writers.into_iter().zip(entries.iter()) {
        w.finalize().map_err(err)?;
        checked_file(&folder.join(entry["file"].as_str().unwrap()), frames)?;
    }
    Ok(report)
}

fn blocks(
    p: &Project,
    folder: &Path,
    explode: bool,
    selection: Option<Selection<'_>>,
    tail: u64,
    cancel: &AtomicBool,
    entries: &mut Vec<Value>,
) -> Result<Report> {
    let mut report = Report::default();
    for item in items(p, explode, selection.map(|v| v.paths))? {
        check(cancel)?;
        let c = &item.clip;
        let b = &p.blocks[&c.block];
        let file = format!(
            "item-{}-block-{}.wav",
            item.path
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("-"),
            b.id
        );
        let actual = item.printed(selection.is_some_and(|s| s.include_muted));
        let q = isolated_project(p, &actual)?;
        let r = Renderer::isolated(&q, tail)?;
        let start = r.cursor;
        let path = folder.join(&file);
        let one = render_wav(r, File::create_new(&path).map_err(err)?, true, cancel)?;
        checked_file(&path, one.frames)?;
        report.frames += one.frames;
        report.peak = report.peak.max(one.peak);
        report.files += 1;
        let source_region = match &b.kind {
            Kind::Audio {
                source,
                from,
                to,
                speed,
                channels,
                ..
            } => Some(json!({
                "start_frame":from,"end_frame_exclusive":to,"sample_rate":p.media[source].rate,
                "speed":speed,"source_channels":p.media[source].channels,"routing":channels
            })),
            _ => None,
        };
        let mut entry = json!({
            "file":file,"name":b.name,"definition":b.id,"placements":item.path,"tracks":item.tracks,
            "start_tick":p.tick(start),"start_frame":start,"frames":one.frames,"tempo_bpm":p.bpm(p.tick(start)),
            "source_region":source_region,
            "placement_trim":{"offset":c.offset,"span":c.span,"unit":if b.is_audio(){"project_frames"}else{"ticks"}},
            "muted":c.mute,"gain_db":c.gain,"pan":c.pan
        });
        if let Kind::Audio {
            elastic: Some(map), ..
        } = &b.kind
        {
            entry["source_region"]["time_pitch"] = json!(map.settings());
        }
        if let Some(noise) = b.noise() {
            entry["source_region"]["noise_reduction"] = json!({
                "unit":"native source frames", "inputs":noise.profiles
            });
        }
        if selection.is_some() || item.parent_muted {
            entry["parent_muted"] = json!(item.parent_muted);
            entry["rendered_muted"] = json!(actual.mute);
        }
        entry["fade_in_frames"] = json!(c.fade_in);
        entry["fade_out_frames"] = json!(c.fade_out);
        entries.push(entry);
    }
    if entries.is_empty() {
        return Err("No placed blocks to export".into());
    }
    Ok(report)
}
fn validate_output(p: &Project, tail: u64, cancel: &AtomicBool) -> Result<()> {
    p.validate()?;
    check(cancel)?;
    if p.offline_count() > 0 {
        return Err("Restore offline media before exporting".into());
    }
    if p.tracks.iter().all(|t| t.clips.is_empty()) {
        return Err("Drag a block onto a track before exporting".into());
    }
    if tail > RATE as u64 * 60 {
        return Err("Tail exceeds one minute".into());
    }
    Ok(())
}
/// Device-free, pre-dither master reading. None means silence or no complete
/// gated loudness window. A measured peak is never replaced by a target.
#[derive(Clone, Debug, serde::Serialize)]
pub struct MasterCheck {
    /// All reported positions are absolute song frames, including in excerpts.
    pub start_frame: u64,
    pub frames: u64,
    pub peak_frame: Option<u64>,
    pub first_clip: Option<u64>,
    #[serde(skip)]
    pub overview: std::sync::Arc<[[f32; 2]]>,
    pub lufs: Option<f64>,
    pub sample_dbfs: Option<f64>,
    pub true_dbtp: Option<f64>,
}

pub fn measure_master(p: &Project, tail: u64, cancel: &AtomicBool) -> Result<MasterCheck> {
    measure(p, None, tail, cancel)
}

pub fn measure_range(
    p: &Project,
    span: Excerpt,
    tail: u64,
    cancel: &AtomicBool,
) -> Result<MasterCheck> {
    measure(p, Some(span), tail, cancel)
}

fn prepare(p: &Project, span: Option<Excerpt>, tail: u64, cancel: &AtomicBool) -> Result<Renderer> {
    let Some(w) = span else {
        return Renderer::new(p, tail);
    };
    let mut r = Renderer::excerpt(p, w, tail)?;
    while r.cursor < w.start {
        check(cancel)?;
        r.seek_forward((r.cursor + 1024).min(w.start))?;
    }
    check(cancel)?;
    Ok(r)
}

fn measure(
    p: &Project,
    span: Option<Excerpt>,
    tail: u64,
    cancel: &AtomicBool,
) -> Result<MasterCheck> {
    use ebur128::{EbuR128, Mode};
    validate_output(p, tail, cancel)?;
    let mut render = prepare(p, span, tail, cancel)?;
    let start_frame = render.cursor;
    let frames = render.end - start_frame;
    let mut meter =
        EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK | Mode::HISTOGRAM).map_err(err)?;
    let points = frames.clamp(1, 1536);
    let mut waveform = vec![[0f32; 2]; points as usize];
    let mut maximum = 0f32;
    let mut peak_frame = None;
    let mut first_clip = None;
    let mut buf = [[0.; 2]; 2048];
    while render.cursor < render.end {
        check(cancel)?;
        let len = buf.len().min((render.end - render.cursor) as usize);
        render.fill(&mut buf[..len])?;
        let stereo = buf[..len].as_flattened();
        if stereo.iter().any(|x| !x.is_finite()) {
            return Err("Cannot measure a non-finite sample".into());
        }
        let start = render.cursor - len as u64;
        for (i, frame) in buf[..len].iter().enumerate() {
            let pos = start + i as u64;
            let bin = &mut waveform[((pos - start_frame) * points / frames) as usize];
            bin[0] = bin[0].min(frame[0]).min(frame[1]);
            bin[1] = bin[1].max(frame[0]).max(frame[1]);
            let value = frame[0].abs().max(frame[1].abs());
            if value > maximum {
                maximum = value;
                peak_frame = Some(pos);
                if value >= 1. && first_clip.is_none() {
                    first_clip = Some(pos);
                }
            }
        }
        meter.add_frames_f32(stereo).map_err(err)?;
    }
    let loud = meter.loudness_global().map_err(err)?;
    // Finish the interpolation filter at a hard cut. These samples do not
    // contribute to integrated loudness or the measured frame count.
    meter.add_frames_f32(&[0.; 256]).map_err(err)?;
    let peak = |v: f64| (v > 0. && v.is_finite()).then(|| 20. * v.log10());
    let sample = meter
        .sample_peak(0)
        .map_err(err)?
        .max(meter.sample_peak(1).map_err(err)?);
    let tp = meter
        .true_peak(0)
        .map_err(err)?
        .max(meter.true_peak(1).map_err(err)?);
    check(cancel)?;
    Ok(MasterCheck {
        start_frame,
        frames,
        peak_frame,
        first_clip,
        overview: waveform.into(),
        lufs: loud.is_finite().then_some(loud),
        sample_dbfs: peak(sample),
        true_dbtp: peak(tp),
    })
}

pub fn export(
    p: &Project,
    dest: &Path,
    mode: Output,
    tail: u64,
    cancel: &AtomicBool,
) -> Result<Report> {
    deliver(p, dest, mode, tail, cancel, Scope::Song)
}

enum Scope<'a> {
    Song,
    Window(Excerpt),
    Items(Selection<'a>),
}

/// Export a passage of the song mix, or the same passage on every stem.
pub fn export_range(
    p: &Project,
    dest: &Path,
    mode: Output,
    span: Excerpt,
    tail: u64,
    cancel: &AtomicBool,
) -> Result<Report> {
    if matches!(mode, Output::Blocks | Output::Explode) {
        return Err("Choose a master or aligned stems to export a time range.".into());
    }
    deliver(p, dest, mode, tail, cancel, Scope::Window(span))
}

/// Print only the chosen occurrences as reusable WAVs. An explicit override
/// applies to the rendered items, never to the internal mix of an intact group.
pub fn export_selected(
    p: &Project,
    dest: &Path,
    mode: Output,
    paths: &[Vec<Id>],
    include_muted: bool,
    tail: u64,
    cancel: &AtomicBool,
) -> Result<Report> {
    if !matches!(mode, Output::Blocks | Output::Explode) {
        return Err(
            "Select Blocks and groups or Constituent blocks to print selected clips.".into(),
        );
    }
    deliver(
        p,
        dest,
        mode,
        tail,
        cancel,
        Scope::Items(Selection {
            paths,
            include_muted,
        }),
    )
}

/// A fixed send alone does not describe a track with active automation.
/// Walk placed groups by definition id once. Unplaced library groups stay
/// private and repeated instances never multiply the size of the curve data.
fn mix_automation(p: &Project, cancel: &AtomicBool) -> Result<Option<Value>> {
    let bus_moves = p
        .buses()
        .iter()
        .any(|b| !b.volume.empty() || !b.motion.empty());
    if !bus_moves && p.all_tracks().all(|t| t.motion.empty()) {
        return Ok(None);
    }
    let mut added = bus_moves;
    let mut scopes = vec![0];
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = serde_json::Map::new();
    while let Some(scope) = scopes.pop() {
        check(cancel)?;
        for t in p
            .tracks_in(scope)
            .ok_or("A group referenced by the mix is missing.")?
        {
            for placement in &t.clips {
                let block = placement.block;
                if matches!(
                    p.blocks.get(&block).map(|b| &b.kind),
                    Some(Kind::Group { .. })
                ) && seen.insert(block)
                {
                    scopes.push(block)
                }
            }
            if !t.volume.empty() || !t.motion.empty() {
                added |= !t.motion.empty();
                rows.insert(
                    t.id.to_string(),
                    json!({
                        "group":(scope!=0).then_some(scope),
                        "fixed_pan":t.mix.pan, "fixed_send":t.mix.send, "fixed_db":t.mix.db,
                        "volume":t.volume,"motion":t.motion
                    }),
                );
            }
        }
    }
    Ok(added.then(||json!({
        "tracks":rows,
        "timebase":"Ticks from song start, or from each occurrence of the listed group. Ranges preserve original ticks.",
        "controls":"Volume multiplies fader gain. Active pan and delay replace fixed values and hold the first and last points. Bypass keeps the fixed control.",
        "print":"Track files include track moves. Bus moves in routing apply to final bus files. The wet return already includes send changes."
    })))
}

fn deliver(
    p: &Project,
    dest: &Path,
    mode: Output,
    tail: u64,
    cancel: &AtomicBool,
    scope: Scope<'_>,
) -> Result<Report> {
    validate_output(p, tail, cancel)?;
    let (selection, span) = match scope {
        Scope::Song => (None, None),
        Scope::Items(s) => (Some(s), None),
        Scope::Window(w) => (None, Some(w)),
    };
    if matches!(mode, Output::Master | Output::Float | Output::Flac) {
        let r = prepare(p, span, tail, cancel)?;
        let frames = r.end - r.cursor;
        let mut result = Report::default();
        staged(
            dest,
            |file| {
                result = if mode == Output::Flac {
                    lossless::render(r, file, cancel)?
                } else {
                    render_wav(r, file, mode == Output::Float, cancel)?
                };
                Ok(())
            },
            |tmp| {
                if mode == Output::Flac {
                    lossless::verify(tmp, frames, cancel)?
                } else {
                    checked_file(tmp, frames)?;
                }
                check(cancel)
            },
        )?;
        return Ok(result);
    }
    if dest.try_exists().map_err(err)? {
        return Err("Choose a new folder name to preserve earlier exports".into());
    }
    let folder = storage::stage_path(dest);
    fs::create_dir(&folder).map_err(err)?;
    let done = (|| -> Result<Report> {
        let mut entries = vec![];
        let aligned = matches!(mode, Output::Stems | Output::TrackFeeds);
        let report = if aligned {
            stems(p, &folder, tail, span, cancel, &mut entries, mode)?
        } else {
            blocks(
                p,
                &folder,
                mode == Output::Explode,
                selection,
                tail,
                cancel,
                &mut entries,
            )?
        };
        let policy=match mode{
    Output::TrackFeeds=>"Remix source tracks after their own faders and before song buses. Bus effects and bus mutes are excluded. The wet return is a separate reference. These files need not sum to the mix.",
    Output::Stems if !p.buses().is_empty()=>"Sum the direct master inputs, outer buses and one wet return. Then apply the master gain. Bus processing is included. Legacy session saturation and fades are excluded.",
    Output::Stems=>"Sum the aligned direct tracks and one wet return, then apply the master gain. Legacy session saturation and fades are excluded.",
    Output::Explode=>"Individual placements before track processing. Parent placement mutes apply unless explicitly overridden. Parent group processing is excluded.",
    _=>"Individual placements before track processing. Groups include their own child mix and wet send."
  };
        let mut manifest = json!({"version":2,"session":p.name,"session_id":p.id.to_string(),"sample_rate":RATE,"ppq":PPQ,"tempo_millibpm":p.tempos,"master_db":p.master_db,"policy":policy,"tail_frames":tail,"format":"stereo WAV 32-bit float","files":entries});
        if let Some(choice) = selection {
            manifest["version"] = json!(3);
            manifest["scope"] = json!({"kind":"placements","paths":choice.paths,"include_muted":choice.include_muted});
        }
        if let Some(w) = span {
            manifest["version"] = json!(3);
            manifest["scope"] = json!({"kind":"range","start_frame":w.start,"end_frame":w.end,"frames":report.frames,"end_exclusive":true});
        }
        let motion = if aligned {
            mix_automation(p, cancel)?
        } else {
            None
        };
        if aligned && (motion.is_some() || !p.buses().is_empty() || mode == Output::TrackFeeds) {
            manifest["version"] = json!(if motion.is_some() { 5 } else { 4 });
            manifest["mode"] = json!(if mode == Output::TrackFeeds {
                "track-feeds"
            } else {
                "master-inputs"
            });
            manifest["return_db"] = json!(p.return_db);
            manifest["routing"] = json!(p.routing);
            let fixed = if let Some(data) = motion {
                manifest["automation"] = data;
                "fixed_track_sends"
            } else {
                "track_sends"
            };
            manifest[fixed] = Value::Object(
                p.tracks
                    .iter()
                    .map(|t| (t.id.to_string(), json!(t.mix.send)))
                    .collect(),
            );
        }
        if p.custom_effects() {
            manifest["version"] = json!(6);
            manifest["effects"] = json!(p.effects);
            manifest["return_db"] = json!(p.return_db);
            manifest["fixed_sends"] = Value::Object(
                p.all_tracks()
                    .map(|t| (t.id, t.mix))
                    .chain(p.buses().iter().map(|b| (b.id, b.mix)))
                    .map(|(id, m)| (id.to_string(), json!({"delay":m.send,"reverb":m.reverb})))
                    .collect(),
            );
        }
        let chorus: serde_json::Map<String, Value> = p
            .chorus_settings()
            .map(|(id, settings)| (id.to_string(), json!(settings)))
            .collect();
        if !chorus.is_empty() {
            manifest["version"] = json!(7);
            manifest["chorus"] = Value::Object(chorus);
        }
        let mut m = File::create_new(folder.join("manifest.json")).map_err(err)?;
        m.write_all(&serde_json::to_vec_pretty(&manifest).map_err(err)?)
            .map_err(err)?;
        m.sync_all().map_err(err)?;
        drop(m);
        check(cancel)?;
        fs::rename(&folder, dest).map_err(err)?;
        Ok(report)
    })();
    if done.is_err() {
        let _ = fs::remove_dir_all(&folder);
    }
    done
}

#[cfg(test)]
mod lossless_tests {
    use super::*;
    use crate::decode;

    fn short_mix(n: usize) -> Project {
        let mut p = Project::new();
        let track = p.add_track(0, "Take").unwrap();
        let audio = Asset::pcm(
            (0..n)
                .map(|i| {
                    let x = i as f32;
                    [(x * 0.017).sin() * 0.4, (x * 0.029).cos() * 0.326]
                })
                .collect(),
            RATE,
            2,
        )
        .unwrap();
        let take = p.add_audio("Stereo guide", audio).unwrap();
        p.place(track, take, 0).unwrap();
        p.refresh_locks(&Project::new());
        p
    }

    #[test]
    fn lossless_export_matches_wav_to_the_last_dithered_sample() {
        let cancel = AtomicBool::new(false);
        // One short block, one full block, a one-sample final block and frame number 128.
        for (len, tail) in [(13, 0), (4096, 0), (4097, 0), (4096 * 128 + 137, 73)] {
            let p = short_mix(len);
            let folder = crate::scratch::dir("lossless");
            let wav = folder.join("Mix.wav");
            let flac = folder.join("Mix.flac");
            let a = export(&p, &wav, Output::Master, tail, &cancel).unwrap();
            let b = export(&p, &flac, Output::Flac, tail, &cancel).unwrap();
            assert_eq!(a.frames, len as u64 + tail);
            assert_eq!((a.frames, a.peak, a.files), (b.frames, b.peak, b.files));
            let raw = fs::read(&flac).unwrap();
            assert_eq!(&raw[..4], b"fLaC");
            assert_ne!(&raw[26..42], &[0u8; 16]);
            if len > 500000 {
                assert!((raw.len() as u64) < fs::metadata(&wav).unwrap().len());
            }
            let decoded = decode::read(&flac, &cancel).unwrap();
            assert_eq!(
                (decoded.rate, decoded.channels, decoded.frames),
                (RATE, 2, a.frames)
            );
            let mut reader = decoded.reader().unwrap();
            let mut expected = hound::WavReader::open(&wav).unwrap();
            let mut samples = expected.samples::<i32>();
            for i in 0..a.frames {
                for x in reader.get(i).unwrap() {
                    assert_eq!(
                        (x * 8388608.) as i32,
                        samples.next().unwrap().unwrap(),
                        "frame {i} of {len}"
                    );
                }
            }
            assert!(samples.next().is_none());
            let mut broken = raw;
            broken[28] ^= 0x80;
            let damaged = folder.join("Damaged.flac");
            fs::write(&damaged, broken).unwrap();
            assert!(decode::read(&damaged, &cancel).is_err());
            assert!(lossless::verify(&damaged, a.frames, &cancel).is_err());
        }
    }

    #[test]
    fn an_excerpt_decodes_to_the_same_pcm_as_the_full_master_at_its_original_offset() {
        let root = std::env::temp_dir().join(format!("Tracknest-aligned-{}", Project::new().id));
        fs::create_dir(&root).unwrap();
        let p = short_mix(30017);
        let full = root.join("Song.wav");
        let stop = AtomicBool::new(false);
        export(&p, &full, Output::Master, 0, &stop).unwrap();
        let pcm = hound::WavReader::open(full)
            .unwrap()
            .samples::<i32>()
            .map(|v| v.unwrap())
            .collect::<Vec<_>>();
        for span in [
            Excerpt {
                start: 7058,
                end: 23801,
            },
            Excerpt {
                start: 30016,
                end: 30017,
            },
        ] {
            let file = root.join("Passage.flac");
            export_range(&p, &file, Output::Flac, span, 0, &stop).unwrap();
            let decoded = decode::read(&file, &stop).unwrap();
            assert_eq!(decoded.frames, span.end - span.start);
            let mut reader = decoded.reader().unwrap();
            for i in 0..decoded.frames {
                let k = 2 * (span.start + i) as usize;
                assert_eq!(
                    reader.get(i).unwrap().map(|x| (x * 8388608.) as i32),
                    pcm[k..k + 2]
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_and_overloaded_flac_leave_the_destination_alone() {
        let mut p = short_mix(32769);
        let folder = crate::scratch::dir("keep-master");
        let dest = folder.join("Preserved.flac");
        fs::write(&dest, b"previous version").unwrap();
        assert!(export(&p, &dest, Output::Flac, 0, &AtomicBool::new(true))
            .unwrap_err()
            .contains("cancelled"));
        p.master_db = 12.;
        p.tracks[0].mix.db = 12.;
        let reason = export(&p, &dest, Output::Flac, 0, &AtomicBool::new(false)).unwrap_err();
        assert!(reason.contains("0 dBFS"), "{reason}");
        assert_eq!(fs::read(&dest).unwrap(), b"previous version");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }
}

#[cfg(test)]
mod stereo_rescue {
    use super::*;
    #[test]
    fn stereo_rescue_verifies_native_channels_and_never_overwrites() {
        let root =
            std::env::temp_dir().join(format!("Tracknest-stereo-rescue-{}", Project::new().id));
        fs::create_dir(&root).unwrap();
        let path = root.join("Original.wav");
        let input = Asset::pcm(vec![[0.25, -0.25], [-0.0, 0.0], [1.25, -0.03]], 44100, 2).unwrap();
        let stop = AtomicBool::new(true);
        assert!(rescue_wave(&input, &path, &stop).is_err() && !path.exists());
        stop.store(false, Ordering::Release);
        rescue_wave(&input, &path, &stop).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(rescue_wave(&input, &path, &stop).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let check = Asset::wav(&path).unwrap();
        assert_eq!((check.rate, check.channels, check.frames), (44100, 2, 3));
        assert_eq!(check.hash().unwrap(), input.hash().unwrap());
        drop(check);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
