//! Decode on a file worker. Keep compressed inputs outside the session and
//! page decoded samples from a private handle until the project is saved.
#[path = "presentation.rs"]
mod presentation;
use crate::project::*;
use std::{
    fs::{File, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    probe::Hint,
};

pub const EXTENSIONS: &[&str] = &[
    "wav", "wave", "mp3", "flac", "ogg", "oga", "aif", "aiff", "m4a",
];

fn spool() -> Result<File> {
    let name = crate::storage::stage_path(&std::env::temp_dir().join("audio.pcm"));
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Private file handle. Delete automatically on last close, even on a crash.
        opts.share_mode(0).custom_flags(0x0400_0000 | 0x100);
    }
    let file = opts
        .open(&name)
        .map_err(|e| format!("Cannot open the temporary audio cache ({e}). Check disk space."))?;
    #[cfg(not(windows))]
    std::fs::remove_file(name).map_err(err)?;
    Ok(file)
}

/// The cache outlives the source file, but only while the editing history
/// retains it. Flush a fixed number of complete f32 samples per write.
const CACHE_BYTES: usize = 128 * 1024;
pub(crate) struct PcmCache {
    file: File,
    bytes: Vec<u8>,
}
impl PcmCache {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            file: spool()?,
            bytes: Vec::with_capacity(CACHE_BYTES),
        })
    }
    fn flush(&mut self) -> Result<()> {
        self.file.write_all(&self.bytes).map_err(|e| {
            format!("Cannot cache imported audio ({e}). Check temporary disk space.")
        })?;
        self.bytes.clear();
        Ok(())
    }
    #[inline]
    pub(crate) fn push(&mut self, sample: f32) -> Result<()> {
        if !sample.is_finite() || sample.abs() > 64. {
            return Err("Invalid source sample".into());
        }
        self.bytes.extend_from_slice(&sample.to_le_bytes());
        if self.bytes.len() == CACHE_BYTES {
            self.flush()?;
        }
        Ok(())
    }
    pub(crate) fn finish(
        mut self,
        rate: u32,
        channels: u16,
        frames: u64,
        region: std::ops::Range<u64>,
    ) -> Result<Asset> {
        self.flush()?;
        let width = u64::from(channels) * 4;
        if self.file.metadata().map_err(err)?.len() != frames * width {
            return Err("Decoded audio is truncated".into());
        }
        if region.end > frames || region.end <= region.start {
            return Err(
                "The source length disagrees with the decoded audio. Check for a truncated file."
                    .into(),
            );
        }
        Ok(Asset {
            frames: region.end - region.start,
            rate,
            channels,
            data: Content::Indexed {
                file: Arc::new(self.file),
                offset: region.start * width,
            },
        })
    }
}

pub fn read(path: &Path, cancel: &AtomicBool) -> Result<Asset> {
    if cancel.load(Ordering::Acquire) {
        return Err("Import cancelled".into());
    }
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "wav" | "wave") {
        return Asset::wav_checked(path, cancel);
    }
    if !EXTENSIONS.contains(&ext.as_str()) {
        return Err("Choose WAV, MP3, FLAC, Ogg Vorbis, AIFF or an unprotected M4A file.".into());
    }
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let source = File::open(path).map_err(err)?;
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut format = symphonia::default::get_probe()
        .format(&hint, stream, &options, &Default::default())
        .map_err(|e| {
            format!(
                "Cannot read {} ({e}). Check the audio file.",
                path.display()
            )
        })?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or("No supported audio stream in this file")?;
    let id = track.id;
    let index = format
        .tracks()
        .iter()
        .position(|t| t.id == id)
        .ok_or("Missing audio track")?;
    let rate = track
        .codec_params
        .sample_rate
        .ok_or("Missing audio sample rate")?;
    if !(8000..=192000).contains(&rate) {
        return Err("Expected audio between 8 and 192 kHz".into());
    }
    let trim = match ext.as_str() {
        "ogg" | "oga" => presentation::vorbis(&mut File::open(path).map_err(err)?)?,
        "m4a" => {
            let base = track
                .codec_params
                .time_base
                .ok_or("Missing M4A time base")?;
            if base.numer != 1 {
                return Err("Unsupported M4A clock".into());
            }
            presentation::m4a(
                &mut File::open(path).map_err(err)?,
                index,
                rate,
                track.codec_params.n_frames,
                u64::from(base.denom),
            )?
        }
        _ => presentation::Trim::default(),
    };
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions { verify: true })
        .map_err(|e| format!("Unsupported or protected audio stream ({e})"))?;
    let mut sink = PcmCache::new()?;
    let mut channels = 0;
    let mut frames = 0u64;
    let mut samples: Option<SampleBuffer<f32>> = None;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err("Import cancelled".into());
        }
        let packet = match format.next_packet() {
            Ok(v) => v,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Cannot read audio packet ({e})")),
        };
        if packet.track_id() != id {
            continue;
        }
        let buf = decoder
            .decode(&packet)
            .map_err(|e| format!("Damaged audio packet ({e}). Import stopped."))?;
        let spec = *buf.spec();
        let count = spec.channels.count();
        if !(1..=2).contains(&count) || spec.rate != rate || (channels != 0 && channels != count) {
            return Err("Choose a mono or stereo file with a consistent sample rate.".into());
        }
        channels = count;
        if buf.frames() == 0 {
            continue;
        }
        if buf.capacity() > 4_194_304 {
            return Err("Excessive audio packet size".into());
        }
        if samples
            .as_ref()
            .is_none_or(|s| s.capacity() < buf.capacity() * channels)
        {
            samples = Some(SampleBuffer::new(buf.capacity() as u64, spec));
        }
        let s = samples.as_mut().ok_or("Missing decoded samples")?;
        s.copy_interleaved_ref(buf);
        frames += (s.len() / channels) as u64;
        if frames > u64::from(rate) * 60 * 120 {
            return Err("Choose an audio file up to two hours long.".into());
        }
        for &x in s.samples() {
            sink.push(x)?;
        }
    }
    if frames == 0 || decoder.finalize().verify_ok == Some(false) {
        return Err("Empty audio or failed integrity check".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Import cancelled".into());
    }
    sink.finish(
        rate,
        channels as u16,
        frames,
        trim.start..trim.end.unwrap_or(frames),
    )
}
