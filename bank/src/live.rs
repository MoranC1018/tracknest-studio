//! Low strings, a ringing snare and a pair of loose hi-hat cymbals.
//! All resonators, stochastic excitation and articulation are synthesized.
use super::{body::Partial, colour::random, struck::Band, Mode, TAU};

#[derive(Clone)]
pub(super) struct Kit {
    ring: Vec<Partial>,
    centre: Vec<Band>,
    room: [Vec<Band>; 2],
    seed: u32,
    age: f32,
    dt: f32,
    spread: f32,
}
impl Kit {
    pub(super) fn new(mode: Mode, dt: f32, v: f32, mut seed: u32, tuning: f32, body: f32) -> Self {
        let mut ring = Vec::with_capacity(26);
        let mut centre = Vec::with_capacity(6);
        let snare = matches!(mode, Mode::Live);
        let force = v * v;
        let colour = tuning * (0.67 + 0.37 * v);
        let shape = |hz: f32, q, level, loss| Band::new(hz * colour, q, level, loss, dt);
        // A lighter stick leaves a broader wash on an open cymbal. Let its
        // upper edge ring separately on each side and keep the bell central.
        let loose = if snare { 0. } else { body };
        let edge = |hz: f32, q, level, loss| Band::new(hz * tuning, q, level, loss, dt);
        let mut add = |hz: f32, amp: f32, decay: f32| {
            let f = hz * tuning * (1. + random(&mut seed) * 0.006);
            let phase = random(&mut seed) * 0.56;
            if let Some(mode) = Partial::new(f, amp, decay, phase, dt) {
                ring.push(mode);
            }
        };
        // The upper head and shell live considerably longer than the
        // stick. Both bleed into the room. Only the side bands decorrelate.
        let wash = ((v - 0.77) * 5.).clamp(0., 1.).max(loose * 0.57);
        if snare {
            // A deep shell couples a lower head to the batter. The
            // short-lived stick modes die away before the wire sound.
            add(170., 0.55 - 0.01 * body, 5.6 + 0.39 * body);
            add(175., 0.34 + 0.26 * body, 18. + 21. * body);
            add(215., 0.15, 9.);
            add(329., 0.11 - 0.025 * body, 14. - 7. * body);
            add(414., 0.128 - 0.05 * body, 9. - 2. * body);
            add(590., 0.056, 17.);
            add(866., 0.078 * force, 21.);
            add(1510., 0.10 * force, 44.);
            add(2700., 0.13 * force, 90.);
            if body > 0. {
                add(134., 0.18 * body, 7.2);
                add(154., 0.134 * body, 5.);
                add(192., 0.082 * body, 5.);
                add(199., 0.22 * body, 82.);
                add(434., 1.85 * force * body, 172.);
                add(785., 1.61 * force * body, 205.);
                add(971., 0.31 * force * body, 130.);
            }
            centre.extend([
                shape(590., 1.28, 0.122 + 0.015 * body, 8. - 1.55 * body),
                shape(1110., 2.7, 0.132 - 0.027 * body, 9.6),
                shape(2090., 1.65, 0.064 + 0.058 * force, 10.),
                shape(
                    4460. + 1090. * body,
                    1.35 + body,
                    0.058 + (0.138 + 0.054 * body) * force,
                    8. - 1.4 * body,
                ),
                shape(8800., 1.3, (0.12 - 0.05 * body) * force, 14.),
                shape(
                    2400. - 1610. * body,
                    1.3,
                    (0.30 + 0.46 * body) * force,
                    126.,
                ),
            ]);
        } else {
            // The shells couple around a few modal clusters and scatter
            // into a broad wash when struck hard near the edge.
            for (centre_hz, level) in [
                (1360., 0.036),
                (3390., 0.068),
                (4690., 0.032),
                (6550., 0.053),
                (8640., 0.046),
            ] {
                for ratio in [0.962, 0.981, 1., 1.028, 1.051] {
                    add(
                        centre_hz * ratio,
                        level * (0.72 + force) * (1. - 0.42 * loose),
                        29. - 22. * wash,
                    );
                }
            }
            centre.extend([
                shape(1420., 2.1, 0.05, 18. - 12. * wash),
                shape(3600., 5.2, 0.20 - 0.105 * loose, 16. - 11. * wash),
                shape(5570., 3.2, 0.10 + 0.08 * v, 20. - 14. * wash),
                shape(6810., 4.1, 0.12 + 0.09 * v, 26. - 20. * wash),
                shape(9820., 2.4, 0.19 * force, 29. - 22. * wash),
                shape(12100., 2.5, 0.30 * force, 94.),
            ]);
            if loose > 0. {
                centre.extend([
                    edge(326., 16., 0.214 * loose, 16.),
                    edge(902., 4., 0.11 * loose, 23.),
                    edge(203., 5., 0.076 * loose, 22.),
                    edge(4900., 8.7, 0.09 * loose, 20.),
                ]);
            }
        }
        let room = std::array::from_fn(|_| {
            let drift = 1. + 0.05 * random(&mut seed);
            if snare {
                vec![
                    shape(401. * drift, 3.6, 0.055, 5.8),
                    shape(1230. * drift, 1.8, 0.056, 6.),
                    shape(
                        (4220. + 870. * body) * drift,
                        1.5,
                        (0.062 + 0.058 * body) * force,
                        7.6,
                    ),
                ]
            } else {
                let mut sides = vec![
                    shape(3440. * drift, 3.9, 0.18 - 0.12 * loose, 15. - 11. * wash),
                    shape(5960. * drift, 2.8, 0.26 - 0.12 * loose, 18. - 13. * wash),
                    shape(9470. * drift, 1.9, 0.28 * force, 17. - 12. * wash),
                ];
                if loose > 0. {
                    sides.extend([
                        edge(3610. * drift, 21., 0.144 * loose, 15. - 8. * wash),
                        edge(5860. * drift, 11., 0.15 * loose, 16. - 12. * wash),
                        edge(9050. * drift, 14., 0.266 * loose, 16. - 12. * wash),
                        edge(11500. * drift, 5., 0.074 * loose, 12. - 9. * wash),
                    ]);
                }
                sides
            }
        });
        Self {
            ring,
            centre,
            room,
            seed,
            age: 0.,
            dt,
            spread: if snare { 0.14 } else { 1.14 + loose * 0.21 },
        }
    }
    pub(super) fn frame(&mut self) -> [f32; 2] {
        let body = self.ring.iter_mut().map(Partial::next).sum::<f32>();
        let s = random(&mut self.seed);
        let centre = body + self.centre.iter_mut().map(|b| b.next(s)).sum::<f32>();
        let width = self.spread + (1. - self.spread) * (self.age * 12.).min(1.);
        self.age += self.dt;
        std::array::from_fn(|i| {
            let noise = random(&mut self.seed);
            let air = self.room[i].iter_mut().map(|b| b.next(noise)).sum::<f32>();
            let x = centre + width * air;
            x / (1. + x * x).sqrt()
        })
    }
}

