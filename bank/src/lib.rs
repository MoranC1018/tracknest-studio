#![forbid(unsafe_code)]
use std::f32::consts::TAU;
mod analogue;
mod body;
mod colour;
mod courses;
mod live;
mod struck;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Keys,
    Bass,
    Pluck,
    Pad,
    Lead,
    Drums,
}

#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub family: Family,
    partials: [f32; 5],
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    mode: Mode,
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Harmonic,
    Bell,
    Chorus,
    Kick,
    Snare,
    Hat,
    Tom,
    Clap,
    Shaker,
    Hammer,
    Finger,
    Muted,
    Steel,
    Ensemble,
    Brush,
    Frame,
    Punch,
    Wire,
    Pedal,
    Paired,
    Air,
    Saw,
    Brass,
    Drift,
    Upright,
    Wash,
    Live,
    Stage,
    Rim,
    Loose,
    Picked,
}

macro_rules! p {
    ($id:literal,$name:literal,$f:ident,$mode:ident,[$($h:literal),+],$a:literal,$d:literal,$s:literal,$r:literal) => {
        Preset{id:$id,name:$name,family:Family::$f,partials:[$($h),+],attack:$a,decay:$d,sustain:$s,release:$r,mode:Mode::$mode}
    };
}
pub static PRESETS: [Preset; 50] = [
    p!(
        "soft-keys",
        "Felt Keys",
        Keys,
        Harmonic,
        [0.90, 0.27, 0.17, 0.08, 0.03],
        0.006,
        0.65,
        0.26,
        0.23
    ),
    p!(
        "tine-keys",
        "Tine Keys",
        Keys,
        Bell,
        [0.89, 0.14, 0.20, 0.22, 0.1],
        0.004,
        0.8,
        0.38,
        0.34
    ),
    p!(
        "reed-organ",
        "Reed Organ",
        Keys,
        Harmonic,
        [0.8, 0.38, 0.47, 0.03, 0.13],
        0.025,
        0.21,
        0.83,
        0.16
    ),
    p!(
        "hollow-organ",
        "Hollow Organ",
        Keys,
        Harmonic,
        [0.89, 0.02, 0.63, 0.01, 0.20],
        0.012,
        0.21,
        0.92,
        0.13
    ),
    p!(
        "electric-clav",
        "Electric Clav",
        Keys,
        Harmonic,
        [0.6, 0.72, 0.52, 0.31, 0.21],
        0.002,
        0.18,
        0.26,
        0.08
    ),
    p!(
        "hammer-piano",
        "Hammer Piano",
        Keys,
        Hammer,
        [1., 0., 0., 0., 0.],
        0.0018,
        4.8,
        0.,
        0.35
    ),
    p!(
        "bright-upright",
        "Bright Upright",
        Keys,
        Upright,
        [1., 0., 0., 0., 0.],
        0.0012,
        6.,
        0.,
        0.32
    ),
    p!(
        "pure-sub",
        "Pure Sub",
        Bass,
        Harmonic,
        [1.0, 0.01, 0.0, 0.0, 0.0],
        0.012,
        0.12,
        0.91,
        0.13
    ),
    p!(
        "round-bass",
        "Round Bass",
        Bass,
        Harmonic,
        [0.9, 0.25, 0.1, 0.05, 0.04],
        0.006,
        0.17,
        0.6,
        0.16
    ),
    p!(
        "rubber-bass",
        "Rubber Bass",
        Bass,
        Chorus,
        [0.9, 0.53, 0.27, 0.1, 0.16],
        0.008,
        0.23,
        0.49,
        0.20
    ),
    p!(
        "grit-bass",
        "Grit Bass",
        Bass,
        Harmonic,
        [0.85, 0.76, 0.51, 0.22, 0.25],
        0.004,
        0.15,
        0.65,
        0.085
    ),
    p!(
        "finger-bass",
        "Finger Bass",
        Bass,
        Finger,
        [1., 0., 0., 0., 0.],
        0.0028,
        3.5,
        0.,
        0.18
    ),
    p!(
        "picked-bass",
        "Picked Bass",
        Bass,
        Picked,
        [1., 0., 0., 0., 0.],
        0.0048,
        2.9,
        0.89,
        0.087
    ),
    p!(
        "steel-strings",
        "Steel Strings",
        Pluck,
        Steel,
        [1., 0., 0., 0., 0.],
        0.0008,
        3.1,
        0.,
        0.24
    ),
    p!(
        "paired-strings",
        "Paired Strings",
        Pluck,
        Paired,
        [1., 0., 0., 0., 0.],
        0.051,
        3.2,
        0.,
        0.165
    ),
    p!(
        "palm-mute",
        "Palm Mute",
        Pluck,
        Muted,
        [1., 0., 0., 0., 0.],
        0.0007,
        0.4,
        0.,
        0.075
    ),
    p!(
        "nylon-pluck",
        "Nylon Pluck",
        Pluck,
        Harmonic,
        [0.84, 0.42, 0.19, 0.07, 0.04],
        0.003,
        0.27,
        0.1,
        0.19
    ),
    p!(
        "glass-bell",
        "Glass Bell",
        Pluck,
        Bell,
        [0.7, 0.53, 0.29, 0.14, 0.09],
        0.002,
        0.87,
        0.0,
        0.43
    ),
    p!(
        "wood-mallet",
        "Wood Mallet",
        Pluck,
        Bell,
        [0.94, 0.08, 0.17, 0.08, 0.01],
        0.002,
        0.20,
        0.02,
        0.16
    ),
    p!(
        "bright-pluck",
        "Bright Pluck",
        Pluck,
        Harmonic,
        [0.57, 0.84, 0.66, 0.23, 0.19],
        0.002,
        0.19,
        0.07,
        0.14
    ),
    p!(
        "mist-pad",
        "Mist Pad",
        Pad,
        Chorus,
        [0.93, 0.18, 0.05, 0.02, 0.01],
        0.38,
        0.42,
        0.88,
        0.83
    ),
    p!(
        "string-pad",
        "String Pad",
        Pad,
        Chorus,
        [0.73, 0.56, 0.46, 0.19, 0.15],
        0.21,
        0.36,
        0.84,
        0.65
    ),
    p!(
        "choir-pad",
        "Choir Pad",
        Pad,
        Chorus,
        [0.53, 0.2, 0.62, 0.33, 0.06],
        0.24,
        0.37,
        0.93,
        0.62
    ),
    p!(
        "halo-pad",
        "Halo Pad",
        Pad,
        Chorus,
        [0.58, 0.2, 0.03, 0.55, 0.12],
        0.3,
        0.5,
        0.86,
        0.72
    ),
    p!(
        "drift-ensemble",
        "Drift Ensemble",
        Pad,
        Ensemble,
        [1., 0., 0., 0., 0.],
        0.18,
        0.86,
        0.77,
        0.74
    ),
    p!(
        "silk-lead",
        "Silk Lead",
        Lead,
        Harmonic,
        [0.92, 0.2, 0.12, 0.04, 0.02],
        0.021,
        0.12,
        0.78,
        0.17
    ),
    p!(
        "pulse-lead",
        "Pulse Lead",
        Lead,
        Harmonic,
        [0.83, 0.02, 0.58, 0.02, 0.25],
        0.008,
        0.16,
        0.83,
        0.12
    ),
    p!(
        "brass-lead",
        "Brass Lead",
        Lead,
        Harmonic,
        [0.9, 0.58, 0.53, 0.25, 0.23],
        0.035,
        0.19,
        0.72,
        0.13
    ),
    p!(
        "detune-lead",
        "Detuned Lead",
        Lead,
        Chorus,
        [0.86, 0.75, 0.28, 0.22, 0.16],
        0.017,
        0.19,
        0.80,
        0.24
    ),
    p!(
        "air-lead",
        "Air Lead",
        Lead,
        Air,
        [1., 0., 0., 0., 0.],
        0.033,
        0.24,
        0.96,
        0.146
    ),
    p!(
        "unison-saw",
        "Unison Saw",
        Lead,
        Saw,
        [1., 0., 0., 0., 0.],
        0.011,
        0.27,
        0.86,
        0.20
    ),
    p!(
        "brass-saw",
        "Brass Saw",
        Lead,
        Brass,
        [1., 0., 0., 0., 0.],
        0.010,
        0.25,
        0.98,
        0.082
    ),
    p!(
        "drift-lead",
        "Drift Lead",
        Lead,
        Drift,
        [1., 0., 0., 0., 0.],
        0.016,
        0.18,
        0.98,
        0.042
    ),
    p!(
        "deep-kick",
        "Deep Kick",
        Drums,
        Kick,
        [1.0, 0.08, 0.0, 0.0, 0.0],
        0.002,
        0.37,
        0.,
        0.07
    ),
    p!(
        "tight-kick",
        "Tight Kick",
        Drums,
        Kick,
        [1.0, 0.4, 0.0, 0.0, 0.0],
        0.002,
        0.21,
        0.,
        0.07
    ),
    p!(
        "room-snare",
        "Room Snare",
        Drums,
        Snare,
        [0.63, 0.75, 0.0, 0.0, 0.0],
        0.002,
        0.27,
        0.,
        0.08
    ),
    p!(
        "metal-hat",
        "Metal Hat",
        Drums,
        Hat,
        [0.87, 0.4, 0.0, 0.0, 0.0],
        0.001,
        0.15,
        0.,
        0.05
    ),
    p!(
        "low-tom",
        "Low Tom",
        Drums,
        Tom,
        [0.91, 0.18, 0.0, 0.0, 0.0],
        0.003,
        0.32,
        0.,
        0.06
    ),
    p!(
        "hand-clap",
        "Hand Clap",
        Drums,
        Clap,
        [0.9, 0.0, 0.0, 0.0, 0.0],
        0.002,
        0.19,
        0.,
        0.06
    ),
    p!(
        "brush-snare",
        "Brush Snare",
        Drums,
        Brush,
        [1., 0., 0., 0., 0.],
        0.009,
        0.67,
        0.,
        0.13
    ),
    p!(
        "frame-drum",
        "Frame Drum",
        Drums,
        Frame,
        [1., 0., 0., 0., 0.],
        0.001,
        0.74,
        0.,
        0.16
    ),
    p!(
        "dry-shaker",
        "Dry Shaker",
        Drums,
        Shaker,
        [0.84, 0.0, 0.0, 0.0, 0.0],
        0.014,
        0.12,
        0.,
        0.06
    ),
    p!(
        "punch-kick",
        "Punch Kick",
        Drums,
        Punch,
        [1., 0., 0., 0., 0.],
        0.00065,
        0.48,
        0.,
        0.06
    ),
    p!(
        "wire-snare",
        "Wire Snare",
        Drums,
        Wire,
        [1., 0., 0., 0., 0.],
        0.00038,
        0.34,
        0.,
        0.06
    ),
    p!(
        "pedal-hat",
        "Pedal Hat",
        Drums,
        Pedal,
        [1., 0., 0., 0., 0.],
        0.00065,
        0.15,
        0.,
        0.04
    ),
    p!(
        "air-clap",
        "Air Clap",
        Drums,
        Wash,
        [1., 0., 0., 0., 0.],
        0.047,
        0.73,
        0.,
        0.04
    ),
    p!(
        "live-snare",
        "Live Snare",
        Drums,
        Live,
        [1., 0., 0., 0., 0.],
        0.00055,
        0.84,
        0.,
        0.04
    ),
    p!(
        "loose-hat",
        "Loose Hat",
        Drums,
        Loose,
        [1., 0., 0., 0., 0.],
        0.00045,
        0.94,
        0.,
        0.04
    ),
    p!(
        "stage-kick",
        "Stage Kick",
        Drums,
        Stage,
        [1., 0., 0., 0., 0.],
        0.0025,
        0.49,
        0.,
        0.04
    ),
    p!(
        "rim-click",
        "Rim Click",
        Drums,
        Rim,
        [1., 0., 0., 0., 0.],
        0.00045,
        0.23,
        0.,
        0.04
    ),
];
pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

