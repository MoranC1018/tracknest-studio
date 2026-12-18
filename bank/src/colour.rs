//! Synthesized stereo voices. Build each set of modes at note-on. No samples,
//! tables of phrases or allocations on the per-frame path.
use super::{analogue, body::Partial, live, struck::Band, Mode, TAU};

pub(super) fn random(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
    (*state >> 8) as f32 / 8388608. - 1.
}

#[derive(Clone)]
pub(super) enum Layer {
    Air(Glide),
    Brass(analogue::Brass),
    Drift(analogue::Drift),
    Strings(Resonance),
    Clap(Box<Wash>),
    Kit(Box<live::Kit>),
    Electric(live::Electric),
}
impl Layer {
    pub(super) fn new(
        mode: Mode,
        hz: f32,
        dt: f32,
        v: f32,
        seed: u32,
        tuning: f32,
        response: f32,
    ) -> Option<Box<Self>> {
        let voice = match mode {
            Mode::Air => Self::Air(Glide::new(hz, dt, (v.powi(4) * 1.55).min(1.46), seed)),
            Mode::Brass => Self::Brass(analogue::Brass::new(hz, dt, v, seed)),
            Mode::Drift => Self::Drift(analogue::Drift::new(hz, dt, v, seed)),
            Mode::Upright => Self::Strings(Resonance::upright(hz, dt, v, seed, response)),
            Mode::Saw => Self::Strings(Resonance::saw(hz, dt, v, seed)),
            Mode::Wash => Self::Clap(Box::new(Wash::new(dt, v, seed, tuning, response))),
            Mode::Live | Mode::Loose => Self::Kit(Box::new(live::Kit::new(
                mode, dt, v, seed, tuning, response,
            ))),
            Mode::Picked => Self::Electric(live::Electric::new(hz, dt, v, seed, response)),
            _ => return None,
        };
        Some(Box::new(voice))
    }
    pub(super) fn frame(&mut self) -> [f32; 2] {
        match self {
            Self::Air(w) => w.air_frame(),
            Self::Brass(w) => w.frame(),
            Self::Drift(w) => w.frame(),
            Self::Strings(s) => s.frame(),
            Self::Clap(w) => w.frame(),
            Self::Kit(s) => s.frame(),
            Self::Electric(s) => s.frame(),
        }
    }
}

/// A continuous pitch and pressure trajectory shared by the legato leads.
#[derive(Clone)]
pub(super) struct Glide {
    dt: f64,
    target: f64,
    entry: f64,
    sweep: f64,
    log_ratio: f64,
    phase: f64,
    age: u64,
    mod_phase: f64,
    colour: f32,
    start_colour: f32,
}
impl Glide {
    pub(super) fn new(hz: f32, dt: f32, colour: f32, mut seed: u32) -> Self {
        Self {
            dt: dt.into(),
            target: hz.into(),
            entry: hz.into(),
            sweep: 0.,
            log_ratio: 0.,
            phase: 0.,
            age: 0,
            mod_phase: f64::from(random(&mut seed)) * 2.1,
            colour,
            start_colour: colour,
        }
    }
    // Integrating the changing frequency keeps the phase continuous over
    // boundaries even when the renderer starts in the middle of a slide.
    fn cycles(&self, t: f64) -> f64 {
        if self.sweep == 0. {
            return self.phase + self.target * t;
        }
        let sliding = t.min(self.sweep);
        self.phase
            + self.entry * self.sweep * (self.log_ratio * sliding / self.sweep).exp_m1()
                / self.log_ratio
            + self.target * (t - sliding)
    }
    fn pressure(&self, t: f64) -> f32 {
        if self.sweep == 0. {
            return self.colour;
        }
        self.start_colour + (self.colour - self.start_colour) * (t / self.sweep).min(1.) as f32
    }
    pub(super) fn join(&mut self, prev: &Self, before: u64, length: u64) {
        let t = before as f64 * prev.dt;
        self.phase = prev.cycles(t).fract();
        self.mod_phase = prev.mod_phase + t;
        self.start_colour = prev.pressure(t);
        self.entry = prev.target;
        self.log_ratio = (self.target / self.entry).ln();
        let semitones = (12. * self.log_ratio / std::f64::consts::LN_2).abs();
        self.sweep = (semitones * 0.042)
            .min(0.46)
            .min(length as f64 * self.dt * 0.72);
    }
    /// Integrated phase, instantaneous pitch, free-running LFO time, pressure.
    pub(super) fn at(&self, frame: u64) -> (f64, f32, f32, f32) {
        let t = frame as f64 * self.dt;
        let hz = if t < self.sweep {
            self.entry * (self.log_ratio * t / self.sweep).exp()
        } else {
            self.target
        };
        (
            self.cycles(t),
            hz as f32,
            (t + self.mod_phase) as f32,
            self.pressure(t),
        )
    }
    /// A breathy oscillator with variable octave pressure. Each channel
    /// sees slightly different modulation while the pitch stays centred.
    fn air_frame(&mut self) -> [f32; 2] {
        let t = self.age as f64 * self.dt;
        self.age += 1;
        let time = (t + self.mod_phase) as f32;
        let vibrato = (TAU * 4.45 * time + 0.53 * (TAU * 0.73 * time).sin()).sin();
        let drift = (TAU * 1.29 * time).sin();
        let phase = (self.cycles(t).fract() as f32) * TAU + 0.44 * vibrato + 0.20 * drift;
        let width = 0.18 + 0.14 * (TAU * 3.1 * time).sin();
        let c = self.pressure(t);
        let freq = if t < self.sweep {
            self.entry.max(self.target)
        } else {
            self.target
        };
        let mut stereo = [0.; 2];
        let harmonics = [1., 0.07 + c, 0.025 + 0.23 * c, 0.015 + 0.085 * c, 0.057 * c];
        let gain = (0.54 + 0.061 * vibrato + 0.046 * drift) / (1. + c * c).sqrt();
        for (i, a) in harmonics.into_iter().enumerate() {
            let h = (i + 1) as f32;
            if freq * f64::from(h) * self.dt >= 0.46 {
                break;
            }
            let phi = h * phase + i as f32 * 0.55;
            let spread = width * h;
            stereo[0] += a * (phi - spread).sin();
            stereo[1] += a * (phi + spread).sin();
        }
        stereo.map(|x| x * gain)
    }
}

