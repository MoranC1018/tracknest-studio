//! An original drum kit. The first few milliseconds of a drumhead bend
//! downward. The shell and metal modes ring at fixed, inharmonic frequencies.
//! Two separately damped noise bands model stick contact and wire chatter.
use super::{body::Partial, Mode, TAU};

#[derive(Clone)]
pub(super) struct Band {
    feed: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
    level: f32,
    fade: f32,
}
impl Band {
    pub(super) fn new(centre: f32, q: f32, level: f32, loss: f32, dt: f32) -> Self {
        // Peak-gain band pass. Keep the peak below Nyquist even on a
        // low-rate preview device. Balance the energy of a white input.
        let (s, c) = (TAU * (centre * dt).min(0.40)).sin_cos();
        let alpha = s / (2. * q);
        let norm = 1. / (1. + alpha);
        let feed = alpha * norm;
        Self {
            feed,
            a1: -2. * c * norm,
            a2: (1. - alpha) * norm,
            z1: 0.,
            z2: 0.,
            level: level * (3. / feed).sqrt(),
            fade: (-loss * dt).exp(),
        }
    }
    pub(super) fn next(&mut self, noise: f32) -> f32 {
        let input = self.feed * noise;
        let out = input + self.z1;
        self.z1 = self.z2 - self.a1 * out;
        self.z2 = -input - self.a2 * out;
        self.level *= self.fade;
        out * self.level
    }
}

#[derive(Clone)]
struct Head {
    phase: f32,
    step: f32,
    bend: f32,
    settle: f32,
    level: f32,
    fade: f32,
}
impl Head {
    fn next(&mut self) -> f32 {
        self.phase += self.step + self.bend;
        self.bend *= self.settle;
        self.level *= self.fade;
        self.phase.sin() * self.level
    }
}

#[derive(Clone)]
pub(super) struct Hit {
    modes: Vec<Partial>,
    head: Option<Head>,
    contact: Band,
    air: Band,
    seed: u32,
}

fn random(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 8388608. - 1.
}

impl Hit {
    pub(super) fn new(
        mode: Mode,
        dt: f32,
        velocity: f32,
        mut seed: u32,
        tuning: f32,
    ) -> Option<Box<Self>> {
        use Mode::*;
        if !matches!(mode, Punch | Wire | Pedal | Stage | Rim) {
            return None;
        }
        seed = seed.rotate_left(13) ^ 0xd41b_b021;
        let touch = velocity * velocity;
        let colour = (0.56 + 0.51 * velocity) * tuning;
        let pitch = tuning * (1. + 0.006 * random(&mut seed));
        let mut modes = Vec::with_capacity(18);
        let mut ring = |hz: f32, level: f32, loss: f32| {
            let pitch = pitch * (1. + 0.007 * random(&mut seed));
            let phase = random(&mut seed) * 2.6;
            if let Some(p) = Partial::new(hz * pitch, level, loss, phase, dt) {
                modes.push(p);
            }
        };
        let membrane = |hz: f32, excursion: f32, settle: f32, level: f32, loss: f32| Head {
            phase: 0.,
            step: TAU * hz * pitch * dt,
            bend: TAU * excursion * pitch * dt,
            settle: (-settle * dt).exp(),
            level,
            fade: (-loss * dt).exp(),
        };
        let (head, contact, air) = match mode {
            // Keep the pedal head moving well past the beater contact.
            // The slower sweep and short shell modes are audible on
            // speakers that cannot reproduce the bottom octave.
            Stage => {
                ring(107., 0.115, 12.);
                ring(137., 0.265, 35.);
                ring(176., 0.115, 14.);
                ring(206., 0.125, 26.);
                ring(335., 0.25 * touch, 83.);
                ring(612., 0.195 * touch, 85.);
                ring(1060., 0.11 * touch, 94.);
                (
                    Some(membrane(49., 42. + 36. * touch, 33., 1.34, 7.6)),
                    Band::new(960. * colour, 1.2, 0.085 + 0.22 * touch, 106., dt),
                    Band::new(3660. * colour, 1.05, 0.04 + 0.34 * touch, 125., dt),
                )
            }
            // Stick laid on a head. The dry edge impact dies before the
            // metal hoop and the faint resonance underneath it.
            Rim => {
                ring(204., 0.16, 17.);
                ring(428., 0.115, 45.);
                ring(734., 0.64, 35.);
                ring(847., 0.23, 73.);
                ring(1480., 0.32 * touch, 97.);
                ring(2880., 0.275 * touch, 159.);
                (
                    None,
                    Band::new(920. * colour, 1.4, 0.14 + 0.245 * touch, 97., dt),
                    Band::new(4900. * colour, 1.5, 0.09 + 0.41 * touch, 158., dt),
                )
            }
            Punch => {
                ring(77., 0.29, 28.);
                ring(98., 0.21, 17.);
                ring(167., 0.25, 57.);
                ring(370., 0.14 * touch, 143.);
                ring(1260., 0.17 * touch, 270.);
                (
                    Some(membrane(49., 45. + 34. * touch, 115., 1.32, 6.3)),
                    Band::new(850. * colour, 0.8, 0.09 + 0.22 * touch, 151., dt),
                    Band::new(3260. * colour, 1.1, 0.02 + 0.13 * touch, 250., dt),
                )
            }
            Wire => {
                ring(249., 0.39, 39.);
                ring(351., 0.24, 51.);
                ring(526., 0.26, 58.);
                ring(878., 0.12 + 0.11 * touch, 78.);
                ring(1336., 0.25 * touch, 93.);
                ring(2464., 0.18 * touch, 125.);
                (
                    Some(membrane(161., 22. + 19. * touch, 204., 1.1, 26.)),
                    Band::new(2650. * colour, 0.78, 0.34 + 0.32 * touch, 53., dt),
                    Band::new(7180. * colour, 1.24, 0.15 + 0.34 * touch, 21., dt),
                )
            }
            Pedal => {
                for (i, hz) in [
                    2580., 3217., 4073., 4812., 5127., 5235., 5810., 6356., 6971., 7204., 7630.,
                    7899., 8390., 9038., 9685., 10392.,
                ]
                .into_iter()
                .enumerate()
                {
                    let weight = if i < 4 { 0.11 } else { 0.04 + 0.09 * touch };
                    ring(hz, weight, 36. + 14. * (i % 4) as f32);
                }
                (
                    None,
                    Band::new(4480. * colour, 1.7, 0.33, 36., dt),
                    Band::new(8890. * colour, 1.8, 0.26 + 0.45 * touch, 31., dt),
                )
            }
            _ => unreachable!(),
        };
        Some(Box::new(Self {
            modes,
            head,
            contact,
            air,
            seed,
        }))
    }

    pub(super) fn next(&mut self) -> f32 {
        let mut x = self.head.as_mut().map_or(0., Head::next);
        for mode in &mut self.modes {
            x += mode.next();
        }
        x += self.contact.next(random(&mut self.seed));
        x += self.air.next(random(&mut self.seed));
        x / (1. + x * x).sqrt()
    }
}