impl Preset {
    pub fn stereo(&self) -> bool {
        matches!(
            self.mode,
            Mode::Air | Mode::Saw | Mode::Upright | Mode::Wash | Mode::Live | Mode::Loose
        )
    }
    /// The pieces with a second contact, shell or room response.
    pub fn has_drum_body(&self) -> bool {
        matches!(
            self.mode,
            Mode::Stage | Mode::Rim | Mode::Live | Mode::Wash | Mode::Loose
        )
    }
    pub fn legato(&self) -> bool {
        matches!(self.mode, Mode::Air | Mode::Drift | Mode::Picked)
    }
    pub fn uses_analogue(&self) -> bool {
        matches!(self.mode, Mode::Brass | Mode::Drift)
    }
    pub fn uses_live_models(&self) -> bool {
        matches!(
            self.mode,
            Mode::Live | Mode::Loose | Mode::Picked | Mode::Stage | Mode::Rim
        )
    }
    /// Struck instruments added after the original resonant bank.
    pub fn uses_struck_kit(&self) -> bool {
        matches!(self.mode, Mode::Punch | Mode::Wire | Mode::Pedal)
    }
    /// The additional resonant models require a new instrument bank.
    pub fn uses_resonators(&self) -> bool {
        matches!(
            self.mode,
            Mode::Hammer
                | Mode::Finger
                | Mode::Steel
                | Mode::Muted
                | Mode::Ensemble
                | Mode::Brush
                | Mode::Frame
        )
    }
}

