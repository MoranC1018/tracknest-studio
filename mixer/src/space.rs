//! Wet-only time effects. Storage is allocated on construction, never per
//! sample. The same engines serve live playback and file rendering.
use super::{param, rate, sanitize, Stereo, TAU};

pub struct Echo {
    tape: Vec<Stereo>,
    cursor: usize,
}
impl Echo {
    /// Six seconds covers a half-note at 20 BPM.
    pub fn new(sample_rate: u32) -> Self {
        Self {
            tape: vec![[0.; 2]; rate(sample_rate) as usize * 6 + 2],
            cursor: 0,
        }
    }
    pub fn wet(&mut self, input: Stereo, frames: f64, feedback: f32) -> Stereo {
        let len = self.tape.len();
        let delay = if frames.is_finite() {
            frames.clamp(1., (len - 1) as f64)
        } else {
            1.
        };
        let at = (self.cursor + len - delay as usize) % len;
        let x = self.tape[at];
        let y = self.tape[if at == 0 { len - 1 } else { at - 1 }];
        let mix = delay.fract() as f32;
        let out = std::array::from_fn(|i| x[i] + (y[i] - x[i]) * mix);
        let fb = param(feedback, -0.95, 0.95, 0.);
        self.tape[self.cursor] = std::array::from_fn(|i| sanitize(input[i]) + fb * out[i]);
        self.cursor = (self.cursor + 1) % len;
        out
    }
    pub fn clear(&mut self) {
        self.tape.fill([0.; 2]);
        self.cursor = 0;
    }
}
struct Line {
    data: Vec<f32>,
    cursor: usize,
}
impl Line {
    fn new(rate: f32, ms: f32) -> Self {
        Self {
            data: vec![0.; ((rate * ms * 0.001).round() as usize) | 1],
            cursor: 0,
        }
    }
    fn read(&self) -> f32 {
        self.data[self.cursor]
    }
    fn write(&mut self, x: f32) {
        self.data[self.cursor] = if x.abs() < 1.0e-25 { 0. } else { x };
        self.cursor += 1;
        if self.cursor == self.data.len() {
            self.cursor = 0
        }
    }
    fn clear(&mut self) {
        self.data.fill(0.);
        self.cursor = 0
    }
    fn diffuse(&mut self, x: f32) -> f32 {
        let delayed = self.read();
        let out = delayed - 0.62 * x;
        self.write(x + 0.62 * out);
        out
    }
}
/// Eight damped resonators with an energy-preserving mixing matrix.
/// Short input allpasses break up repeating taps without widening the dry path.
pub struct Room {
    rate: f32,
    pre: Vec<Stereo>,
    at: usize,
    lead: usize,
    first: [usize; 2],
    spread: [[Line; 3]; 2],
    lines: [Line; 8],
    losses: [f32; 8],
    low: [f32; 8],
    damping: f32,
    rumble: Stereo,
    high_pass: f32,
}
impl Room {
    pub fn new(sample_rate: u32) -> Self {
        let rate = rate(sample_rate);
        let mut room = Self {
            rate,
            pre: vec![[0.; 2]; (rate * 0.28).ceil() as usize + 2],
            at: 0,
            lead: 0,
            first: [3.07, 7.31].map(|ms| (rate * 0.001 * ms).round() as usize),
            spread: [[2.71, 4.93, 8.39], [3.73, 6.59, 9.91]]
                .map(|row| row.map(|ms| Line::new(rate, ms))),
            lines: [20.17, 24.97, 28.13, 31.69, 34.93, 39.07, 43.87, 48.67]
                .map(|ms| Line::new(rate, ms)),
            losses: [0.; 8],
            low: [0.; 8],
            damping: 0.,
            rumble: [0.; 2],
            high_pass: 1. - (-TAU * 86. / rate).exp(),
        };
        room.configure(1.4, 12., 0.42);
        room
    }
    /// RT60 in seconds, added pre-delay in milliseconds and high-frequency
    /// absorption from zero (bright) to one (dark).
    pub fn configure(&mut self, decay: f32, pre_ms: f32, damping: f32) {
        let seconds = param(decay, 0.15, 9., 1.4);
        self.lead = (param(pre_ms, 0., 250., 12.) * self.rate * 0.001).round() as usize;
        let hz = 18000. * 0.042_f32.powf(param(damping, 0., 1., 0.42));
        self.damping = 1. - (-TAU * hz.min(self.rate * 0.46) / self.rate).exp();
        for (g, line) in self.losses.iter_mut().zip(&self.lines) {
            *g = 10_f32.powf(-3. * line.data.len() as f32 / (seconds * self.rate));
        }
    }
    pub fn clear(&mut self) {
        self.at = 0;
        self.pre.fill([0.; 2]);
        self.low = [0.; 8];
        self.rumble = [0.; 2];
        for line in self
            .lines
            .iter_mut()
            .chain(self.spread.iter_mut().flatten())
        {
            line.clear();
        }
    }
    pub fn wet(&mut self, input: Stereo) -> Stereo {
        let n = self.pre.len();
        self.pre[self.at] = input.map(sanitize);
        let mut s = [0.; 2];
        for (i, x) in s.iter_mut().enumerate() {
            let a = self.pre[(self.at + n - self.lead - self.first[i]) % n][i];
            let b = self.pre[(self.at + n - self.lead - self.first[1 - i] * 2) % n][1 - i];
            *x = 0.87 * a + 0.29 * b;
            self.rumble[i] += (*x - self.rumble[i]) * self.high_pass;
            *x -= self.rumble[i];
            for t in &mut self.spread[i] {
                *x = t.diffuse(*x);
            }
        }
        self.at = (self.at + 1) % n;

        let mut mixed = [0.; 8];
        let mut out = s.map(|x| x * 0.27);
        for (i, line) in self.lines.iter().enumerate() {
            let v = line.read();
            self.low[i] += self.damping * (v - self.low[i]);
            mixed[i] = self.low[i] * self.losses[i];
            // Apply absorption to the first wall reflection as well as its recirculation.
            out[i & 1] += self.low[i] * if i & 2 == 0 { 0.44 } else { -0.44 };
        }
        // A normalized Hadamard transform has unit gain, so decay is
        // determined by actual line length instead of iteration count.
        for stride in [1, 2, 4] {
            for pair in mixed.chunks_exact_mut(stride * 2) {
                for j in 0..stride {
                    let (a, b) = (pair[j], pair[j + stride]);
                    pair[j] = a + b;
                    pair[j + stride] = a - b;
                }
            }
        }
        for (i, line) in self.lines.iter_mut().enumerate() {
            let send = s[i & 1] * if i & 4 == 0 { 0.38 } else { -0.38 };
            line.write(send + mixed[i] * std::f32::consts::FRAC_1_SQRT_2 * 0.5);
        }
        out
    }
}
