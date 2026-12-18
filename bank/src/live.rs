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
    lift: f64,
    held_octave: f32,
    touch: f32,
    angle: f32,
    start: f32,
    overlap: f32,
    metal: f32,
    contact: Option<Contact>,
}
impl Electric {
    pub(super) fn new(hz: f32, dt: f32, v: f32, mut seed: u32, amount: f32) -> Self {
        Self {
            hz: hz.into(),
            dt: dt.into(),
            age: 0,
            phase: 0.,
            entry: hz.into(),
            sweep: 0.,
            lift: 0.,
            held_octave: 0.,
            touch: v,
            angle: random(&mut seed) * 0.54,
            start: 0.,
            overlap: 0.,
            metal: 1. + 0.07 * random(&mut seed),
            contact: (amount > 0.).then(|| Contact::new(amount, &mut seed, hz, v)),
        }
    }
    // Integrating the slide analytically also gives a sample-exact
    // crossing when scheduling a seek, without retaining earlier voices.
    fn cycles(&self, t: f64) -> f64 {
        let fret = if self.sweep > 0. {
            // With a light grip the finger crosses the fret before the
            // vibrating length changes. Integrate the held pitch first.
            let x = (t - self.lift).clamp(0., self.sweep);
            (self.entry - self.hz) * (t.min(self.lift) + x * (1. - 0.5 * x / self.sweep))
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
        let travel = self
            .contact
            .as_ref()
            .map_or(0., |c| 0.039 * c.amount as f64);
        self.sweep = (0.025 + distance * 0.011 + travel)
            .min(0.145)
            .min(length as f64 * self.dt * 0.65);
        if let Some(c) = &mut self.contact {
            self.lift = (self.sweep * 0.81 * f64::from(c.amount))
                .min(length as f64 * self.dt * 0.89 - self.sweep);
            if previous.contact.is_some() {
                self.held_octave = previous.octave_phase(t as f32);
            }
            c.excite(self.hz as f32, self.touch, true);
        }
        self.overlap = (self.sweep as f32 * 0.35).min(0.003);
    }
    // The two planes of the vibrating string move independently at the
    // pickup. Keep the old offset while the string is audible, then ease
    // it out while the finger damps the string between frets.
    fn octave_phase(&self, t: f32) -> f32 {
        if self.sweep > 0. {
            let x = ((t / self.sweep as f32 - 0.44) * 2.5).clamp(0., 1.);
            return self.held_octave * (1. - x * x * (3. - 2. * x));
        }
        let hz = self.hz as f32;
        let low = ((63. - hz) / 9.).clamp(0., 1.);
        let length = ((hz - 32.) / 24.).clamp(0., 1.);
        let x = (t * 77.).min(18.);
        -6.9 * low * length * length * (1. - (1. + x) * (-x).exp())
    }
    fn at(&self, t: f64) -> f32 {
        let theta = TAU * self.cycles(t).fract() as f32;
        let limit = 0.452
            / (self.dt
                * if t < self.sweep + self.lift {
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
        if let Some(contact) = &self.contact {
            out += contact.amount * (contact.response(self, theta, t, limit) - out);
        }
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

// A fretted string loses energy briefly as the player crosses the fret.
// At low pressure the finger excites the windings before the new note
// settles. This auxiliary model is optional so old performances still use
// the original pickup, right down to phase and envelope.
#[derive(Clone)]
struct Contact {
    amount: f32,
    position: f32,
    speed: f32,
    phase: f32,
    side: f32,
    modes: [(f32, f32); 14],
}

impl Contact {
    fn new(amount: f32, seed: &mut u32, hz: f32, v: f32) -> Self {
        let mut result = Self {
            amount,
            position: 0.15 + 0.034 * random(seed),
            speed: 1. + 0.035 * random(seed),
            phase: 2.7 * random(seed),
            side: 1. + 0.025 * random(seed),
            modes: [(0., 0.); 14],
        };
        result.excite(hz, v, false);
        result
    }

    // Pluck position, pickup response and mode losses do not change
    // during a note. Recalculate them only on a new attack or a slide.
    fn excite(&mut self, hz: f32, v: f32, slide: bool) {
        let low = ((63. - hz) / 9.).clamp(0., 1.);
        let edge = (1. - low) * Self::edge(v);
        let excitation = (self.position + 0.035 * (1. - v) + if slide { 0.062 } else { 0. })
            * std::f32::consts::PI;
        for (i, mode) in self.modes.iter_mut().enumerate() {
            let f = (i + 7) as f32;
            let comb = (f * excitation).sin() * (0.9 + 0.3 * (f * 1.08).cos());
            // String motion drives the neck through two broad resonances.
            let freq = hz * f;
            let peak = |centre: f32, width: f32| (1. - ((freq - centre) / width).abs()).max(0.);
            let neck = peak(467. * self.side, 102.) + 0.84 * peak(690., 110.);
            let wire = peak(1030., 180.);
            let color =
                0.42 + neck * 1.09 + wire * (0.70 * (1. - low) + if slide { 0.70 } else { 0. });
            let band = 0.012 + 0.006 * comb;
            let loss = (1.33 + 0.121 * f) * (1. - 0.36 * neck);
            let wound = (1. - ((hz - 38.) / 12.).abs()).clamp(0., 1.);
            let glint = if slide { 0.96 } else { 0.61 + 0.21 * low };
            let loss = loss * (1. - 0.89 * neck * wound);
            let edge_pick = 0.053 * edge * (peak(467., 113.) + 0.28 * peak(1050., 170.));
            // The seventh mode is close to a point of maximum travel on
            // the lower string. A sliding finger lets the next node ring.
            let bloom = match i {
                0 => 0.024 * low * (1. - 0.85 * wound) * if slide { 0.12 } else { 1. },
                2 if slide => 0.009,
                5 if slide => 0.019,
                6 if slide => 0.020,
                6 => 0.012 * wound,
                _ => 0.,
            };
            let loss = if slide && (5..=7).contains(&i) {
                1.73
            } else {
                loss
            };
            *mode = (
                band * glint * color * (7. / f).sqrt() + edge_pick + bloom,
                loss,
            );
        }
    }
    fn edge(v: f32) -> f32 {
        // Soft strokes allow more fret rattle. At harder velocities the
        // note carries and the short contact adds less colour to its tail.
        (1. - (v - 0.42) * 5.6).clamp(0., 1.)
    }

    // The fret and winding excite different bands while the player slides.
    // Integrate a rise and fall in rubbing speed. A fixed-pitch chirp here
    // makes each transition sound like a second instrument.
    fn slide(&self, s: f32, rising: bool, strength: f32) -> f32 {
        if s >= 3. {
            return 0.;
        }
        let x = s.min(1.);
        let bend = x * x * (0.75 - x / 6.);
        let dir = if rising { 1. } else { -1. };
        let drift = if rising { 0. } else { 425. };
        let cycles = (s * (555. + drift) + dir * 444. * (bend + (s - x))) * self.speed;
        let a = TAU * 0.09 * cycles;
        let b = TAU * 0.09 * s * self.side;
        let tap = (s * 3.).min(1.) * (3. - s).min(1.);
        let grit = (a + 0.80 * (b * 34.).sin() + 0.67 * (b * 104.).sin() + self.phase).sin();
        let wire = (a * 1.051 + (b * 81.).sin() * 0.64).sin();
        let neck = (b * 693. + 1.13 * (b * 44.).sin()).sin();
        let air = (1.78 * a + 1.22 * (b * 119.).sin()).sin();
        let grit = grit * (0.83 + 0.49 * (b * 17. + self.phase).sin());
        tap * strength
            * (0.55 + 0.53 * s).min(1.)
            * (-1.03 * (s - 0.72).abs()).exp()
            * (0.042 * grit + 0.020 * wire + 0.023 * neck + 0.013 * air)
    }

    // A brief, irregular rasp as the finger or pick rubs across the
    // winding. The carrier is independent of the pitch of the string.
    // Evaluate directly at the voice time so a seek can replay it.
    fn winding(&self, time: f32, slide: bool, pick: f32) -> f32 {
        if time >= 0.94 {
            return 0.;
        }
        let a = TAU * time;
        let rough = (a * 117. + self.phase).sin() + 0.81 * (a * 271.).sin();
        let scrape = (a * 1520. + 1.95 * rough).sin()
            + 0.53 * (a * 2213. + 1.2 * rough + (a * 411.).sin()).sin()
            + 0.28 * (a * 2631. + 1.63 * rough + self.phase).sin();
        let granular = 0.71 + 0.29 * (a * 38. + rough).cos();
        let lift = (time * 51.).min(1.) * ((0.94 - time) * 20.).min(1.);
        let energy = if slide {
            let finger = (1. - 10. * (time - 0.09).abs()).max(0.);
            0.014 * finger + 0.012 * (-time * 4.5).exp()
        } else {
            let snap = (1. - 18. * (time - 0.16).abs()).max(0.);
            0.0105 * (-time * 3.85).exp() + 0.002 * snap
        };
        scrape * lift * energy * granular * pick
    }

    fn response(&self, string: &Electric, theta: f32, t: f32, limit: f64) -> f32 {
        let v = string.touch;
        let hz = string.hz as f32;
        let up = string.hz > string.entry;
        let slide = string.sweep > 0.;
        let fret = string.sweep as f32;
        let a = if slide { (t - fret).max(0.) } else { t };
        let pick = 0.49 + 0.77 * v;
        let ring = (-a * 1.96).exp();
        // The lower courses retain their octave longer than the open
        // fundamental. The pickup moves toward an antinode on shorter notes.
        let low = ((63.0 - hz) / 9.).clamp(0., 1.);
        let force = ((v - 0.67) * 4.6).clamp(0., 1.);
        let length = ((hz - 32.) / 24.).clamp(0., 1.);
        let deep = 0.046 + 0.118 * length + 0.31 * force + if slide { 0.047 } else { 0. };
        let light = Self::edge(v);
        let take_up = 1. - light * 0.78 * (-a * 9.).exp();
        let root = (deep * (0.57 + 0.43 * (-a * 0.68).exp())) * low + 0.63 * take_up * (1. - low);
        let second = (0.600 - 0.074 * ring) * low
            + (0.123 + 0.19 * (-a * 3.1).exp()) * (1. - 0.62 * light * a.min(1.)) * (1. - low);
        // A slight loss of tension on release from the pick, followed
        // by recoupling of the two vibration planes in the low mids.
        let dip = if slide { 0. } else { 0.34 * low };
        let phase = theta + dip * (1. - (-a * 17.).exp()) * (1. - (-a * 17.).exp())
            - dip * (1. - (-a * 44.).exp());
        let (sn, cs) = phase.sin_cos();
        let mut out = if limit > 1. { sn * root } else { 0. };
        if limit > 2. {
            let warp = string.octave_phase(t);
            out += if warp == 0. {
                2. * sn * cs * second
            } else {
                (phase * 2. + warp).sin() * second
            };
        }
        // Shifting the point of contact creates nodes in the overtones.
        // Stiffness on the winding makes the upper partials beat briefly.
        let tension = (0.045 + 0.074 * low * length) * self.speed;
        let bloom = 1. - (-a * 15.).exp();
        let pressure = if slide { 0.58 } else { 1. };
        let edge = (1. - low) * light;
        let body = (1. - length) * low;
        let hard = (hz / 64.).clamp(0.14, 1.);
        for n in 3..=20 {
            let f = n as f32;
            if f64::from(f * (1. + tension * 0.001 * f * f)) >= limit {
                break;
            }
            let lift = match n {
                3 => {
                    (0.014 + (0.124 + 0.047 * body) * ring) * low * pressure
                        + (0.037 + 0.040 * ring + 0.199 * light) * (1. - low)
                }
                4 => {
                    (0.026 + 0.029 * body + 0.039 * ring) * low * pressure
                        + (0.006 + 0.018 * ring + 0.077 * light) * (1. - low)
                }
                5 => (0.013 + 0.036 * low) * ring * (1. - 0.41 * body) + 0.016 * edge,
                6 => {
                    let low_ring = 0.002 + 0.018 * body + (0.037 - 0.034 * body) * ring;
                    low_ring * low + (0.006 + 0.012 * ring) * (1. - low) + 0.009 * edge
                }
                _ => {
                    let (amp, loss) = self.modes[n - 7];
                    amp * (-a * loss).exp()
                }
            };
            let drift = TAU * hz * a * tension * 0.001 * f * f * f;
            let initial = 0.27 * (f * 1.91 + self.phase).sin() * (-a * 12.).exp();
            let offset = 0.54 * (f * 2.77 + self.phase).cos();
            let beat = (TAU * (0.6 + 0.14 * f) * self.speed * a + self.phase).sin();
            let phi = phase * f + drift + self.phase * 0.5 + bloom * 0.13 * f + beat * 0.052 * f;
            let settled = if slide { (a * 27.).min(1.) } else { 1. };
            out += settled
                * pick
                * lift
                * (1. + 0.23 * beat)
                * (phi + 0.5 * f + initial + offset).sin();
        }
        let time = a * self.speed;
        let rub = if slide {
            let fraction = t / fret;
            let lift = ((fraction - 0.25) * 3.75).clamp(0., 1.);
            let press = ((fraction - 0.85) * 5.00).clamp(0., 1.);
            let contact = 1. - 0.962 * (lift - press);
            out *= contact;
            self.slide(t / 0.09, up, if up { 0.69 + v * 0.35 } else { 0.46 })
        } else {
            out *= (0.96 + 0.04 * bloom) * (0.72 + 0.28 * (t * 77.).min(1.));
            let hit = (-time * 167.).exp() * pick;
            // Fast, irregular pick contact and a little fret chatter. The
            // slower return of the wire gets louder on a firm stroke.
            let scrape = (TAU * time * 1875. + 3.1 * (TAU * time * 439.).sin()).sin()
                + (TAU * time * 952. + 1.74 * (TAU * time * 181.).sin()).sin();
            let chatter = (TAU * time * 683. + 1.14 * (TAU * time * 37.).sin()).sin()
                * (-time * 19.).exp()
                * (t * 54.).min(1.);
            let slide_back = (TAU * time * (900. - time.min(0.16) * 932.)
                + 1.25 * (TAU * time * 103.).sin())
            .sin();
            let rebound = (TAU * time * 424. + 0.41 * (TAU * time * 120.).sin()).sin();
            let landing = (time * 129.).min(1.) * (-time * 48.).exp();
            // Before a light fretted note blooms, the contact itself has
            // a short, broadband tap. Keep it below the sampling limit.
            let tap = if edge > 0. && time < 0.021 {
                let a = TAU * time * (1. / (string.dt as f32 * 30000.)).min(1.);
                let hit = (1. - (time - 0.005).abs() * 105.).max(0.);
                let high = (a * 5980. + 2.3 * (a * 1850. + self.phase).sin()).sin();
                let rim = (a * 3070. + 2.1 * (a * 954.).sin()).sin();
                edge * hit * hit * (0.030 * high + 0.049 * rim)
            } else {
                0.
            };
            let impact = tap
                + 0.013 * chatter
                + hit * scrape * (0.013 + 0.182 * edge)
                + landing * (0.031 * slide_back + 0.025 * rebound);
            let scuff = (TAU * 1195. * time + 1.65 * (TAU * 112. * time).sin()).sin();
            impact + hit * (0.044 * scuff + 0.018 * (TAU * 1770. * time).sin())
        };
        let sparkle = if slide && t < fret {
            0.
        } else {
            let overtone = (TAU * time * 722. + 0.54 * (TAU * 73. * time).sin()).sin();
            let rattle = (TAU * time * 495. + 0.26 * (TAU * 52. * time).sin()).sin();
            (0.010 * overtone + 0.011 * rattle) * hard * pick * (-time * 6.).exp()
        };
        let full = out + rub + sparkle + self.winding(time, slide, pick);
        full / (1. + 0.20 * full * full).sqrt()
    }
}
