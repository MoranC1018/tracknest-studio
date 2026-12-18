//! Two opposing fractional delays. One cycle is a u64 turn so an idle strip
//! can advance by millions of frames without accumulating phase error.
use super::{param, rate, sanitize, Stereo};

struct Movement {
    hz: f32,
    depth: f32,
    wet: f32,
}
impl Movement {
    fn new(hz: f32, depth_ms: f32, wet: f32) -> Self {
        Self {
            hz: param(hz, 0.01, 2., 0.3),
            depth: param(depth_ms, 0., 5., 2.),
            wet: param(wet, 0., 1., 0.),
        }
    }
    fn approach(&mut self, to: &Self, left: u32) {
        let follow = |a: f32, b: f32| {
            if left == 1 {
                b
            } else {
                a + (b - a) / left as f32
            }
        };
        self.hz = follow(self.hz, to.hz);
        self.depth = follow(self.depth, to.depth);
        self.wet = follow(self.wet, to.wet);
    }
}

pub struct Chorus {
    rate: f32,
    current: Movement,
    target: Movement,
    frames_left: u32,
    phase: u64,
    step: u64,
    tape: Vec<Stereo>,
    pos: usize,
    tail: usize,
}

const TURN: f64 = (u64::MAX as f64) + 1.;

impl Chorus {
    /// Set the modulation speed (Hz), excursion on each side (ms) and
    /// fraction of the signal that goes through the moving taps (0 to 1).
    pub fn new(sample_rate: u32, hz: f32, depth_ms: f32, wet: f32) -> Self {
        let rate = rate(sample_rate);
        let current = Movement::new(hz, depth_ms, wet);
        let step = (f64::from(current.hz) / f64::from(rate) * TURN).round() as u64;
        Self {
            rate,
            current,
            target: Movement::new(hz, depth_ms, wet),
            frames_left: 0,
            phase: 0,
            step,
            tape: vec![[0.; 2]; (rate * 0.015).ceil() as usize + 4],
            pos: 0,
            tail: 0,
        }
    }

    /// Ramp live changes, including bypass, without resetting either tap.
    pub fn set(&mut self, hz: f32, depth_ms: f32, wet: f32) {
        let next = Movement::new(hz, depth_ms, wet);
        if next.hz != self.target.hz
            || next.depth != self.target.depth
            || next.wet != self.target.wet
        {
            self.target = next;
            self.frames_left = (self.rate * 0.025).ceil() as u32;
        }
    }

    pub fn ringing(&self) -> bool {
        self.tail != 0
    }

    fn advance(&mut self) {
        self.phase = self.phase.wrapping_add(self.step);
        if self.frames_left > 0 {
            self.current.approach(&self.target, self.frames_left);
            self.step = (f64::from(self.current.hz) / f64::from(self.rate) * TURN).round() as u64;
            self.frames_left -= 1;
        }
    }

    /// Advance a silent gap. Skip in constant time after the last sample
    /// has left the delay and the last interpolated control has settled.
    pub fn advance_silent(&mut self, mut frames: u64) {
        while frames > 0 && self.ringing() {
            self.apply([0.; 2]);
            frames -= 1;
        }
        while frames > 0 && self.frames_left > 0 {
            self.advance();
            frames -= 1;
        }
        self.phase = self.phase.wrapping_add(self.step.wrapping_mul(frames));
    }

    // Four-point Hermite interpolation retains the upper harmonics through
    // the whole sweep. The shortest tap is 5 ms so all neighbours exist.
    fn tap(&self, ch: usize, delay: f32) -> f32 {
        let n = self.tape.len();
        let i = self.pos + n - delay as usize;
        let read = |offset: usize| self.tape[if offset < n { offset } else { offset - n }][ch];
        let (a, b, c, d) = (read(i + 1), read(i), read(i - 1), read(i - 2));
        let t = delay.fract();
        b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
    }

    pub fn apply(&mut self, input: Stereo) -> Stereo {
        let input = input.map(sanitize);
        self.tape[self.pos] = input;
        if input != [0.; 2] {
            self.tail = self.tape.len()
        } else {
            self.tail = self.tail.saturating_sub(1)
        }
        let wet = self.current.wet;
        let result = if wet == 0. || self.tail == 0 {
            input
        } else {
            let turn = self.phase as f64 / TURN;
            let delta = (turn * std::f64::consts::TAU).sin() as f32 * self.current.depth;
            let delays = [10. + delta, 10. - delta];
            std::array::from_fn(|i| {
                let y = self.tap(i, delays[i] * 0.001 * self.rate);
                input[i] * (1. - wet) + y * wet
            })
        };
        self.pos += 1;
        if self.pos == self.tape.len() {
            self.pos = 0;
        }
        self.advance();
        result
    }
}
