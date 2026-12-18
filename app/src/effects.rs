//! The song has two post-fader effect sends and one stereo return.
//! Beat-based taps read through the entire tempo map, including changes
//! between the original attack and the repeat.
use crate::{automation::Clock, project::*};
use looproom_mixer::{Echo, Room, Stereo};
use serde::{Deserialize, Serialize};

/// Per-strip insert. A bypassed setting is retained for comparison.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChorusSettings {
    pub on: bool,
    pub rate_hz: f32,
    pub depth_ms: f32,
    pub wet: f32,
}
impl Default for ChorusSettings {
    fn default() -> Self {
        Self {
            on: false,
            rate_hz: 0.3,
            depth_ms: 2.,
            wet: 0.35,
        }
    }
}
impl ChorusSettings {
    pub(crate) fn unchanged(&self) -> bool {
        *self == Self::default()
    }
    pub(crate) fn valid(&self) -> bool {
        (0.01..=2.).contains(&self.rate_hz)
            && (0.0..=5.).contains(&self.depth_ms)
            && (0.0..=1.).contains(&self.wet)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sync {
    Free,
    Sixteenth,
    Eighth,
    DottedEighth,
    Quarter,
    DottedQuarter,
    Half,
}
impl Sync {
    fn beats(self) -> f64 {
        match self {
            Self::Free => 0.,
            Self::Sixteenth => 0.25,
            Self::Eighth => 0.5,
            Self::DottedEighth => 0.75,
            Self::Quarter => 1.,
            Self::DottedQuarter => 1.5,
            Self::Half => 2.,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Parallel,
    DelayThenRoom,
    RoomThenDelay,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub delay_on: bool,
    pub sync: Sync,
    pub delay_ms: f32,
    pub feedback: f32,
    pub echo_mix: f32,
    pub reverb_on: bool,
    pub pre_ms: f32,
    pub decay: f32,
    pub damping: f32,
    pub room_mix: f32,
    pub order: Order,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            delay_on: true,
            sync: Sync::Free,
            delay_ms: 250.,
            feedback: 0.25,
            echo_mix: 1.,
            reverb_on: true,
            pre_ms: 12.,
            decay: 1.4,
            damping: 0.42,
            room_mix: 0.76,
            order: Order::Parallel,
        }
    }
}
pub(crate) fn zero(x: &f32) -> bool {
    *x == 0.
}
pub(crate) fn disabled(x: &bool) -> bool {
    !*x
}
impl Settings {
    pub(crate) fn unchanged(&self) -> bool {
        *self == Self::default()
    }
    pub(crate) fn valid(&self) -> bool {
        (1.0..=2000.).contains(&self.delay_ms)
            && (0.0..=0.85).contains(&self.feedback)
            && (0.0..=1.).contains(&self.echo_mix)
            && (0.0..=250.).contains(&self.pre_ms)
            && (0.15..=9.).contains(&self.decay)
            && (0.0..=1.).contains(&self.damping)
            && (0.0..=1.).contains(&self.room_mix)
    }
    fn frames(self, frame: u64, clock: &Clock) -> f64 {
        if self.sync == Sync::Free {
            (f64::from(self.delay_ms) * f64::from(RATE) / 1000.).round()
        } else {
            let then = clock.tick_at(frame) - self.sync.beats() * PPQ as f64;
            let x = frame as f64 - clock.frame_at(then);
            if (x - x.round()).abs() < 1e-7 {
                x.round()
            } else {
                x
            }
        }
    }
}
impl Project {
    pub(crate) fn chorus_settings(&self) -> impl Iterator<Item = (Id, ChorusSettings)> + '_ {
        self.all_tracks()
            .map(|t| (t.id, t.mix.chorus))
            .chain(self.buses().iter().map(|b| (b.id, b.mix.chorus)))
            .filter(|(_, v)| !v.unchanged())
    }
    pub(crate) fn custom_effects(&self) -> bool {
        let used = |m: Mix| m.reverb > 0. || m.eq_bypass || m.compress_first;
        !self.effects.unchanged()
            || self.all_tracks().any(|t| used(t.mix))
            || self.buses().iter().any(|bus| used(bus.mix))
    }
    /// Keep the legacy default. Include at least one complete room decay or
    /// enough repeats to fall below -60 dB, capped by the export limit.
    pub fn tail_frames(&self) -> u64 {
        let fx = self.effects;
        let has_echo = self
            .all_tracks()
            .any(|t| t.mix.send > 0. || t.motion.delay.active())
            || self
                .buses()
                .iter()
                .any(|b| b.mix.send > 0. || b.motion.delay.active());
        let has_room = self.all_tracks().any(|t| t.mix.reverb > 0.)
            || self.buses().iter().any(|b| b.mix.reverb > 0.);
        let mut echo = 0.;
        if fx.delay_on
            && fx.echo_mix > 0.
            && (has_echo || has_room && fx.order == Order::RoomThenDelay)
        {
            let slow = self.tempos.iter().map(|t| t.bpm).min().unwrap_or(96000);
            let interval = if fx.sync == Sync::Free {
                f64::from(fx.delay_ms) / 1000.
            } else {
                fx.sync.beats() * 60_000. / f64::from(slow)
            };
            let repeats = if fx.feedback > 0. {
                (-3. / f64::from(fx.feedback).log10()).ceil()
            } else {
                1.
            };
            echo = interval * repeats;
        }
        let room = if fx.reverb_on
            && fx.room_mix > 0.
            && (has_room || has_echo && fx.order == Order::DelayThenRoom)
        {
            f64::from(fx.decay) + f64::from(fx.pre_ms) / 1000. + 0.12
        } else {
            0.
        };
        let seconds = if fx.order == Order::Parallel {
            echo.max(room)
        } else {
            echo + room
        };
        (seconds.clamp(2., 60.) * RATE as f64).ceil() as u64
    }
}
pub(crate) struct Rack {
    settings: Settings,
    echo: Echo,
    room: Room,
    room_active: bool,
    echo_active: bool,
}
fn sum(a: Stereo, b: Stereo) -> Stereo {
    [a[0] + b[0], a[1] + b[1]]
}
impl Rack {
    pub(crate) fn new(s: Settings) -> Self {
        let mut rack = Self {
            settings: s,
            room: Room::new(RATE),
            echo: Echo::new(RATE),
            room_active: false,
            echo_active: false,
        };
        rack.configure(s);
        rack
    }
    pub(crate) fn configure(&mut self, s: Settings) {
        if !s.delay_on && self.echo_active {
            self.echo.clear();
            self.echo_active = false;
        }
        if !s.reverb_on && self.room_active {
            self.room.clear();
            self.room_active = false;
        }
        self.room.configure(s.decay, s.pre_ms, s.damping);
        self.settings = s;
    }
    fn room(&mut self, s: Stereo) -> Stereo {
        if !self.settings.reverb_on {
            return [0.; 2];
        }
        self.room_active |= s != [0.; 2];
        if !self.room_active {
            return [0.; 2];
        }
        self.room.wet(s).map(|v| v * self.settings.room_mix)
    }
    fn echo(&mut self, s: Stereo, frame: u64, clock: &Clock) -> Stereo {
        let fx = self.settings;
        if !fx.delay_on {
            return [0.; 2];
        }
        self.echo_active |= s != [0.; 2];
        if !self.echo_active {
            return [0.; 2];
        }
        self.echo
            .wet(s, fx.frames(frame, clock), fx.feedback)
            .map(|v| v * fx.echo_mix)
    }
    pub(crate) fn wet(&mut self, delay: Stereo, room: Stereo, frame: u64, clock: &Clock) -> Stereo {
        match self.settings.order {
            Order::Parallel => sum(self.echo(delay, frame, clock), self.room(room)),
            Order::DelayThenRoom => {
                let d = self.echo(delay, frame, clock);
                sum(d, self.room(sum(room, d)))
            }
            Order::RoomThenDelay => {
                let r = self.room(room);
                sum(r, self.echo(sum(delay, r), frame, clock))
            }
        }
    }
}
