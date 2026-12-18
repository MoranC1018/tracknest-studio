//! Immutable source PCM. File-backed pages are read only by workers.
use crate::project::*;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
const PAGE: usize = 16384;
#[derive(Clone)]
pub struct Reader {
    asset: Asset,
    page: Vec<[f32; 2]>,
    buffer: Vec<u8>,
    start: u64,
    alternate: Option<Box<Reader>>,
    // Per-reading-head filters are allocated lazily by render or waveform
    // workers, never by the device callback. Each input can have its own map.
    local: [Option<Box<crate::elastic::Playback>>; 2],
}
impl Reader {
    pub(crate) fn corrected(
        &mut self,
        left: (u64, bool),
        right: (u64, bool),
        route: &crate::channels::Route,
    ) -> Result<[f32; 2]> {
        let (l, lp) = route.inputs[0].corrections.read(left.0, self.asset.rate);
        let (r, rp) = route.inputs[1].corrections.read(right.0, self.asset.rate);
        let mut pair = self.pair((l, left.1), (r, right.1))?;
        for (lane, (index, pitch)) in [(l, lp), (r, rp)].into_iter().enumerate() {
            if let Some((map, range)) = pitch {
                let head = &mut self.local[lane];
                let age = index - range.start;
                if head.as_ref().is_none_or(|v| !v.matches_region(map, &range)) {
                    *head = Some(Box::new(crate::elastic::Playback::native_region(
                        &self.asset,
                        map.clone(),
                        range,
                    )?));
                }
                pair[lane] = head.as_mut().unwrap().frame(age)?[lane];
            }
        }
        Ok(pair)
    }
    pub fn get(&mut self, frame: u64) -> Result<[f32; 2]> {
        self.directional(frame, false)
    }
    /// Separate page cursors avoid repeatedly replacing one cache when only
    /// one side of a long stereo recording has been reversed.
    pub(crate) fn pair(&mut self, left: (u64, bool), right: (u64, bool)) -> Result<[f32; 2]> {
        let data = self.directional(left.0, left.1)?;
        if left.0 == right.0 || self.asset.channels == 1 {
            return Ok(data);
        }
        let y = if matches!(self.asset.data, Content::Indexed { .. }) {
            if self.alternate.is_none() {
                self.alternate = Some(Box::new(self.asset.reader()?));
            }
            self.alternate
                .as_deref_mut()
                .unwrap()
                .directional(right.0, right.1)?[1]
        } else {
            self.get(right.0)?[1]
        };
        Ok([data[0], y])
    }
    fn directional(&mut self, frame: u64, reverse: bool) -> Result<[f32; 2]> {
        if frame >= self.asset.frames {
            return Ok([0.; 2]);
        }
        match &self.asset.data {
            Content::Pcm(data) => data
                .get(frame as usize)
                .copied()
                .ok_or_else(|| "Incomplete source".into()),
            Content::Offline => Err("Source media is offline".into()),
            Content::Indexed { file, offset } => {
                if frame < self.start || frame - self.start >= self.page.len() as u64 {
                    let from = frame.saturating_sub(if reverse { (PAGE - 32) as u64 } else { 32 });
                    let n = PAGE.min((self.asset.frames - from) as usize);
                    let width = self.asset.channels as usize * 4;
                    self.buffer.resize(n * width, 0);
                    let mut filled = 0;
                    while filled < self.buffer.len() {
                        let at = *offset + from * width as u64 + filled as u64;
                        #[cfg(windows)]
                        let bytes = std::os::windows::fs::FileExt::seek_read(
                            file.as_ref(),
                            &mut self.buffer[filled..],
                            at,
                        )
                        .map_err(err)?;
                        #[cfg(unix)]
                        let bytes = std::os::unix::fs::FileExt::read_at(
                            file.as_ref(),
                            &mut self.buffer[filled..],
                            at,
                        )
                        .map_err(err)?;
                        if bytes == 0 {
                            return Err("Truncated source audio".into());
                        }
                        filled += bytes;
                    }
                    self.page.clear();
                    for b in self.buffer.chunks_exact(width) {
                        let l = f32::from_le_bytes(b[0..4].try_into().unwrap());
                        let r = if width == 4 {
                            l
                        } else {
                            f32::from_le_bytes(b[4..8].try_into().unwrap())
                        };
                        if !l.is_finite() || !r.is_finite() {
                            return Err("Non-finite source audio".into());
                        }
                        self.page.push([l, r]);
                    }
                    self.start = from;
                }
                Ok(self.page[(frame - self.start) as usize])
            }
        }
    }
    pub fn interpolated(&mut self, pos: f64, until: u64) -> Result<[f32; 2]> {
        if pos < 0. || pos >= until as f64 {
            return Ok([0.; 2]);
        }
        let a = pos as u64;
        let x = self.get(a)?;
        let y = self.get((a + 1).min(until - 1))?;
        let t = pos.fract() as f32;
        Ok([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t])
    }
}
impl Asset {
    pub fn mono(samples: Vec<f32>, rate: u32) -> Result<Self> {
        Self::pcm(samples.into_iter().map(|x| [x, x]).collect(), rate, 1)
    }
    pub fn pcm(samples: Vec<[f32; 2]>, rate: u32, channels: u16) -> Result<Self> {
        if !(8000..=192000).contains(&rate)
            || !(1..=2).contains(&channels)
            || samples.is_empty()
            || samples.len() > rate as usize * 86400
            || samples
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 64.)
        {
            return Err("Invalid audio length, rate or sample data".into());
        }
        Ok(Self {
            frames: samples.len() as u64,
            rate,
            channels,
            data: Content::Pcm(Arc::new(samples)),
        })
    }
    pub fn wav(path: &Path) -> Result<Self> {
        Self::wav_checked(path, &AtomicBool::new(false))
    }
    pub(crate) fn wav_checked(path: &Path, cancel: &AtomicBool) -> Result<Self> {
        if cancel.load(Ordering::Acquire) {
            return Err("Import cancelled".into());
        }
        let mut wav = hound::WavReader::open(path).map_err(err)?;
        let spec = wav.spec();
        let frames = wav.duration() as usize;
        if frames == 0
            || frames as u64 > u64::from(spec.sample_rate) * 60 * 120
            || !(8000..=192000).contains(&spec.sample_rate)
            || !(1..=8).contains(&spec.channels)
        {
            return Err(
                "Choose a WAV with 1 to 8 channels, 8 to 192 kHz and up to two hours of audio"
                    .into(),
            );
        }
        let channels = spec.channels as usize;
        let mut sink = crate::decode::PcmCache::new()?;
        let mut decoded = 0usize;
        let mut x = [0.; 2];
        let mut ix = 0;
        let mut push = |v: f32| -> Result<()> {
            if ix == 0 && decoded.is_multiple_of(PAGE) && cancel.load(Ordering::Acquire) {
                return Err("Import cancelled".into());
            }
            if !v.is_finite() || v.abs() > 64. {
                return Err("Invalid WAV samples".into());
            }
            if channels == 1 {
                x = [v, v]
            } else if channels == 2 {
                x[ix] = v
            } else {
                x[0] += v / channels as f32;
                x[1] = x[0]
            }
            ix += 1;
            if ix == channels {
                sink.push(x[0])?;
                if channels == 2 {
                    sink.push(x[1])?
                }
                decoded += 1;
                ix = 0;
                x = [0.; 2];
            }
            Ok(())
        };
        match spec.sample_format {
            hound::SampleFormat::Int => {
                let scale = 2f32.powi(1 - spec.bits_per_sample as i32);
                for v in wav.samples::<i32>() {
                    push(v.map_err(err)? as f32 * scale)?
                }
            }
            hound::SampleFormat::Float => {
                for v in wav.samples::<f32>() {
                    push(v.map_err(err)?)?
                }
            }
        }
        if decoded != frames || ix != 0 {
            return Err("Truncated WAV data".into());
        }
        if cancel.load(Ordering::Acquire) {
            return Err("Import cancelled".into());
        }
        sink.finish(
            spec.sample_rate,
            if channels == 2 { 2 } else { 1 },
            frames as u64,
            0..frames as u64,
        )
    }
    pub fn reader(&self) -> Result<Reader> {
        if matches!(&self.data, Content::Offline) {
            return Err("Relink or restore the offline source".into());
        }
        Ok(Reader {
            asset: self.clone(),
            page: vec![],
            buffer: vec![],
            start: u64::MAX,
            alternate: None,
            local: [None, None],
        })
    }
    pub fn mono_region(&self, a: u64, b: u64) -> Result<Vec<f32>> {
        if b <= a || b > self.frames {
            return Err("Invalid analysis range".into());
        }
        if b - a > 57_600_000 {
            return Err(format!("Select a shorter part for note extraction, up to {} seconds at this rate. The whole recording stays in Blocks.", 57_600_000/self.rate));
        }
        let mut reader = self.reader()?;
        let mut data = Vec::with_capacity((b - a) as usize);
        for i in a..b {
            let [l, r] = reader.get(i)?;
            data.push((l + r) * 0.5)
        }
        Ok(data)
    }
    pub fn bytes(&self) -> u64 {
        self.frames * self.channels as u64 * 4
    }
    pub fn hash(&self) -> Result<String> {
        self.stream(&mut std::io::sink(), &AtomicBool::new(false))
    }
    pub fn stream(&self, write: &mut impl Write, cancel: &AtomicBool) -> Result<String> {
        let mut reader = self.reader()?;
        let mut bytes = Vec::with_capacity(PAGE * 8);
        let mut h = Sha256::new();
        h.update(self.rate.to_le_bytes());
        h.update(self.channels.to_le_bytes());
        h.update(self.frames.to_le_bytes());
        for start in (0..self.frames).step_by(PAGE) {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            bytes.clear();
            for i in start..(start + PAGE as u64).min(self.frames) {
                let v = reader.get(i)?;
                for x in &v[..self.channels as usize] {
                    bytes.extend(x.to_le_bytes())
                }
            }
            h.update(&bytes);
            write.write_all(&bytes).map_err(err)?;
        }
        Ok(format!("{:x}", h.finalize()))
    }
}
impl Project {
    pub fn register(&mut self, a: Asset) -> Result<String> {
        self.register_checked(a, &AtomicBool::new(false))
    }
    pub(crate) fn register_checked(&mut self, a: Asset, cancel: &AtomicBool) -> Result<String> {
        let key = a.stream(&mut std::io::sink(), cancel)?;
        if self
            .media
            .get(&key)
            .is_none_or(|x| matches!(&x.data, Content::Offline))
        {
            self.media.insert(key.clone(), a);
        }
        Ok(key)
    }
    pub fn add_audio(&mut self, name: impl Into<String>, asset: Asset) -> Result<Id> {
        self.add_audio_checked(name, asset, &AtomicBool::new(false))
    }
    pub(crate) fn add_audio_checked(
        &mut self,
        name: impl Into<String>,
        asset: Asset,
        cancel: &AtomicBool,
    ) -> Result<Id> {
        let to = asset.frames;
        let length = self
            .tick((to * RATE as u64).div_ceil(asset.rate as u64))
            .max(1);
        let source = self.register_checked(asset, cancel)?;
        Ok(self.add(Block {
            id: 0,
            name: name.into(),
            length,
            kind: Kind::Audio {
                source,
                from: 0,
                to,
                speed: 1.,
                elastic: None,
                reduction: None,
                channels: Default::default(),
            },
        }))
    }
    pub fn offline_count(&self) -> usize {
        self.media
            .values()
            .filter(|a| matches!(&a.data, Content::Offline))
            .count()
    }
}

