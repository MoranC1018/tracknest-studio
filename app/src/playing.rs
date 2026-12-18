//! Per-field performance overrides on instruments only. Source performance
//! metadata from a recorded hum stays intact when the player edits the sound.
use crate::project::RATE;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Playing {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cents: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_db: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_db: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damp_db_s: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub octave_ring: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drum_body: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_contact: Option<i16>,
}

impl Playing {
    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// A clip can override one note property without erasing the others.
    /// An explicit zero neutralises that property. None inherits it.
    pub fn over(self, parent: Self) -> Self {
        Self {
            cents: self.cents.or(parent.cents),
            tone_db: self.tone_db.or(parent.tone_db),
            attack_db: self.attack_db.or(parent.attack_db),
            damp_db_s: self.damp_db_s.or(parent.damp_db_s),
            octave_ring: self.octave_ring.or(parent.octave_ring),
            drum_body: self.drum_body.or(parent.drum_body),
            string_contact: self.string_contact.or(parent.string_contact),
        }
    }
    pub(crate) fn valid(self) -> bool {
        (-600..=600).contains(&self.cents.unwrap_or_default())
            && (-15..=15).contains(&self.tone_db.unwrap_or_default())
            && (-12..=12).contains(&self.attack_db.unwrap_or_default())
            && (0..=60).contains(&self.damp_db_s.unwrap_or_default())
            && (0..=100).contains(&self.octave_ring.unwrap_or_default())
            && (0..=100).contains(&self.drum_body.unwrap_or_default())
            && (0..=100).contains(&self.string_contact.unwrap_or_default())
    }
}

// Each voice has its own envelope and stereo shelf. Neither a new hit nor
// a change in polyphony can reshape the release of the preceding note.
#[derive(Clone)]
pub(crate) struct Shape {
    shelf: [f32; 3],
    state: [f32; 2],
    strike: f32,
    settle: f32,
    decay: f64,
    damping: f64,
}
impl Shape {
    pub(crate) fn new(v: Playing) -> Option<Self> {
        let tone = v.tone_db.unwrap_or_default();
        let attack = v.attack_db.unwrap_or_default();
        let damping = v.damp_db_s.unwrap_or_default();
        if (tone, attack, damping) == (0, 0, 0) {
            return None;
        }
        // Bilinear first-order high shelf, unity at DC, centred at 1450 Hz.
        let g = 10_f32.powf(f32::from(tone) / 20.);
        let w = (std::f32::consts::PI * 1450. / RATE as f32).tan() * g.sqrt();
        let k = (1. + w).recip();
        Some(Self {
            shelf: if tone == 0 {
                [1., 0., 0.]
            } else {
                [(g + w) * k, (w - g) * k, (w - 1.) * k]
            },
            state: [0.; 2],
            strike: 10_f32.powf(f32::from(attack) / 20.) - 1.,
            decay: 1.,
            settle: (-1.0 / (0.078 * RATE as f32)).exp(),
            damping: 10_f64.powf(-f64::from(damping) / (20. * f64::from(RATE))),
        })
    }
    pub(crate) fn frame(&mut self, mut x: [f32; 2]) -> [f32; 2] {
        let envelope = (1. + self.strike) * self.decay as f32;
        // 78 ms time constant at the native render rate. Trim denormals.
        self.strike = if self.strike.abs() < 1e-8 {
            0.
        } else {
            self.strike * self.settle
        };
        self.decay = if self.decay < 1e-20 {
            0.
        } else {
            self.decay * self.damping
        };
        let [b0, b1, a1] = self.shelf;
        for (s, y) in self.state.iter_mut().zip(&mut x) {
            let out = b0 * *y + *s;
            let next = b1 * *y - a1 * out;
            *s = if next.abs() < 1e-20 { 0. } else { next };
            *y = out * envelope;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shelf_has_the_requested_tilt_and_no_crosstalk() {
        for db in [-15, -6, 6, 15] {
            for (freq, target) in [(40., 0.), (1450., db as f32 * 0.5), (18000., db as f32)] {
                let mut s = Shape::new(Playing {
                    tone_db: Some(db),
                    ..Playing::default()
                })
                .unwrap();
                let mut power = 0.;
                for i in 0..RATE {
                    let x = (std::f32::consts::TAU * freq * i as f32 / RATE as f32).sin();
                    let [y, quiet] = s.frame([x, 0.]);
                    assert_eq!(quiet, 0.);
                    if i >= RATE / 2 {
                        power += y * y;
                    }
                }
                assert!((10. * (power * 4. / RATE as f32).log10() - target).abs() < 0.1);
            }
        }
    }
    #[test]
    fn bypass_and_velocity_independent_articulation() {
        assert!(Shape::new(Playing {
            tone_db: Some(0),
            cents: Some(-10),
            ..Playing::default()
        })
        .is_none());
        let mut s = Shape::new(Playing {
            attack_db: Some(-6),
            damp_db_s: Some(18),
            ..Playing::default()
        })
        .unwrap();
        for i in 0..=RATE {
            let [a, b] = s.frame([0.3, -0.6]);
            assert_eq!(b, -2. * a);
            if i == 0 || i == RATE {
                let db = 20. * (a / 0.3).log10();
                assert!((db + if i == 0 { 6. } else { 18. }).abs() < 0.001);
            }
        }
    }
}
