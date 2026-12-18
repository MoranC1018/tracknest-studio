#![forbid(unsafe_code)]
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
pub type Stereo = [f32; 2];
mod chorus;
pub use chorus::Chorus;
#[cfg(test)]
mod chorus_tests;
mod space;
pub use space::{Echo, Room};
#[cfg(test)]
mod space_tests;
fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-1024., 1024.)
    } else {
        0.
    }
}
fn param(x: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        default
    }
}
fn gain(db: f32) -> f32 {
    10_f32.powf(db / 20.)
}
fn rate(rate: u32) -> f32 {
    rate.clamp(8000, 192000) as f32
}
pub struct Fader {
    at: f32,
    target: f32,
    step: f32,
    left: u32,
}
impl Default for Fader {
    fn default() -> Self {
        Self {
            at: 1.,
            target: 1.,
            step: 0.,
            left: 0,
        }
    }
}
impl Fader {
    /// Skip silent samples without restarting a ramp. Use the same sequence
    /// of f32 additions for an unfinished ramp as the per-sample path.
    pub fn advance_silent(&mut self, frames: u64) {
        if self.left == 0 {
            return;
        }
        if frames >= self.left as u64 {
            self.at = self.target;
            self.left = 0;
        } else {
            for _ in 0..frames {
                self.at += self.step;
            }
            self.left -= frames as u32;
        }
    }
    pub fn set_db(&mut self, db: f32, frames: u32) {
        self.target = if db == f32::NEG_INFINITY {
            0.
        } else {
            gain(param(db, -90., 24., 0.))
        };
        self.left = frames;
        if frames == 0 {
            self.at = self.target;
        } else {
            self.step = (self.target - self.at) / frames as f32;
        }
    }
    pub fn apply(&mut self, s: Stereo) -> Stereo {
        if self.left > 0 {
            self.left -= 1;
            self.at = if self.left == 0 {
                self.target
            } else {
                self.at + self.step
            };
        }
        s.map(|x| sanitize(x) * self.at)
    }
}
pub struct Pan {
    mono: Stereo,
    balance: Stereo,
}
impl Pan {
    pub fn new(position: f32) -> Self {
        let p = param(position, -1., 1., 0.);
        let a = (p + 1.) * FRAC_PI_4;
        Self {
            mono: [a.cos().max(0.), a.sin()],
            balance: [
                (p.max(0.) * FRAC_PI_2).cos().max(0.),
                ((-p).max(0.) * FRAC_PI_2).cos().max(0.),
            ],
        }
    }
    pub fn mono(&self, x: f32) -> Stereo {
        self.mono.map(|g| g * sanitize(x))
    }
    pub fn stereo(&self, s: Stereo) -> Stereo {
        [
            sanitize(s[0]) * self.balance[0],
            sanitize(s[1]) * self.balance[1],
        ]
    }
}
pub fn polarity(s: Stereo, inverted: bool) -> Stereo {
    s.map(|x| if inverted { -sanitize(x) } else { sanitize(x) })
}
#[derive(Default)]
pub struct Meter {
    pub peak: Stereo,
    sum: [f64; 2],
    frames: u64,
    pub clipped: [bool; 2],
}
impl Meter {
    pub fn push(&mut self, s: Stereo) {
        self.frames = self.frames.saturating_add(1);
        for (i, x) in s.into_iter().map(sanitize).enumerate() {
            self.peak[i] = self.peak[i].max(x.abs());
            self.sum[i] += f64::from(x).powi(2);
            self.clipped[i] |= x.abs() >= 1.;
        }
    }
    pub fn rms(&self) -> Stereo {
        self.sum
            .map(|s| (s / self.frames.max(1) as f64).sqrt() as f32)
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
/// Complementary three-band crossover, fixed at 250 Hz and 4 kHz.
pub struct Eq {
    coefficients: Stereo,
    low: Stereo,
    high_lp: Stereo,
    gains: [f32; 3],
    bypass: bool,
}
impl Eq {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            coefficients: [250., 4000.].map(|f| 1. - (-TAU * f / rate(sample_rate)).exp()),
            low: [0.; 2],
            high_lp: [0.; 2],
            gains: [1.; 3],
            bypass: false,
        }
    }
    /// Keep processing a silent input while the crossover can still ring.
    /// Stop before drifting into subnormals, well below the audio floor.
    pub fn has_tail(&self) -> bool {
        self.low
            .iter()
            .chain(&self.high_lp)
            .any(|v| v.abs() > 1e-28)
    }
    pub fn set_db(&mut self, db: [f32; 3]) {
        self.gains = db.map(|x| gain(param(x, -18., 18., 0.)));
    }
    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }
    pub fn apply(&mut self, s: Stereo) -> Stereo {
        let s = s.map(sanitize);
        core::array::from_fn(|i| {
            let x = s[i];
            self.low[i] += self.coefficients[0] * (x - self.low[i]);
            self.high_lp[i] += self.coefficients[1] * (x - self.high_lp[i]);
            if self.bypass || self.gains == [1.; 3] {
                x
            } else {
                self.gains[0] * self.low[i]
                    + self.gains[1] * (self.high_lp[i] - self.low[i])
                    + self.gains[2] * (x - self.high_lp[i])
            }
        })
    }
}
pub struct Compressor {
    rate: f32,
    threshold: f32,
    ratio: f32,
    attack: f32,
    release: f32,
    level: f32,
    gain_db: f32,
    bypass: bool,
}
impl Compressor {
    pub fn new(sample_rate: u32) -> Self {
        let mut s = Self {
            rate: rate(sample_rate),
            threshold: 0.,
            ratio: 1.,
            attack: 0.,
            release: 0.,
            level: 0.,
            gain_db: 0.,
            bypass: false,
        };
        s.set(-18., 3., 15., 150.);
        s
    }
    pub fn set(&mut self, threshold: f32, ratio: f32, attack_ms: f32, release_ms: f32) {
        self.threshold = param(threshold, -60., 0., -18.);
        self.ratio = param(ratio, 1., 20., 3.);
        self.attack = (-1000. / (self.rate * param(attack_ms, 0.1, 1000., 15.))).exp();
        self.release = (-1000. / (self.rate * param(release_ms, 1., 3000., 150.))).exp();
    }
    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }
    /// The level detector must recover between sounds. Below this value it
    /// cannot perturb the f32 threshold at the lowest supported setting.
    pub fn recovering(&self) -> bool {
        self.level > 1e-11
    }
    pub fn gain_reduction_db(&self) -> f32 {
        if self.bypass {
            0.
        } else {
            -self.gain_db
        }
    }
    pub fn apply(&mut self, s: Stereo) -> Stereo {
        let s = s.map(sanitize);
        let peak = s[0].abs().max(s[1].abs());
        let a = if peak > self.level {
            self.attack
        } else {
            self.release
        };
        self.level = peak + a * (self.level - peak);
        let over = (20. * self.level.max(1e-10).log10() - self.threshold).max(0.);
        self.gain_db = -over * (1. - self.ratio.recip());
        if self.bypass {
            s
        } else {
            s.map(|x| x * gain(self.gain_db))
        }
    }
}
/// Fixed-time, stereo feedback delay with a wet-only return.
pub struct Delay {
    buffer: Vec<Stereo>,
    at: usize,
    feedback: f32,
}
impl Delay {
    pub fn new(sample_rate: u32, ms: f32, feedback: f32) -> Self {
        let length = (rate(sample_rate) * param(ms, 1., 2000., 250.) / 1000.).round() as usize;
        Self {
            buffer: vec![[0.; 2]; length],
            at: 0,
            feedback: param(feedback, -0.95, 0.95, 0.),
        }
    }
    pub fn wet(&mut self, s: Stereo) -> Stereo {
        let y = self.buffer[self.at];
        self.buffer[self.at] = core::array::from_fn(|i| sanitize(s[i]) + self.feedback * y[i]);
        self.at += 1;
        if self.at == self.buffer.len() {
            self.at = 0;
        }
        y
    }
    pub fn clear(&mut self) {
        self.buffer.fill([0.; 2]);
        self.at = 0;
    }
}
/// Accumulate dry tracks and post-fader sends for one sample frame; finalize once.
#[derive(Default)]
pub struct BusFrame {
    dry: Stereo,
    send: Stereo,
}
impl BusFrame {
    pub fn add_track(&mut self, s: Stereo, amount: f32) {
        let amount = param(amount, 0., 1., 0.);
        for (i, x) in s.into_iter().map(sanitize).enumerate() {
            self.dry[i] += x;
            self.send[i] += x * amount;
        }
    }
    pub fn finish(self, delay: &mut Delay, return_gain: f32) -> Stereo {
        let wet = delay.wet(self.send);
        let g = param(return_gain, 0., 4., 0.);
        core::array::from_fn(|i| self.dry[i] + wet[i] * g)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 0.001, "{a} != {b}");
    }
    #[test]
    fn silent_advance_preserves_every_pending_fader_step() {
        for frames in [0, 1, 117, 239, 240, 241, 1024] {
            let (mut old, mut next) = (Fader::default(), Fader::default());
            for f in [&mut old, &mut next] {
                f.set_db(-38., 240);
            }
            for _ in 0..frames {
                old.apply([0.; 2]);
            }
            next.advance_silent(frames);
            for _ in 0..244 {
                assert_eq!(old.apply([1., -1.]), next.apply([1., -1.]));
            }
        }
    }
    #[test]
    fn eq_and_compression_recover_when_the_input_stops() {
        let mut eq = Eq::new(48000);
        eq.set_db([6., -3., 2.]);
        let mut c = Compressor::new(48000);
        assert!(!eq.has_tail() && !c.recovering());
        c.apply(eq.apply([0.9, 0.2]));
        assert!(eq.has_tail() && c.recovering());
        for _ in 0..250_000 {
            c.apply(eq.apply([0.; 2]));
        }
        assert!(!eq.has_tail() && !c.recovering());
    }
    #[test]
    fn pan_energy_and_balance() {
        for i in -10..=10 {
            let [l, r] = Pan::new(i as f32 * 0.1).mono(1.);
            close(l * l + r * r, 1.);
        }
        assert_eq!(Pan::new(0.).stereo([0.3, -0.7]), [0.3, -0.7]);
        assert_eq!(Pan::new(-1.).stereo([0.3, -0.7]), [0.3, 0.]);
    }
    #[test]
    fn fader_endpoints_and_polarity() {
        let mut f = Fader::default();
        f.set_db(f32::NEG_INFINITY, 4);
        for g in [0.75, 0.5, 0.25, 0.] {
            close(f.apply([1., 1.])[0], g);
        }
        f.set_db(-6., 0);
        close(polarity(f.apply([1., 1.]), true)[0], -0.501187);
    }
    #[test]
    fn meter_and_preclipping_headroom() {
        let mut m = Meter::default();
        m.push([1.5, 0.]);
        m.push([0., 0.]);
        close(m.rms()[0], 1.5 / 2_f32.sqrt());
        assert!(m.clipped[0]);
        m.reset();
        assert_eq!(m.peak, [0.; 2]);
        assert_eq!(m.rms(), [0.; 2]);
        assert!(!m.clipped[0]);
    }
    #[test]
    fn shared_return_once() {
        for fs in [44100, 48000] {
            let mut d = Delay::new(fs, 10., 0.);
            let mut b = BusFrame::default();
            b.add_track([0.5, 0.5], 1.);
            b.add_track([0.75, 0.75], 1.);
            assert_eq!(b.finish(&mut d, 1.), [1.25; 2]);
            for _ in 1..fs / 100 {
                assert_eq!(BusFrame::default().finish(&mut d, 1.), [0.; 2]);
            }
            assert_eq!(BusFrame::default().finish(&mut d, 1.), [1.25; 2]);
            assert_eq!(BusFrame::default().finish(&mut d, 1.), [0.; 2]);
        }
    }
    #[test]
    fn eq_dc_cut_and_bypass() {
        for fs in [44100, 48000] {
            let mut e = Eq::new(fs);
            assert_eq!(e.apply([0.7, -0.3]), [0.7, -0.3]);
            e.set_db([-12., 0., 0.]);
            for _ in 0..fs / 2 {
                e.apply([1., 1.]);
            }
            close(e.apply([1., 1.])[0], 0.2511886);
            e.set_bypass(true);
            assert_eq!(e.apply([0.7, f32::NAN]), [0.7, 0.]);
        }
    }
    #[test]
    fn compressor_smooth_and_finite() {
        for fs in [44100, 48000] {
            let mut c = Compressor::new(fs);
            c.set(-18., 4., 10., 100.);
            assert_eq!(c.apply([1., 1.]), [1.; 2]);
            for _ in 0..fs / 2 {
                c.apply([1., 0.5]);
            }
            let v = c.apply([1., 0.5]);
            close(v[1], v[0] * 0.5);
            close(c.gain_reduction_db(), 13.5);
            for _ in 0..fs {
                c.apply([0., f32::NAN]);
            }
            assert!(c.gain_reduction_db() < 0.01);
            c.set_bypass(true);
            assert_eq!(c.apply([0.5, f32::INFINITY]), [0.5, 0.]);
        }
    }
}