#[cfg(test)]
mod wav_page_tests {
    use super::*;
    use std::fs;

    fn wav(
        dir: &std::path::Path,
        channels: u16,
        bits: u16,
        float: bool,
    ) -> (std::path::PathBuf, Asset) {
        let name = dir.join("Source.wav");
        let mut writer = hound::WavWriter::create(
            &name,
            hound::WavSpec {
                channels,
                sample_rate: 96000,
                bits_per_sample: bits,
                sample_format: if float {
                    hound::SampleFormat::Float
                } else {
                    hound::SampleFormat::Int
                },
            },
        )
        .unwrap();
        let mut want = Vec::new();
        for i in 0..PAGE * 2 + 17 {
            let l = if i % 7 == 0 { 0.375 } else { -0.5 };
            let values = [l, 0.25, -0.125, 0.625];
            for &v in &values[..channels as usize] {
                if float {
                    writer.write_sample(v).unwrap();
                } else {
                    writer
                        .write_sample((v * 2f32.powi(i32::from(bits) - 1)) as i32)
                        .unwrap();
                }
            }
            want.push(match channels {
                1 => [l, l],
                2 => [l, 0.25],
                _ => [values.into_iter().sum::<f32>() / 4.; 2],
            });
        }
        writer.finalize().unwrap();
        (
            name,
            Asset::pcm(want, 96000, if channels == 2 { 2 } else { 1 }).unwrap(),
        )
    }

