//! Window-local monitoring only. It never enters the project or renderer.
use super::*;
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub level_db: i16,
    pub muted: bool,
    pub mono: bool,
}

impl Monitor {
    // One atomic write delivers the two coefficients together. No decibel
    // conversion, locks or broadcasts on the sound thread.
    pub(super) fn weights(self) -> u64 {
        let gain = if self.muted {
            0.
        } else {
            crate::render::amp(self.level_db.clamp(-60, 0) as f32)
        };
        let cross = if self.mono { gain * 0.5 } else { 0. };
        u64::from((gain - cross).to_bits()) | (u64::from(cross.to_bits()) << 32)
    }
}
impl Pipe {
    pub(super) fn monitor(&self, settings: Monitor) {
        self.weights.store(settings.weights(), Release)
    }
}
impl Device {
    pub fn set_monitor(&self, settings: Monitor) {
        self.pipe.monitor(settings);
    }
}
#[derive(Default)]
pub(super) struct Ramp {
    requested: Option<u64>,
    current: Stereo,
    target: Stereo,
    delta: Stereo,
    left: u32,
}
impl Ramp {
    /// The first frame always uses the caller's level. Mute at the very
    /// next buffer. Other changes take 5 ms from the current value.
    pub(super) fn refresh(&mut self, pipe: &Pipe) {
        let goal = pipe.weights.load(Acquire);
        if self.requested == Some(goal) {
            return;
        }
        self.target = [
            f32::from_bits(goal as u32),
            f32::from_bits((goal >> 32) as u32),
        ];
        if self.requested.is_none() || goal == 0 {
            self.left = 0;
            self.current = self.target;
        } else {
            self.left = pipe.ramp_frames;
            self.delta =
                std::array::from_fn(|i| (self.target[i] - self.current[i]) / self.left as f32);
        }
        self.requested = Some(goal);
    }
    #[inline]
    pub(super) fn frame(&mut self, source: Stereo) -> Stereo {
        if self.left > 0 {
            self.left -= 1;
            self.current = if self.left == 0 {
                self.target
            } else {
                std::array::from_fn(|i| (self.current[i] + self.delta[i]).clamp(0., 1.))
            };
        }
        let [direct, cross] = self.current;
        if cross == 0. {
            if direct == 0. {
                return [0.; 2];
            }
            return source.map(|x| x * direct);
        }
        let [l, r] = source;
        [l * direct + r * cross, r * direct + l * cross]
    }
}
