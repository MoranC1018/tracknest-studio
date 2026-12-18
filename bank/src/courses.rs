//! Two slightly separated strings under a single pick. The contact
//! position and width leave different notches as the player changes grip.
//! Derive all partials at note-on. No sample files or per-frame allocation.
use super::{body::Partial, struck::Band, TAU};

/// A stroke excites the pick edge for a few tens of milliseconds,
/// followed by a quieter rasp as the vibrating pair hits the bridge.
#[derive(Clone)]
pub(super) struct Pick {
    edge: Band,
    bridge: Band,
    wood: Band,
}
impl Pick {
    pub(super) fn new(dt: f32, velocity: f32, pressure: f32) -> Self {
        let force = velocity * (1. + pressure * 0.16);
        Self {
            edge: Band::new(8400. + 3600. * velocity, 2.6, 0.242 * force, 30., dt),
            bridge: Band::new(2010. + 310. * pressure, 1.32, 0.036 * force, 7.2, dt),
            wood: Band::new(642. + 53. * pressure, 1.8, 0.048 * force, 7.4, dt),
        }
    }

    pub(super) fn next(&mut self, noise: f32) -> f32 {
        self.edge.next(noise) + self.bridge.next(noise) + self.wood.next(noise)
    }
}

pub(super) fn excite(
    modes: &mut Vec<Partial>,
    hz: f32,
    dt: f32,
    velocity: f32,
    mut vary: impl FnMut() -> f32,
) {
    let mut add = |frequency, strength, loss, phase| {
        if let Some(mode) = Partial::new(frequency, strength, loss, phase, dt) {
            modes.push(mode);
        }
    };
    let edge = velocity * velocity;
    let half_spread = 9.3 + 0.65 * vary();
    let offset = 2.4 * vary();
    let centre = 2f32.powf(offset / 1200.);
    let contact = 26.5 + 1.5 * vary();
    let location = 0.137 + 0.062 * vary();
    let stiffness = 0.0000015 * (110. / hz).min(1.);
    let energy = (hz / 195.).clamp(0.24, 3.0).powf(0.18);
    // Each pair shares a bridge. Let the first three partials couple
    // strongly to a central resonance while upper modes beat freely.
    let base_phase = TAU * vary();
    for n in 1..=88 {
        let h = n as f32;
        let freq = hz * h * (1. + stiffness * (h * h - 1.)).sqrt();
        if freq * dt > 0.465 || freq > 16500. {
            break;
        }
        let width = std::f32::consts::PI * h / contact;
        let notch = (width.sin() / width).abs();
        let pick = 0.78 + 0.26 * (std::f32::consts::PI * location * h).sin().abs();
        let position = (395. / (freq + 120.)).powf(2.);
        let board = 0.49 + 0.63 / (1. + position) + 0.21 / (1. + ((freq - 810.) / 410.).powi(2));
        let spread = ((freq - 1650.) / 2800.).clamp(0., 1.);
        let tilt = (1. + (h / 5.).powi(2)).powf(-0.41);
        let touch = 1. / (1. + (freq / (950. + edge * 10500.)).powi(2));
        let brilliance = (freq / 5800.).clamp(0., 1.);
        let bright = 1. + edge * (3.68 * brilliance.powi(4) + 0.96 * spread);
        let weight = energy * pick * board * tilt * touch * bright * (0.025 + 0.975 * notch);
        let loss = 0.29 + 0.022 * h + 0.00012 * freq + brilliance.powi(4) * 9.;
        let phase = base_phase * h + 0.44 * vary() * h;
        for side in [-1., 1.] {
            let tune = centre * 2f32.powf(side * half_spread / 1200.);
            let angle = phase + side * (0.54 + vary() * 2.6);
            let level = 0.068 * weight * (1. + 0.16 * vary());
            add(freq * tune, level, loss * (1. + 0.07 * vary()), angle);
        }
        if n <= 3 {
            add(freq * centre, 0.045 * weight, loss * 0.8, phase);
        }
    }
    // The bridge and the hollow body briefly sound below the string.
    for (f, l) in [(114., 0.038), (239., 0.022), (515., 0.016), (2480., 0.018)] {
        add(
            f * (1. + 0.021 * vary()),
            l * (0.3 + edge),
            26. + 6. * vary(),
            TAU * vary(),
        );
    }
}
