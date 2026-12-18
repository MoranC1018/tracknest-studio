use bincode::Options;
use serde::{Deserialize, Serialize};
use std::{f32::consts::TAU, path::Path, sync::Arc};
pub const LANES: [&str; 6] = ["Melody", "Bass", "Chords", "Drums", "Chop", "Voice"];
pub const SOUNDS: [&str; 4] = ["Soft lead", "Round bass", "Warm keys", "Glass pluck"];
pub const KEYS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
pub const MAX_BYTES: u64 = 128 * 1024 * 1024;
pub const CAP: usize = 24;
pub type Result<T> = std::result::Result<T, String>;
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
pub fn pitch(n: u8) -> String {
    format!("{}{}", KEYS[(n % 12) as usize], (n / 12) as i32 - 1)
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    pub samples: Arc<Vec<f32>>,
    pub rate: u32,
    pub from: f32,
    pub to: f32,
    pub shift: i32,
}
impl Clip {
    pub fn new(samples: Vec<f32>, rate: u32) -> Self {
        let to = samples.len() as f32 / rate as f32;
        Self {
            samples: Arc::new(samples),
            rate,
            from: 0.,
            to,
            shift: 0,
        }
    }
    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / self.rate as f32
    }
    pub fn import(path: &Path) -> Result<Self> {
        let mut r = hound::WavReader::open(path).map_err(err)?;
        let spec = r.spec();
        let hz = spec.sample_rate;
        if !(8000..=192000).contains(&hz)
            || !(1..=8).contains(&spec.channels)
            || !(hz / 20..=hz * 30).contains(&r.duration())
        {
            return Err("Choose a 0.05–30 second WAV at 8–192 kHz.".into());
        }
        let mut mono = Vec::with_capacity(r.duration() as usize);
        let mut sum = 0.;
        let mut add = |i: usize, x: f32| {
            sum += x;
            if (i + 1).is_multiple_of(spec.channels as usize) {
                mono.push((sum / spec.channels as f32).clamp(-1., 1.));
                sum = 0.;
            }
        };
        match spec.sample_format {
            hound::SampleFormat::Float => {
                for (i, v) in r.samples::<f32>().enumerate() {
                    let v = v.map_err(err)?;
                    if !v.is_finite() {
                        return Err("Invalid float audio".into());
                    }
                    add(i, v)
                }
            }
            hound::SampleFormat::Int => {
                for (i, v) in r.samples::<i32>().enumerate() {
                    add(
                        i,
                        v.map_err(err)? as f32 / 2_f32.powi(spec.bits_per_sample as i32 - 1),
                    )
                }
            }
        }
        if mono.is_empty() {
            return Err("Empty recording".into());
        }
        Ok(Self::new(mono, hz))
    }
    pub fn mix(&self, out: &mut [f32], hz: u32, speed: f32, gain: f32) {
        let offset = self.shift as f32 / 1000.;
        let end = self.to - self.from;
        for (i, v) in out.iter_mut().enumerate() {
            let t = (i as f32 / hz as f32 - offset) * speed;
            if t < 0. {
                continue;
            }
            if t >= end {
                break;
            }
            let pos = (self.from + t) * self.rate as f32;
            let j = pos as usize;
            let Some(&a) = self.samples.get(j) else { break };
            let b = *self.samples.get(j + 1).unwrap_or(&a);
            *v += (a + (b - a) * pos.fract()) * gain * (t.min(end - t) * 200.).min(1.);
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Hit {
    pub key: u8,
    pub at: u8,
    pub len: u8,
}
impl Hit {
    pub fn covers(&self, k: u8, t: u8) -> bool {
        self.key == k && self.at <= t && t < self.at + self.len
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub repeats: u8,
    pub lines: [Vec<Hit>; 5],
    pub source: [Option<Clip>; 3],
    pub voice: Option<Clip>,
    pub chop: Option<Clip>,
}
impl Pattern {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            repeats: 1,
            lines: Default::default(),
            source: Default::default(),
            voice: None,
            chop: None,
        }
    }
    pub fn edit(&mut self, lane: usize, key: u8, at: u8, len: u8) {
        let line = &mut self.lines[lane];
        if let Some(i) = line.iter().position(|h| h.covers(key, at)) {
            line.remove(i);
            return;
        }
        let len = len.min(16 - at);
        line.retain(|h| h.key != key || h.at < at || h.at >= at + len);
        line.push(Hit { key, at, len });
    }
    pub fn chord(&mut self, keys: [u8; 3], at: u8, len: u8) {
        let end = (at + len).min(16);
        let previous = std::mem::take(&mut self.lines[2]);
        for h in previous {
            let until = h.at + h.len;
            if h.at >= end || until <= at {
                self.lines[2].push(h);
                continue;
            }
            if h.at < at {
                self.lines[2].push(Hit {
                    len: at - h.at,
                    ..h
                })
            }
            if until > end {
                self.lines[2].push(Hit {
                    at: end,
                    len: until - end,
                    ..h
                })
            }
        }
        for k in keys {
            self.edit(2, k, at, len)
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    pub bpm: u16,
    pub tonic: u8,
    pub minor: bool,
    pub parts: Vec<Pattern>,
    pub sounds: [usize; 3],
    pub levels: [f32; 6],
    pub mute: [bool; 6],
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Loop,
    Song,
    Join,
    Count,
    Preview,
}
impl Song {
    pub fn blank() -> Self {
        Self {
            title: "Untitled".into(),
            bpm: 96,
            tonic: 9,
            minor: true,
            parts: vec![Pattern::new("Verse")],
            sounds: [3, 1, 2],
            levels: [0.54, 0.65, 0.44, 0.65, 0.67, 0.9],
            mute: [false; 6],
        }
    }
    pub fn demo() -> Self {
        let mut s = Self::blank();
        s.title = "Soft edges".into();
        s.parts.push(Pattern::new("Lift"));
        for (i, p) in s.parts.iter_mut().enumerate() {
            p.repeats = 2;
            for t in [0, 6, 8, 14] {
                p.edit(3, 0, t, 1);
            }
            for t in [4, 12] {
                p.edit(3, 1, t, 1);
            }
            for t in (0..16).step_by(2) {
                p.edit(3, 2, t, 1);
            }
            for (k, t) in [
                (45, 0),
                (45, 2),
                (40, 6),
                (if i == 0 { 41 } else { 48 }, 8),
                (48, 10),
                (40, 14),
            ] {
                p.edit(1, k, t, 2);
            }
            if i == 0 {
                p.chord([57, 60, 64], 0, 8);
                p.chord([53, 57, 60], 8, 8);
            } else {
                p.chord([60, 64, 67], 0, 8);
                p.chord([55, 59, 62], 8, 8);
                for (k, t) in [(76, 2), (72, 5), (71, 9), (69, 13)] {
                    p.edit(0, k, t, 3)
                }
            }
        }
        s
    }
    pub fn secs(&self) -> f32 {
        240. / self.bpm as f32
    }
    pub fn valid(&self) -> bool {
        if !(45..=220).contains(&self.bpm)
            || self.tonic >= 12
            || self.title.len() > 512
            || !(1..=CAP).contains(&self.parts.len())
            || self.sounds.iter().any(|v| *v >= SOUNDS.len())
            || self.levels.iter().any(|v| !(0.0..=1.0).contains(v))
        {
            return false;
        }
        for p in &self.parts {
            if p.name.len() > 512 || !(1..=8).contains(&p.repeats) {
                return false;
            }
            for (i, line) in p.lines.iter().enumerate() {
                if line.len() > 16 * 128
                    || line.iter().any(|h| {
                        h.key >= [128, 128, 128, 3, 4][i]
                            || h.at > 15
                            || h.len == 0
                            || h.len > 16 - h.at
                    })
                {
                    return false;
                }
            }
            for c in p.source.iter().chain([&p.voice, &p.chop]).flatten() {
                if !(8000..=192000).contains(&c.rate)
                    || c.samples.is_empty()
                    || c.samples.len() > 30 * c.rate as usize
                    || !(0.0 <= c.from && c.from < c.to && c.to <= c.duration())
                    || !(-1000..=1000).contains(&c.shift)
                    || c.samples.iter().any(|x| !x.is_finite() || x.abs() > 1.)
                {
                    return false;
                }
            }
        }
        true
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        if !self.valid() {
            return Err("Invalid project settings.".into());
        }
        let mut bytes = b"LOOPRM01".to_vec();
        bincode::DefaultOptions::new()
            .with_limit(MAX_BYTES - 8)
            .serialize_into(&mut bytes, self)
            .map_err(err)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if !bytes.starts_with(b"LOOPRM01") || bytes.len() as u64 > MAX_BYTES {
            return Err("The legacy .looproom project is invalid or exceeds 128 MiB.".into());
        }
        let song: Self = bincode::DefaultOptions::new()
            .with_limit(MAX_BYTES - 8)
            .deserialize(&bytes[8..])
            .map_err(err)?;
        if !song.valid() {
            return Err("Damaged project.".into());
        }
        Ok(song)
    }
    pub fn bar(&self, index: usize, hz: u32) -> Vec<f32> {
        let p = &self.parts[index];
        let frames = (self.secs() * hz as f32).round() as usize;
        let mut out = vec![0.; frames];
        for (lane, line) in p.lines.iter().enumerate() {
            if self.mute[lane] {
                continue;
            }
            for h in line {
                let i = h.at as usize * frames / 16;
                let stop = (h.at + h.len) as usize * frames / 16;
                let gain = self.levels[lane];
                match lane {
                    3 => drum(&mut out[i..], hz, h.key, gain),
                    4 => {
                        if let Some(c) = &p.chop {
                            c.mix(
                                &mut out[i..],
                                hz,
                                [0.5, 0.75, 1., 1.5][h.key as usize],
                                gain,
                            )
                        }
                    }
                    _ => tone(&mut out[i..stop], hz, h.key, self.sounds[lane], gain),
                }
            }
        }
        if !self.mute[5] {
            if let Some(c) = &p.voice {
                c.mix(&mut out, hz, 1., self.levels[5]);
            }
        }
        let n = out.len();
        for (i, x) in out.iter_mut().enumerate() {
            *x = x.tanh() * ((n - i - 1) as f32 / (hz as f32 * 0.004)).min(1.);
        }
        out
    }
    pub fn render(&self, mode: Play, index: usize, hz: u32) -> Vec<f32> {
        match mode {
            Play::Song => {
                let mut all = Vec::new();
                for (i, p) in self.parts.iter().enumerate() {
                    let bar = self.bar(i, hz);
                    for _ in 0..p.repeats {
                        all.extend_from_slice(&bar)
                    }
                }
                all
            }
            Play::Join => {
                let mut out = self.bar(index, hz);
                out.extend(self.bar((index + 1) % self.parts.len(), hz));
                out
            }
            Play::Count => {
                let bar = self.bar(index, hz);
                let mut out = vec![0.; bar.len()];
                for beat in 0..4 {
                    let start = beat * bar.len() / 4;
                    tone(
                        &mut out[start..start + hz as usize / 18],
                        hz,
                        if beat == 0 { 86 } else { 81 },
                        3,
                        0.65,
                    )
                }
                out.extend(bar);
                out
            }
            _ => self.bar(index, hz),
        }
    }
    pub fn export(&self, path: &Path) -> Result<()> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).map_err(err)?;
        for (i, p) in self.parts.iter().enumerate() {
            let a = self.bar(i, 48000);
            for _ in 0..p.repeats {
                for x in &a {
                    w.write_sample((x * 32767.) as i16).map_err(err)?;
                }
            }
        }
        w.finalize().map_err(err)
    }
}
/// Original instrument sound, advanced a sample at a time on the render
/// worker. Copying the fixed state also preserves percussion noise at a loop.
#[derive(Clone, Copy)]
pub(crate) struct ClassicVoice {
    hz: u32,
    gain: f32,
    length: usize,
    mode: ClassicMode,
    tuning: f32,
    previous_hat: f32,
}
#[derive(Clone, Copy)]
enum ClassicMode {
    Pitched { f: f32, sound: usize },
    Drum { seed: u32, prev: f32, kind: u8 },
}
impl ClassicVoice {
    pub(crate) fn pitched(hz: u32, midi: u8, sound: usize, gain: f32, length: usize) -> Self {
        let f = 440. * 2f32.powf((midi as f32 - 69.) / 12.);
        Self {
            hz,
            gain,
            length,
            tuning: 1.,
            previous_hat: 0.,
            mode: ClassicMode::Pitched { f, sound },
        }
    }
    pub(crate) fn drum(hz: u32, kind: u8, gain: f32) -> Self {
        Self {
            hz,
            gain,
            length: hz as usize / 2,
            tuning: 1.,
            previous_hat: 0.,
            mode: ClassicMode::Drum {
                seed: 42,
                prev: 0.,
                kind,
            },
        }
    }
    pub(crate) fn tuned(mut self, cents: i16) -> Self {
        self.tuning = 2_f32.powf(f32::from(cents) / 1200.);
        self
    }
    pub(crate) fn sample(&mut self, i: usize) -> f32 {
        if i >= self.length {
            return 0.;
        }
        let (hz, gain, n) = (self.hz, self.gain, self.length);
        match self.mode {
            ClassicMode::Pitched { f, sound } => {
                let t = i as f32 / hz as f32;
                let p = t * TAU * f * self.tuning;
                let env = (t * 140.).min(1.) * ((n - i - 1) as f32 / (hz as f32 * 0.025)).min(1.);
                let v = match sound {
                    0 => 0.56 * p.sin() + 0.36 * (p * 1.005).sin() + 0.08 * (2. * p).sin(),
                    1 => (1.5 * p.sin() + 0.26 * (p * 2.).sin()).tanh() * (-1.5 * t).exp(),
                    2 => {
                        (p.sin() + 0.22 * (2. * p).sin() + 0.12 * (3.003 * p).sin())
                            * (-2.6 * t).exp()
                    }
                    _ => (p.sin() + 0.35 * (p * 2.997).sin() * (-10. * t).exp()) * (-5.5 * t).exp(),
                };
                v * env * gain * 0.52
            }
            ClassicMode::Drum {
                mut seed,
                prev,
                kind,
            } => {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed as f32 / u32::MAX as f32) * 2. - 1.;
                let t = i as f32 / hz as f32;
                let sample = gain
                    * match kind {
                        0 => {
                            (TAU * (47. * t + 2.6 * (1. - (-64. * t).exp())) * self.tuning).sin()
                                * (-11. * t).exp()
                        }
                        1 => {
                            (0.6 * noise + 0.38 * (TAU * t * 185. * self.tuning).sin())
                                * (-19. * t).exp()
                        }
                        _ => {
                            // A hat has no tonal oscillator. Tilt its existing noise
                            // spectrum around neutral without shifting the envelope.
                            let high = noise - prev;
                            let shade =
                                high + (self.tuning - 1.) * 0.5 * (high - self.previous_hat);
                            self.previous_hat = high;
                            0.26 * shade * (-55. * t).exp()
                        }
                    };
                self.mode = ClassicMode::Drum {
                    seed,
                    prev: noise,
                    kind,
                };
                sample
            }
        }
    }
}

