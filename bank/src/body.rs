//! Original struck, plucked and bowed resonances. Each partial has its own
//! phase, tuning and loss. Precompute rotations once per note, on the worker.
use super::{Mode, TAU};

#[derive(Clone, Copy)]
pub(super) struct Partial {
    x: f32,
    y: f32,
    cos: f32,
    sin: f32,
}
impl Partial {
    pub(super) fn new(freq: f32, level: f32, loss: f32, phase: f32, dt: f32) -> Option<Self> {
        if freq * dt > 0.46 || level.abs() < 0.00001 {
            return None;
        }
        let (sin, cos) = (freq * TAU * dt).sin_cos();
        let (y, x) = phase.sin_cos();
        let scale = (-loss * dt).exp();
        Some(Self {
            x: x * level,
            y: y * level,
            cos: cos * scale,
            sin: sin * scale,
        })
    }
    #[inline]
    pub(super) fn next(&mut self) -> f32 {
        let x = self.x * self.cos - self.y * self.sin;
        self.y = self.x * self.sin + self.y * self.cos;
        self.x = x;
        self.y
    }
}
#[derive(Clone)]
pub(super) struct Body {
    modes: Vec<Partial>,
    seed: u32,
    noise: f32,
    decay: f32,
    low: f32,
    high: f32,
    slow: f32,
    fast: f32,
    depth: f32,
    pick: Option<Box<crate::courses::Pick>>,
}
impl Body {
    pub(super) fn new(
        kind: Mode,
        hz: f32,
        dt: f32,
        v: f32,
        seed: u32,
        tuning: f32,
    ) -> Option<Box<Self>> {
        use Mode::*;
        if !matches!(
            kind,
            Hammer | Finger | Steel | Muted | Ensemble | Brush | Frame | Paired
        ) {
            return None;
        }
        let mut b = Self {
            modes: Vec::with_capacity(if matches!(kind, Paired) {
                7 + 2 * ((16500f32.min(0.465 / dt) / hz) as usize).min(88)
            } else {
                42
            }),
            seed: seed.rotate_left(17) ^ 0x5629_0321,
            noise: 0.,
            decay: 0.,
            low: 0.,
            high: 0.,
            slow: 0.,
            fast: 0.,
            depth: 1.,
            pick: None,
        };
        let mut tone = |freq: f32, level: f32, loss: f32, phase: f32| {
            if let Some(mode) = Partial::new(freq, level, loss, phase, dt) {
                b.modes.push(mode);
            }
        };
        let mut state = seed.wrapping_add(0x35ce_171f);
        let mut variation = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 8388608. - 1.
        };
        let intensity = v * v;
        let drift = variation();
        let (noise, loss, lo, hi) = match kind {
            Hammer | Finger | Steel | Muted => {
                // Hammer position and pick position set spectral notches.
                // A short, damped stroke still has an audible contact transient.
                let (position, stiffness, base, tilt, decay, damping, level) = match kind {
                    Hammer => (0.113, 0.00019, 0.29, 1.06, 0.66, 0.19, 0.43),
                    Finger => (0.273, 0.000038, 0.14, 1.08, 1.14, 0.26, 0.56),
                    Muted => (0.19, 0.000075, 0.20, 0.84, 12., 0.49, 0.46),
                    _ => (0.18, 0.000075, 0.13, 0.85, 1.4, 0.22, 0.38),
                };
                let position = position + drift * 0.011;
                let brightness = base + 0.87 * intensity;
                for n in 1..=26 {
                    let h = n as f32;
                    let f = hz * h * (1. + stiffness * (h * h - 1.)).sqrt();
                    let touch = (std::f32::consts::PI * h * position).sin();
                    let shape = touch * (1. - 0.31 * variation()) / h.powf(tilt);
                    // The soundboard reinforces some pitches and absorbs
                    // others. A felt hammer excites much less top end than
                    // a steel pick, even with the same MIDI velocity.
                    let mode = |centre: f32, width: f32| 1. / (1. + ((f - centre) / width).powi(2));
                    let rolloff = match kind {
                        Hammer => {
                            let weight = 0.55 + 0.65 * mode(296., 111.) + 0.58 * mode(488., 108.);
                            weight * (f / 190.).min(1.)
                                / (1. + (f / (440. + intensity * 850.)).powi(4))
                        }
                        Steel | Muted => {
                            let air = 0.55
                                + 1.2 * mode(109., 21.)
                                + 1.15 * mode(208., 27.)
                                + 0.4 * mode(302., 52.)
                                + 0.32 * mode(560., 45.)
                                + 0.49 * mode(3200., 900.);
                            air / (1. + (f / (780. + brightness * 7200.)).powi(2))
                        }
                        _ => 1. / (1. + (f / (300. + brightness * 1650.)).powi(2)),
                    };
                    let a = level * shape * rolloff * (if n == 1 { 1. } else { brightness });
                    let phase = variation() * (0.55 + h * 0.13);
                    let loss = decay
                        + damping * h * (0.52 + 0.07 * h)
                        + 0.00010 * f
                        + variation().abs() * 0.18 * h;
                    tone(f, a, loss, phase);
                    if matches!(kind, Hammer) && n < 9 {
                        tone(f * 1.0017, a * 0.54, loss * 0.94, phase + 0.72);
                        tone(f * 0.9988, a * 0.32, loss * 2.4, phase - 0.62);
                    } else if matches!(kind, Steel | Muted) && n < 8 {
                        tone(
                            f * (1.003 + variation() * 0.002),
                            a * 0.42,
                            loss + 11.,
                            phase + 0.8,
                        );
                    }
                }
                let (body, noise) = match kind {
                    Hammer => (0.046, 0.026),
                    Finger => (0.059, 0.065),
                    Muted => (0.115, 0.163),
                    _ => (0.084, 0.23),
                };
                for (freq, amp, d) in [
                    (107., 0.7, 36.),
                    (212., 1., 45.),
                    (398., 0.63, 64.),
                    (762., 0.51, 93.),
                ] {
                    tone(freq, body * amp * (0.44 + v), d, variation() * 1.7);
                }
                b.depth = 1.55;
                (
                    noise * (0.21 + intensity),
                    if matches!(kind, Muted) { 54. } else { 102. },
                    700.,
                    2800. + v * 8700.,
                )
            }
            Ensemble => {
                // Groups of slightly detuned players move past one another.
                for octave in [0.5, 1., 2.] {
                    for detune in [-0.0042, -0.0007, 0.0037] {
                        for h in 1..=4 {
                            let h = h as f32;
                            let f = hz * octave * h * (1. + detune + 0.00075 * variation());
                            let level = if octave == 1. {
                                0.188
                            } else if octave == 0.5 {
                                0.072
                            } else {
                                0.051
                            };
                            tone(
                                f,
                                level / h.powf(1.7 - v) / (1. + (f / (720. + v * 2600.)).powi(2)),
                                0.,
                                variation() * TAU,
                            );
                        }
                    }
                }
                (0.014, 2.7, 80., 620.)
            }
            Paired => {
                crate::courses::excite(&mut b.modes, hz, dt, v, variation);
                b.pick = Some(Box::new(crate::courses::Pick::new(dt, v, drift)));
                (0., 0., 0., 0.)
            }
            Brush | Frame => {
                let brush = matches!(kind, Brush);
                let root = (if brush { 176. } else { 89. }) * (1. + drift * 0.029) * tuning;
                for (ratio, level, loss) in [
                    (1., 0.66, 6.),
                    (1.55, 0.38, 12.),
                    (2.13, 0.34, 22.),
                    (2.64, 0.25, 15.),
                    (3.33, 0.16, 23.),
                    (4.8, 0.1, 36.),
                    (6.35, 0.09, 48.),
                ] {
                    let level = level * (if ratio == 1. { 1. } else { 0.37 + intensity });
                    tone(
                        root * ratio,
                        level * (if brush { 0.27 } else { 0.72 }),
                        loss,
                        variation() * 1.8,
                    );
                }
                if brush {
                    (0.78, 8.6, 410., 2700. + v * 11900.)
                } else {
                    (0.31, 34., 350., 1100. + v * 6300.)
                }
            }
            _ => unreachable!(),
        };
        b.noise = noise;
        b.decay = (-loss * dt).exp();
        b.slow = 1. - (-TAU * lo * dt).exp();
        b.fast = 1. - (-TAU * hi * dt).exp();
        Some(Box::new(b))
    }
    #[inline]
    pub(super) fn next(&mut self) -> f32 {
        let mut signal = 0.;
        for m in &mut self.modes {
            signal += m.next();
        }
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let flow = (self.seed >> 8) as f32 / 8388608. - 1.;
        if let Some(pick) = &mut self.pick {
            signal += pick.next(flow);
        }
        self.low += (flow - self.low) * self.slow;
        self.high += (flow - self.high) * self.fast;
        self.noise *= self.decay;
        let x = (signal + (self.high - self.low) * self.noise) * self.depth;
        x / (1. + x * x).sqrt()
    }
}