#[derive(Clone)]
pub(super) struct Resonance {
    pair: [Vec<Partial>; 2],
    noise: [Band; 2],
    seed: u32,
}
impl Resonance {
    // Hard felt strikes two unison strings through a dispersive bridge.
    // The soundboard has broad resonances in the upper midrange.
    fn upright(hz: f32, dt: f32, v: f32, mut seed: u32, ring: f32) -> Self {
        let mut pair = std::array::from_fn(|_| Vec::with_capacity(if ring > 0. { 45 } else { 40 }));
        let hardness = v * v;
        let position = 0.105 + 0.007 * random(&mut seed);
        let stiffness = (0.00046 * (hz / 390.).sqrt()).clamp(0.0001, 0.0014);
        for n in 1..=20 {
            let h = n as f32;
            let f = hz * h * (1. + stiffness * (h * h - 1.)).sqrt();
            if f * dt > 0.46 {
                break;
            }
            let resonance = |centre: f32, width: f32| 1. / (1. + ((f - centre) / width).powi(2));
            let board = 0.44
                + 0.84 * resonance(754., 216.)
                + 1.18 * resonance(1890., 470.)
                + 0.23 * resonance(3390., 890.);
            let felt = 1. / (1. + (f / (900. + hardness * 3250.)).powi(3));
            let strike = (std::f32::consts::PI * h * position).sin();
            let level = 0.245 * board * felt * strike / h.powf(0.66)
                * (if n == 1 { 1. } else { 0.33 + hardness });
            let loss = 0.87 + 0.18 * h + 0.016 * h * h + f * 0.00012;
            // An octave course couples strongly into even modes. Keep
            // a softer fundamental for pitch, particularly on low keys.
            let (level, loss) = if ring > 0. {
                let upper = 0.20 + 1.09 * hardness;
                let octave_level = match n {
                    1 => 0.041 + 0.145 * resonance(188., 103.),
                    2 => (0.053 + 0.087 * resonance(745., 246.)) * (0.55 + 0.56 * v),
                    4 => (0.042 + 0.226 * resonance(1670., 423.)) * upper,
                    8 => 0.042 * upper * resonance(2890., 900.),
                    _ => 0.078 * level,
                };
                let rolloff = 1. / (1. + (f / (2230. + 2440. * v)).powi(4));
                let ring_loss = if n == 1 {
                    6.3
                } else {
                    3.02 + 0.29 * h + f * 0.00025
                };
                (
                    level * (1. - ring) + octave_level * rolloff * ring,
                    loss * (1. - ring) + ring_loss * ring,
                )
            } else {
                (level, loss)
            };
            let phase = random(&mut seed) * 0.35 + h * 0.17;
            for (i, modes) in pair.iter_mut().enumerate() {
                let side = if i == 0 { -1. } else { 1. };
                let shift = side * (0.0021 + 0.00039 * random(&mut seed)) * (1. - 0.86 * ring);
                let centre = 1.0019 + ring * 0.0016;
                let spread = 0.25 * h * (1. - ring) + (0.275 + 0.165 * h).min(1.1) * ring;
                for (pitch, scale, angle) in [
                    (centre + shift, 1., phase + side * spread),
                    (centre - shift, 0.34 - 0.2 * ring, phase - side * 0.19 * h),
                ] {
                    if let Some(p) = Partial::new(f * pitch, level * scale, loss, angle, dt) {
                        modes.push(p);
                    }
                }
                // Energy transfers into the upper octave through the bridge.
                // Opposing modes cancel at contact and separate as the
                // faster one decays. Keep the initial impact broad and short.
                if n == 4 && ring > 0. {
                    if let Some(p) = Partial::new(
                        f * (centre + shift),
                        -level * ring,
                        loss + 26.,
                        phase + side * spread,
                        dt,
                    ) {
                        modes.push(p);
                    }
                }
            }
        }
        if ring > 0. {
            for modes in &mut pair {
                // Brief soundboard knock and the hammer's contact noise.
                for (f, gain, loss) in [(104., 0.025, 41.), (159., 0.014, 54.), (303., 0.018, 121.)]
                {
                    if let Some(p) = Partial::new(f, ring * gain * v, loss, 0., dt) {
                        modes.push(p)
                    }
                }
            }
        }
        let noise = std::array::from_fn(|_| {
            Band::new(
                1600. + 2600. * v - ring * 840.,
                0.82,
                (0.039 + ring * 0.012) * hardness,
                133. - 40. * ring,
                dt,
            )
        });
        Self { pair, noise, seed }
    }