/// Physical adjustments for one note. The default leaves every model unchanged.
/// All three percentages are retained when auditioning a different instrument.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Voicing {
    pub cents: i16,
    pub octave_ring: i16,
    pub drum_body: i16,
    pub string_contact: i16,
}

#[derive(Clone)]
pub struct Voice {
    p: &'static Preset,
    step: [f32; 5],
    amp: [f32; 5],
    phase: [f32; 5],
    detune_phase: f32,
    detune_step: f32,
    t: f32,
    attack: f32,
    dt: f32,
    velocity: f32,
    release_time: f32,
    release_age: f32,
    release_env: f32,
    rng: u32,
    last_noise: f32,
    noise_band: f32,
    ratio: f32,
    body: Option<Box<body::Body>>,
    hit: Option<Box<struck::Hit>>,
    layer: Option<Box<colour::Layer>>,
    legato: Option<f32>,
}
impl Voice {
    pub fn new(
        p: &'static Preset,
        midi: u8,
        velocity: f32,
        sample_rate: u32,
        seed: u32,
    ) -> Option<Self> {
        Self::tuned(p, midi, velocity, sample_rate, seed, 0)
    }
    /// Pitch the vibrating body without speeding up the envelope or changing
    /// the hit's random seed. Noise-only pieces change spectral colour.
    pub fn tuned(
        p: &'static Preset,
        midi: u8,
        velocity: f32,
        sample_rate: u32,
        seed: u32,
        cents: i16,
    ) -> Option<Self> {
        Self::tuned_with_ring(p, midi, velocity, sample_rate, seed, cents, 0)
    }
    /// Adjust the octave courses on Bright Upright, from the original sound
    /// (0%) to a harder, longer-ringing strike (100%). An override stays
    /// dormant if the player auditions or switches to a different sound.
    pub fn tuned_with_ring(
        p: &'static Preset,
        midi: u8,
        velocity: f32,
        sample_rate: u32,
        seed: u32,
        cents: i16,
        ring_percent: i16,
    ) -> Option<Self> {
        Self::voiced(
            p,
            midi,
            velocity,
            sample_rate,
            seed,
            Voicing {
                cents,
                octave_ring: ring_percent,
                ..Default::default()
            },
        )
    }