pub fn tone(out: &mut [f32], hz: u32, midi: u8, sound: usize, gain: f32) {
    let mut v = ClassicVoice::pitched(hz, midi, sound, gain, out.len());
    for (i, x) in out.iter_mut().enumerate() {
        *x += v.sample(i)
    }
}
pub fn drum(out: &mut [f32], hz: u32, kind: u8, gain: f32) {
    let mut v = ClassicVoice::drum(hz, kind, gain);
    for (i, x) in out.iter_mut().enumerate().take(v.length) {
        *x += v.sample(i)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chord_changes_preserve_other_beats() {
        let mut p = Pattern::new("x");
        p.chord([48, 52, 55], 0, 16);
        p.chord([52, 55, 59], 4, 4);
        for (t, k) in [(0, 48), (4, 59), (8, 48)] {
            assert!(p.lines[2].iter().any(|n| n.covers(k, t)))
        }
        assert!(!p.lines[2].iter().any(|n| n.covers(48, 4)));
    }
    #[test]
    fn exact_length_and_variation() {
        let s = Song::demo();
        let a = s.render(Play::Song, 0, 8000);
        assert_eq!(a.len(), 80000);
        assert!(a[0..20000] == a[20000..40000]);
        assert!(a[0..20000] != a[40000..60000]);
        assert!(a.iter().all(|n| n.is_finite() && n.abs() <= 1.0));
        assert_eq!(s.render(Play::Join, 0, 8000).len(), 40000);
    }
    #[test]
    fn draw_and_erase_held_notes() {
        let mut p = Pattern::new("x");
        p.edit(0, 60, 8, 4);
        assert_eq!(p.lines[0][0].len, 4);
        p.edit(0, 60, 10, 1);
        assert!(p.lines[0].is_empty());
        p.edit(0, 70, 15, 4);
        assert_eq!(p.lines[0][0].len, 1);
    }
    #[test]
    fn roundtrip_raw_sample_and_pattern() {
        let mut s = Song::demo();
        let mut clip = Clip::new(vec![0.4; 8000], 8000);
        clip.from = 0.1;
        clip.to = 0.7;
        s.parts[0].voice = Some(clip);
        let bytes = s.encode().unwrap();
        let t = Song::decode(&bytes).unwrap();
        assert_eq!(s.render(Play::Loop, 0, 8000), t.render(Play::Loop, 0, 8000));
        assert_eq!(t.parts[0].voice.as_ref().unwrap().samples.len(), 8000);
        assert!(Song::decode(&bytes[0..bytes.len() - 1]).is_err());
        s.bpm = 0;
        assert!(s.encode().is_err());
    }
    #[test]
    fn silent_when_muted() {
        let mut s = Song::demo();
        s.mute = [true; 6];
        assert!(s.render(Play::Loop, 0, 8000).iter().all(|v| *v == 0.));
    }
}