/// A short pick release excites a wound string. The pickup emphasises
/// its octave on the bottom frets. Harder strokes open up the low end.
#[derive(Clone)]
pub(super) struct Electric {
    hz: f64,
    dt: f64,
    age: u64,
    phase: f64,
    entry: f64,
    sweep: f64,
    touch: f32,
    angle: f32,
    start: f32,
    overlap: f32,
    metal: f32,
}
impl Electric {
    pub(super) fn new(hz: f32, dt: f32, v: f32, mut seed: u32) -> Self {
        Self {
            hz: hz.into(),
            dt: dt.into(),
            age: 0,
            phase: 0.,
            entry: hz.into(),
            sweep: 0.,
            touch: v,
            angle: random(&mut seed) * 0.54,
            start: 0.,
            overlap: 0.,
            metal: 1. + 0.07 * random(&mut seed),
        }
    }
    // Integrating the slide analytically also gives a sample-exact
    // crossing when scheduling a seek, without retaining earlier voices.
    fn cycles(&self, t: f64) -> f64 {
        let fret = if self.sweep > 0. {
            let x = t.min(self.sweep);
            (self.entry - self.hz) * x * (1. - 0.5 * x / self.sweep)
        } else {
            // A new pluck briefly raises tension.
            0.00055 * self.hz * (1. - (-39. * t).exp())
        };
        self.phase + self.hz * t + fret
    }
    pub(super) fn join(&mut self, previous: &Self, before: u64, length: u64) {
        let t = before as f64 * previous.dt;
        self.phase = previous.cycles(t).fract();
        self.entry = previous.hz;
        self.start = previous.at(t);
        let distance = (12. * (self.entry / self.hz).log2()).abs();
        self.sweep = (0.025 + distance * 0.011)
            .min(0.145)
            .min(length as f64 * self.dt * 0.65);
        self.overlap = (self.sweep as f32 * 0.35).min(0.003);
    }
    fn at(&self, t: f64) -> f32 {
        let theta = TAU * self.cycles(t).fract() as f32;
        let limit = 0.452
            / (self.dt
                * if t < self.sweep {
                    self.hz.max(self.entry)
                } else {
                    self.hz
                });
        let t = t as f32;
        let v = self.touch;
        let force = ((v - 0.68) * 3.8).clamp(0., 1.);
        let low = ((67. - self.hz as f32) / 11.).clamp(0., 1.);
        let ring = (-t * 0.98).exp();
        let twang = 0.21 + 0.79 * ring * ring;
        let pick = 0.28 + 0.76 * v * v;
        let fundamental = 0.63 * (1. - low) + low * (0.135 + 0.415 * force);
        let octave = 0.55 * low + 0.195 * (1. - low);
        let partials = [
            fundamental,
            octave,
            0.165 * twang * pick,
            0.047 + 0.078 * ring * pick,
            0.113 * twang * pick,
            0.072 * twang * pick,
            0.071 * ring * pick,
            0.062 * ring * pick,
            0.052 * ring * pick,
            0.049 * ring * pick,
            0.039 * ring * pick,
            0.031 * ring * pick,
        ];
        let mut out = 0.;
        let (s, c) = theta.sin_cos();
        let (mut sin, mut cos) = (theta + self.angle).sin_cos();
        for (i, amp) in partials.into_iter().enumerate() {
            if (i + 1) as f64 >= limit {
                break;
            }
            out += amp * if i % 4 >= 2 { -sin } else { sin };
            (sin, cos) = (sin * c + cos * s, cos * c - sin * s);
        }
        let time = t * self.metal;
        let knock = if self.sweep > 0. {
            let rising = self.entry < self.hz;
            let shift = if rising { 1. } else { -1. };
            let level = if rising { 0.072 } else { 0.022 };
            level
                * (1. + 0.46 * v)
                * (time * 83.).min(1.)
                * (-time * 23.).exp()
                * (TAU * time * (620. + shift * time.min(0.075) * 2530.)).sin()
        } else {
            0.046 * v * (-time * 70.).exp() * (TAU * time * 710.).sin()
        };
        out += knock + 0.035 * pick * (-time * 61.).exp() * (TAU * time * 2440.).sin();
        out *= 0.92 + 0.08 * (1. - (-12. * t).exp());
        out /= (1. + 0.42 * out * out).sqrt();
        if t < self.overlap {
            out = self.start + (out - self.start) * (t / self.overlap);
        }
        out
    }
    pub(super) fn frame(&mut self) -> [f32; 2] {
        let r = self.at(self.age as f64 * self.dt);
        self.age += 1;
        [r, r]
    }
}