    // Band-limited unison. The slightly offset oscillators beat against
    // each other. A velocity-dependent filter leaves the lower voice full.
    fn saw(hz: f32, dt: f32, v: f32, mut seed: u32) -> Self {
        let mut pair = [Vec::with_capacity(72), Vec::with_capacity(72)];
        let spread = 0.0023 + 0.0016 * v;
        let cutoff = 680. + 4700. * v * v;
        // Keep the rotation radius just inside unity after f32 rounding.
        let loss = f32::EPSILON / dt;
        for n in 1..=36 {
            let h = n as f32;
            let f = hz * h;
            if f * dt > 0.46 {
                break;
            }
            let phase = random(&mut seed) * 0.055;
            let shape = 1. / (1. + (f / cutoff).powi(3));
            let hp = (f / 210.).powi(2);
            let level = 0.56 * shape / h * (hp / (1. + hp));
            for (i, modes) in pair.iter_mut().enumerate() {
                let side = if i == 0 { -1. } else { 1. };
                for (detune, weight, angle) in [
                    (0., 0.8, phase),
                    (side * spread, 0.55, phase + side * h * 0.08),
                ] {
                    if let Some(p) =
                        Partial::new(f * (1. + detune), weight * level, loss, angle, dt)
                    {
                        modes.push(p)
                    }
                }
            }
        }
        let noise = std::array::from_fn(|_| Band::new(1400., 1., 0.003 * v, 63., dt));
        Self { pair, noise, seed }
    }
    fn frame(&mut self) -> [f32; 2] {
        std::array::from_fn(|i| {
            let mut x = self.noise[i].next(random(&mut self.seed));
            for p in &mut self.pair[i] {
                x += p.next()
            }
            x / (1. + x * x).sqrt()
        })
    }
}

/// A gated clap heard through a short resonant room. Early sound is shared.
/// Independently scattered reflections fill the sides as the sound opens.
#[derive(Clone)]
pub(super) struct Wash {
    bands: [[Band; 4]; 3],
    seed: u32,
    dt: f32,
    time: f32,
    body: f32,
    cup: Option<Cup>,
}