    pub fn voiced(
        p: &'static Preset,
        midi: u8,
        velocity: f32,
        sample_rate: u32,
        seed: u32,
        voicing: Voicing,
    ) -> Option<Self> {
        let Voicing {
            cents,
            octave_ring: ring_percent,
            drum_body,
            string_contact,
        } = voicing;
        if !(0..=100).contains(&ring_percent)
            || !(0..=100).contains(&drum_body)
            || !(0..=100).contains(&string_contact)
        {
            return None;
        }
        let contact = if matches!(p.mode, Mode::Picked) {
            f32::from(string_contact) / 100.
        } else {
            0.
        };
        let weight = if p.has_drum_body() {
            f32::from(drum_body) / 100.
        } else {
            0.
        };
        let ring = if matches!(p.mode, Mode::Upright) {
            f32::from(ring_percent) / 100.
        } else {
            0.
        };
        if !(8000..=384000).contains(&sample_rate) || midi > 127 || !(-600..=600).contains(&cents) {
            return None;
        }
        let dt = (sample_rate as f32).recip();
        let ratio = 2f32.powf(f32::from(cents) / 1200.);
        let hz = 440.0 * 2f32.powf((midi as f32 - 69.) / 12.) * ratio;
        let ratios = if matches!(p.mode, Mode::Bell) {
            [1., 2.01, 2.77, 4.14, 5.43]
        } else {
            [1., 2., 3., 4., 5.]
        };
        let step = ratios.map(|r| r * hz * dt);
        let mut amp = p.partials;
        let mut peak = 0.;
        for (i, a) in amp.iter_mut().enumerate() {
            if step[i] >= 0.46 {
                *a = 0.;
            }
            peak += a.abs();
        }
        if peak > 0. {
            for a in &mut amp {
                *a /= peak;
            }
        }
        let velocity = if velocity.is_finite() {
            velocity.clamp(0., 1.)
        } else {
            0.
        };
        Some(Self {
            p,
            step,
            amp,
            phase: [0.; 5],
            detune_phase: 0.,
            detune_step: if step[0] < 0.45 { step[0] * 1.006 } else { 0. },
            t: 0.,
            attack: if matches!(p.mode, Mode::Paired) {
                // Shorter vibrating lengths reach the bridge sooner.
                p.attack * (147. / hz).clamp(0.39, 1.)
            } else {
                p.attack
                    + ring * 0.0058
                    + match p.mode {
                        Mode::Wash => -0.034 * weight,
                        Mode::Live => 0.0045 * weight,
                        Mode::Stage => 0.0016 * weight,
                        _ => 0.,
                    }
            },
            dt,
            velocity,
            layer: colour::Layer::new(
                p.mode,
                hz,
                dt,
                velocity,
                seed,
                ratio,
                ring + weight + contact,
            ),
            release_time: p.release + 0.46 * ring,
            legato: None,
            body: body::Body::new(p.mode, hz, dt, velocity, seed, ratio),
            hit: struck::Hit::new(p.mode, dt, velocity, seed, ratio, weight),
            ratio,
            release_age: -1.,
            release_env: 0.,
            rng: seed | 1,
            last_noise: 0.,
            noise_band: 0.,
        })
    }
    /// Join two consecutive held notes. The caller ends the first voice
    /// on the boundary. A silent key or a repeated pitch takes a new breath.
    pub fn join(&mut self, previous: &Self, elapsed: u64, length: u64) -> bool {
        if self.velocity == 0.
            || previous.velocity == 0.
            || self.step[0] == previous.step[0]
            || elapsed == 0
            || length == 0
            || self.dt != previous.dt
        {
            return false;
        }
        use colour::Layer::*;
        match (self.layer.as_deref_mut(), previous.layer.as_deref()) {
            (Some(Air(w)), Some(Air(before))) => w.join(before, elapsed, length),
            (Some(Drift(w)), Some(Drift(before))) => w.join(before, elapsed, length),
            (Some(Electric(w)), Some(Electric(before))) => w.join(before, elapsed, length),
            _ => return false,
        }
        self.legato = Some(previous.envelope_at(previous.dt * elapsed as f32));
        true
    }
    fn envelope(&self) -> f32 {
        self.envelope_at(self.t)
    }
    fn envelope_at(&self, t: f32) -> f32 {
        if let Some(initial) = self.legato {
            let mix = (t / 0.04).min(1.);
            return initial * (1. - mix) + self.velocity * self.p.sustain * mix;
        }
        let shape = self.shape(t);
        // The stereo voices include velocity here to crossfade safely down
        // to silence. Keep the older voices' gain and rounding unchanged.
        if self.layer.is_some() {
            shape * self.velocity
        } else {
            shape
        }
    }
    fn shape(&self, t: f32) -> f32 {
        if matches!(self.p.mode, Mode::Wash | Mode::Live | Mode::Loose) && t >= self.attack {
            return ((self.attack + self.p.decay - t) / 0.08).clamp(0., 1.);
        }
        if t < self.attack {
            let a = t / self.attack;
            return if matches!(self.p.mode, Mode::Paired) {
                // A rounded pick contact keeps the onset clear of a hard edge.
                a * a * (3. - 2. * a)
            } else {
                a
            };
        }
        let x = ((t - self.attack) / self.p.decay).clamp(0., 1.);
        let y = (1. - x) * (1. - x);
        self.p.sustain + (1. - self.p.sustain) * y
    }
    pub fn release(&mut self) {
        if self.release_age < 0. && self.p.family != Family::Drums {
            self.release_env = self.envelope();
            self.release_age = 0.;
        }
    }
    pub fn finished(&self) -> bool {
        (self.release_age >= self.release_time)
            || (self.p.sustain == 0. && self.t >= self.attack + self.p.decay)
    }
    pub fn next_sample(&mut self) -> f32 {
        let [l, r] = self.next_frame();
        (l + r) * 0.5
    }
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.finished() {
            return [0.; 2];
        }
        let env = if self.release_age >= 0. {
            let f = 1. - self.release_age / self.release_time;
            self.release_env * f * f
        } else {
            self.envelope()
        };
        if let Some(model) = &mut self.layer {
            let raw = model.frame();
            self.advance();
            return raw.map(|x| (x * env * 0.83).clamp(-1., 1.));
        }
        let raw = if let Some(body) = &mut self.body {
            body.next()
        } else if let Some(hit) = &mut self.hit {
            hit.next()
        } else if self.p.family == Family::Drums {
            self.drum_sample()
        } else {
            let mut s = 0.;
            for i in 0..5 {
                if self.amp[i] == 0. {
                    continue;
                }
                let damp = if i == 0 {
                    1.
                } else {
                    1. / (1. + self.t * (i as f32) * 2.1)
                };
                s += self.amp[i] * damp * (TAU * self.phase[i]).sin();
                self.phase[i] = (self.phase[i] + self.step[i]).fract();
            }
            if matches!(self.p.mode, Mode::Chorus) {
                s = 0.76 * s + 0.24 * (TAU * self.detune_phase).sin();
                self.detune_phase = (self.detune_phase + self.detune_step).fract();
            }
            s
        };
        self.advance();
        [raw * env * self.velocity * 0.83; 2]
    }
    fn advance(&mut self) {
        self.t += self.dt;
        if self.release_age >= 0. {
            self.release_age += self.dt;
        }
    }
    fn drum_sample(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let n = (self.rng as f32 / u32::MAX as f32) * 2. - 1.;
        let difference = (n - self.last_noise) * 0.5;
        let hi = if self.ratio < 1. {
            difference * self.ratio + n * (1. - self.ratio)
        } else {
            difference - (self.ratio - 1.) * (n + self.last_noise) * 0.25
        };
        self.last_noise = n;
        self.noise_band += (n - self.noise_band) * (self.dt * 8300. * self.ratio).min(0.9);
        let mid = n - self.noise_band;
        let fall = 1. / (1. + self.t * 105.);
        let f = match self.p.mode {
            Mode::Kick => 46. + 93. * fall,
            Mode::Tom => 104. + 96. * fall,
            _ => 175. + 44. * fall,
        };
        self.phase[0] = (self.phase[0] + self.dt * f * self.ratio).fract();
        let tone = (TAU * self.phase[0]).sin();
        match self.p.mode {
            Mode::Kick => 0.9 * tone + 0.085 * fall * self.p.partials[1] * hi,
            Mode::Snare => 0.31 * tone / (1. + 13. * self.t) + 0.48 * mid + 0.19 * hi,
            Mode::Hat => 0.75 * hi + 0.18 * mid,
            Mode::Tom => 0.78 * tone + 0.13 * fall * n,
            Mode::Clap => {
                let pulse = if self.t < 0.043 && (self.t * 91.).fract() < 0.45 {
                    1.
                } else {
                    0.35
                };
                (0.66 * mid + 0.28 * hi) * pulse
            }
            Mode::Shaker => 0.53 * hi + 0.24 * n,
            _ => 0.,
        }
    }
}
/// (start beat, duration beats, MIDI note) for native preview.
pub fn audition(family: Family) -> &'static [(f32, f32, u8)] {
    match family {
        Family::Keys => &[
            (0., 0.8, 60),
            (0.5, 0.8, 64),
            (1., 1., 67),
            (1.5, 0.5, 72),
            (2., 1.65, 65),
            (2., 1.65, 69),
            (2., 1.65, 72),
        ],
        Family::Bass => &[
            (0., 0.85, 36),
            (1., 0.35, 36),
            (1.5, 0.35, 43),
            (2., 0.8, 39),
            (3., 0.7, 34),
        ],
        Family::Pluck => &[
            (0., 0.43, 64),
            (0.5, 0.43, 67),
            (1., 0.43, 71),
            (1.5, 0.43, 74),
            (2., 0.5, 72),
            (2.65, 0.41, 69),
            (3.25, 0.6, 67),
        ],
        Family::Pad => &[
            (0., 1.7, 53),
            (0., 1.7, 57),
            (0., 1.7, 60),
            (2., 1.75, 55),
            (2., 1.75, 59),
            (2., 1.75, 62),
        ],
        Family::Lead => &[
            (0., 0.72, 69),
            (0.75, 0.24, 72),
            (1., 0.85, 74),
            (2., 0.62, 72),
            (2.75, 1.05, 67),
        ],
        Family::Drums => &[
            (0., 0.2, 36),
            (0.75, 0.2, 36),
            (1.5, 0.2, 36),
            (2., 0.2, 36),
            (3., 0.2, 36),
            (3.5, 0.2, 36),
        ],
    }
}
