//! Two mono lead voices. Brass uses a band-limited saw and moving filters.
//! Drift builds the changing spectrum of three free-running oscillators from
//! their phase integrals, so a queued slide does not need a per-note buffer.
use super::{
    colour::{random, Glide},
    TAU,
};

#[derive(Clone, Default)]
struct Filter {
    band: f32,
    low: f32,
}
impl Filter {
    // Trapezoidal state-variable filter. 'g' is tan(pi*cutoff/rate).
    fn step(&mut self, x: f32, g: f32, damping: f32) -> (f32, f32) {
        let high = (x - self.low - (g + damping) * self.band) / (1. + g * (g + damping));
        let band = self.band + g * high;
        self.band = band + g * high;
        let low = self.low + g * band;
        self.low = low + g * band;
        (low, high)
    }
}

fn pole(state: &mut f32, x: f32, g: f32) -> f32 {
    let delta = (x - *state) * g / (1. + g);
    let y = *state + delta;
    *state = y + delta;
    y
}
fn warp(hz: f32, dt: f32) -> f32 {
    (std::f32::consts::PI * (hz * dt).min(0.445)).tan()
}

// Smooth the reset over one sample on either side, avoiding the hard
// discontinuity of a naive oscillator when playing higher on the keyboard.
fn saw(phase: f32, step: f32) -> f32 {
    let edge = if phase < step {
        (1. - phase / step).powi(2)
    } else if phase + step > 1. {
        -((phase - 1.) / step + 1.).powi(2)
    } else {
        0.
    };
    (2. * phase - 1. + edge) * ((0.46 - step) * 12.).clamp(0., 1.)
}

#[derive(Clone)]
pub(super) struct Brass {
    dt: f32,
    age: u64,
    step: f32,
    phase: f32,
    lfo: f32,
    opening: f32,
    body: Filter,
    bell: Filter,
    base: f32,
    air: f32,
    top: f32,
    bottom_g: f32,
    tilt_g: f32,
}

impl Brass {
    pub(super) fn new(hz: f32, dt: f32, velocity: f32, mut seed: u32) -> Self {
        Self {
            dt,
            age: 0,
            step: hz * dt,
            phase: 0.50 + 0.004 * random(&mut seed),
            lfo: random(&mut seed) * TAU,
            opening: 950. + velocity.powi(2) * 8300.,
            body: Filter::default(),
            bell: Filter::default(),
            base: 0.,
            air: 0.,
            top: 0.,
            bottom_g: warp(160., dt),
            tilt_g: warp(1790., dt),
        }
    }
    pub(super) fn frame(&mut self) -> [f32; 2] {
        let t = self.age as f32 * self.dt;
        self.age += 1;
        let vibrato = (TAU * 3.54 * t + self.lfo).sin();
        let step = (self.step * (1. + 0.004 * vibrato * (t * 12.).min(1.))).min(0.49);
        let x = saw(self.phase, step);
        self.phase = (self.phase + step).fract();
        let reed = x - pole(&mut self.base, x, self.bottom_g);
        let (_, body) = self.body.step(reed, self.bottom_g, 0.98);
        let air = pole(&mut self.air, body, self.tilt_g);
        let tone = air + 0.38 * (body - air);
        let cutoff = 470. + self.opening / (1. + 0.65 * t + 0.65 * t * t * t);
        let g = warp(cutoff, self.dt);
        let (bell, _) = self.bell.step(tone, g, 1.);
        let out = pole(&mut self.top, bell, g);
        // Bring the direct attack forward before the longer filter sweep.
        let level = (0.042 + 0.958 * (-0.347 * t * t).exp()) * (0.89 + 0.11 * (-5. * t).exp());
        [0.65 * level * out; 2]
    }
}

#[derive(Clone)]
pub(super) struct Drift {
    clock: Glide,
    dt: f32,
    age: u64,
    turns: f64,
}

impl Drift {
    pub(super) fn new(hz: f32, dt: f32, velocity: f32, seed: u32) -> Self {
        Self {
            clock: Glide::new(hz, dt, velocity, seed),
            dt,
            age: 0,
            turns: 0.,
        }
    }
    pub(super) fn join(&mut self, prev: &Self, before: u64, length: u64) {
        // The main phase wraps at joins. Keep its complete turns too, so
        // the detuned oscillators stay continuous across the whole phrase.
        self.turns = prev.turns + prev.clock.at(before).0.floor();
        self.clock.join(&prev.clock, before, length);
    }
    pub(super) fn frame(&mut self) -> [f32; 2] {
        let (cycles, hz, time, v) = self.clock.at(self.age);
        self.age += 1;
        let phase = cycles.fract() as f32;
        let (motion, quadrature) = (TAU * 3.54 * time).sin_cos();
        let wobble = (TAU * 0.74 * time).sin();
        let main = phase * TAU + hz * (0.00114 * motion + 0.00012 * wobble);
        let detune = ((self.turns + cycles) * 0.0072).fract() as f32 * TAU;
        let spread = detune + hz * (0.00031 * quadrature - 0.00023 * wobble);
        let (sin, cos) = main.sin_cos();
        let (sin2, cos2) = (main + spread).sin_cos();
        let (sin3, cos3) = (main - spread).sin_cos();
        let (mut a, mut b, mut c, mut d, mut e, mut f) = (sin, cos, sin2, cos2, sin3, cos3);
        let cutoff = (761. + 12100. * v.powi(8)).max(1.19 * hz);
        let mut output = 0.;
        for n in 1..=22 {
            let freq = hz * n as f32;
            if freq * self.dt >= 0.46 || freq > cutoff * 2.8 {
                break;
            }
            let low = (540. / freq).powi(4);
            let tilt = (freq / 2280.).powi(2);
            let high = (freq / cutoff).powi(16);
            let colour = ((1. + low) * (1. + tilt) * (1. + high)).sqrt().recip();
            let fade = ((0.46 - freq * self.dt) * 20.).min(1.);
            // Offset the two outer voices in opposite directions. A stronger
            // centre holds the pitch as the higher harmonics sweep in and out.
            let partial = match n {
                1 => 1.09 * a + 0.65 * c - 0.04 * e,
                2 => a + 0.71 * c + 0.12 * e,
                _ => a + 0.83 * c + 0.18 * e,
            };
            output += fade * colour * partial / n as f32;
            (a, b) = (a * cos + b * sin, b * cos - a * sin);
            (c, d) = (c * cos2 + d * sin2, d * cos2 - c * sin2);
            (e, f) = (e * cos3 + f * sin3, f * cos3 - e * sin3);
        }
        [output * 0.39 / (0.55 + 0.77 * v); 2]
    }
}