// Brief, pitched reflections when cupped hands close. The small air pocket
// opens into a lower, fluttering resonance before the diffuse room takes over.
#[derive(Clone)]
struct Cup {
    rate: f32,
    phase: f32,
    tremolo: f32,
    palm: Band,
    room: Band,
    slap: Band,
    seed: u32,
    level: f32,
}
impl Cup {
    fn next(&mut self, t: f32) -> f32 {
        if t > 0.19 {
            return 0.;
        }
        // A broad slap followed by the two cavities formed as the hands
        // meet. The palm modes are short enough to hear as one attack.
        let contact = if t < 0.075 {
            let noise = random(&mut self.seed);
            let smack = ((t - 0.004) / 0.009).clamp(0., 1.) * ((0.027 - t) / 0.012).clamp(0., 1.);
            let edge = (1. - ((t - 0.018) / 0.029).clamp(0., 1.)).powi(2);
            self.palm.next(noise) * smack + self.slap.next(noise) * edge
        } else {
            0.
        };
        let shift = ((t - 0.038) / 0.002).clamp(0., 1.);
        let spread = (t * 11.).min(1.);
        self.tremolo += self.rate * 16.;
        let hz =
            1310. - shift * 615. + (26. + spread * 34. + 12. * shift) * (self.tremolo * TAU).sin();
        self.phase = (self.phase + hz * self.rate).fract();
        let envelope = ((t - 0.022) / 0.007).clamp(0., 1.)
            * (1. - ((t - 0.065) / 0.085).clamp(0., 1.))
            * (0.46 + 0.54 * shift);
        let (s, c) = (self.phase * TAU).sin_cos();
        let harmonic = ((0.46 - 2. * hz * self.rate) * 12.).clamp(0., 1.);
        self.level * (contact + envelope * (s + 0.98 * harmonic * s * c))
    }
}
impl Wash {
    fn new(dt: f32, v: f32, mut seed: u32, tuning: f32, body: f32) -> Self {
        let bands = std::array::from_fn(|_| {
            let shift = tuning * (1. + 0.045 * random(&mut seed));
            [
                Band::new(
                    (680. + 25. * body) * shift,
                    5.4 + 3.35 * body,
                    0.133 + 0.012 * body,
                    0.,
                    dt,
                ),
                Band::new(
                    (1270. - 42. * body) * shift,
                    4.2 + 0.9 * body,
                    0.078 + 0.045 * body,
                    0.,
                    dt,
                ),
                Band::new(2300. * shift, 3.5, 0.060 * v, 0., dt),
                Band::new(4700. * shift, 2.1, (0.058 - 0.042 * body) * v * v, 0., dt),
            ]
        });
        Self {
            bands,
            seed,
            dt,
            time: 0.,
            body,
            cup: (body > 0.).then(|| Cup {
                rate: dt * tuning,
                phase: 0.,
                tremolo: 0.46 + 0.06 * random(&mut seed),
                palm: Band::new(540. * tuning, 4.5, 0.48, 0., dt),
                room: Band::new(274. * tuning, 4.2, 0.20, 2.5, dt),
                slap: Band::new(2870. * tuning, 2.45, 0.42, 0., dt),
                seed: seed.rotate_right(11),
                level: body * (0.150 + 0.152 * v),
            }),
        }
    }
    fn frame(&mut self) -> [f32; 2] {
        let t = self.time;
        self.time += self.dt;
        let [direct, l, r] = self.bands.each_mut().map(|bands| {
            let x = random(&mut self.seed);
            bands.iter_mut().map(|b| b.next(x)).sum::<f32>()
        });
        let distance = ((t - 0.04 - self.body * 0.046) * (8. - 0.9 * self.body)).clamp(0., 1.);
        // Open into a diffuse, gradually decaying room instead of a
        // plateau with a sharp gate. Keep the neutral envelope exact.
        let env = (-((t - (0.30 - 0.035 * self.body)).max(0.)) * (17. - 6.6 * self.body)).exp();
        let direct = if let Some(cup) = &mut self.cup {
            let release = ((t - 0.059) * 12.).clamp(0., 1.);
            let contact = (1. - t / 0.031).clamp(0., 1.);
            let noise = 1. - self.body * (1. - release) * (0.68 - 0.27 * contact);
            let tail = cup.room.next(random(&mut cup.seed)) * self.body;
            direct * noise * (1. - 0.32 * self.body * distance)
                + cup.next(t)
                + tail * distance * 0.31
        } else {
            direct
        };
        [l, r].map(|wet| {
            ((1. - 0.62 * distance) * direct
                + (0.19 - 0.073 * self.body + (0.76 + 0.18 * self.body) * distance) * wet)
                * env
        })
    }
}