    #[test]
    fn wav_uses_private_pages_and_preserves_source_identity_across_original_edits() {
        for (channels, bits, float) in [
            (1, 8, false),
            (1, 16, false),
            (2, 24, false),
            (4, 32, false),
            (2, 32, true),
        ] {
            let dir = crate::scratch::dir("source");
            let (path, expected) = wav(&dir, channels, bits, float);
            let bytes = std::fs::read(&path).unwrap();
            let asset = Asset::wav(&path).unwrap();
            assert_eq!(asset.hash().unwrap(), expected.hash().unwrap());
            assert!(
                matches!(asset.data, Content::Indexed { .. }),
                "a WAV import must use paged PCM"
            );
            assert_eq!(asset.rate, 96000);
            assert_eq!(asset.frames, PAGE as u64 * 2 + 17);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            let mut project = Project::new();
            let id = project.add_audio("Original", asset.clone()).unwrap();
            let copy = project
                .add_audio("Again", Asset::wav(&path).unwrap())
                .unwrap();
            assert_ne!(id, copy);
            assert_eq!(project.media.len(), 1);
            // A test-owned source may change independently of the imported take.
            fs::write(&path, b"Changed original").unwrap();
            let mut a = asset.reader().unwrap();
            let mut b = asset.reader().unwrap();
            let mut reference = expected.reader().unwrap();
            for ix in [0, PAGE - 1, PAGE, PAGE * 2 + 16, 1, PAGE + 1] {
                let n = ix as u64;
                assert_eq!(a.get(n).unwrap(), reference.get(n).unwrap());
                let backwards = asset.frames - 1 - n;
                assert_eq!(b.get(backwards).unwrap(), reference.get(backwards).unwrap());
                assert!(a.page.len() <= PAGE);
            }
            let dest = path.with_extension("nest");
            crate::storage::save(&project, &dest).unwrap();
            let reopened = crate::storage::open(&dest).unwrap();
            assert_eq!(reopened.media.len(), 1);
            assert_eq!(reopened.offline_count(), 0);
            assert_eq!(
                reopened.media.values().next().unwrap().hash().unwrap(),
                expected.hash().unwrap()
            );
        }
    }

    #[test]
    fn cancelled_truncated_and_nonfinite_wav_inputs_are_rejected() {
        let dir = crate::scratch::dir("corrupt");
        let (path, _) = wav(&dir, 2, 32, true);
        let mut bytes = fs::read(&path).unwrap();
        assert!(Asset::wav_checked(&path, &AtomicBool::new(true))
            .err()
            .unwrap()
            .contains("cancelled"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::write(&path, &bytes[..bytes.len() - 4]).unwrap();
        assert!(Asset::wav(&path).is_err());
        let offset = bytes.len() - 4;
        bytes[offset..].copy_from_slice(&f32::NAN.to_le_bytes());
        fs::write(&path, bytes).unwrap();
        assert!(Asset::wav(&path).is_err());
    }
}
