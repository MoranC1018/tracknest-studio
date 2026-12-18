//! Window-only results. Never a preference, project field or audio edit.
use crate::{
    capture::InputRoute,
    device::{Endpoints, Monitor},
    project::Result,
    timing::Measurement,
};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Route {
    pub ports: Endpoints,
    pub channels: InputRoute,
    pub monitor: Monitor,
}
impl Route {
    pub fn checked(ports: &Endpoints, channels: InputRoute, monitor: Monitor) -> Result<Self> {
        ports.check_route(ports, channels)?;
        if monitor.muted {
            return Err("Monitor is muted. Check the cable before unmuting.".into());
        }
        Ok(Self {
            ports: ports.clone(),
            channels,
            monitor,
        })
    }
}
#[derive(Default)]
pub(crate) struct Comparisons {
    route: Option<Route>,
    runs: Vec<Measurement>,
}
pub(crate) struct Summary {
    pub count: usize,
    pub median: i64,
    pub spread: i64,
    pub stable: bool,
    pub latest: Measurement,
}
impl Comparisons {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn add(&mut self, r: &Route, m: Measurement) {
        if self.route.as_ref() != Some(r) {
            self.clear();
            self.route = Some(r.clone());
        }
        if self.runs.len() >= 10 {
            self.runs.remove(0);
        }
        self.runs.push(m);
    }
    pub fn summary(&self) -> Option<Summary> {
        let latest = *self.runs.last()?;
        let mut offsets: Vec<_> = self.runs.iter().map(|x| x.offset).collect();
        offsets.sort_unstable();
        let count = offsets.len();
        let spread = offsets[count - 1] - offsets[0];
        let median = ((offsets[(count - 1) / 2] + offsets[count / 2]) as f64 / 2.).round() as i64;
        let stable = spread <= 48 && self.runs.iter().all(|x| x.inverted == latest.inverted);
        Some(Summary {
            count,
            median,
            spread,
            stable,
            latest,
        })
    }
    pub fn for_take(&self, ports: &Endpoints, channels: InputRoute) -> Option<i64> {
        let r = self.route.as_ref()?;
        if &r.ports != ports || r.channels != channels {
            return None;
        }
        self.summary().filter(|s| s.stable).map(|s| s.median)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::InputRoute;
    fn ports() -> Endpoints {
        Endpoints {
            input: "Generated".into(),
            output: "Silent".into(),
            input_rate: 44100,
            output_rate: 48000,
            input_channels: 2,
            output_channels: 2,
            binding: None,
        }
    }
    fn m(offset: i64) -> Measurement {
        Measurement {
            offset,
            spread: 1,
            drift: -1,
            inverted: [false; 2],
            minimum: 0.93,
        }
    }
    #[test]
    fn results_belong_to_the_checked_device_rate_channel_layout_and_monitor_choice() {
        let p = ports();
        let pick = InputRoute::Mono(1);
        let config = Monitor::default();
        let route = Route::checked(&p, pick, config).unwrap();
        let mut state = Comparisons::default();
        state.add(&route, m(205));
        assert_eq!(state.for_take(&p, pick), Some(205));
        assert_eq!(state.for_take(&p, InputRoute::Mono(0)), None);
        for q in [
            Endpoints {
                input: "Different input".into(),
                ..p.clone()
            },
            Endpoints {
                output: "Different output".into(),
                ..p.clone()
            },
            Endpoints {
                input_rate: 48000,
                ..p.clone()
            },
            Endpoints {
                output_rate: 44100,
                ..p.clone()
            },
            Endpoints {
                input_channels: 3,
                ..p.clone()
            },
            Endpoints {
                output_channels: 1,
                ..p.clone()
            },
        ] {
            assert_eq!(state.for_take(&q, pick), None);
        }
        let other = Route::checked(
            &p,
            pick,
            Monitor {
                level_db: -18,
                ..config
            },
        )
        .unwrap();
        state.add(&other, m(230));
        assert_eq!(state.summary().unwrap().count, 1);
        assert_eq!(state.for_take(&p, pick), Some(230));
        assert!(Route::checked(
            &p,
            pick,
            Monitor {
                muted: true,
                ..config
            }
        )
        .is_err());
        assert!(Route::checked(&p, InputRoute::Stereo(1, 1), config).is_err());
    }
    #[test]
    fn ten_runs_show_the_median_and_range_but_never_mask_a_single_outlier() {
        let p = ports();
        let route = Route::checked(&p, InputRoute::Mix, Monitor::default()).unwrap();
        let mut state = Comparisons::default();
        for delta in [0, -2, 2, 0, 2, 1, 4, 6, -1, 3] {
            state.add(&route, m(960 + delta));
        }
        let values = state.summary().unwrap();
        assert_eq!((values.count, values.median, values.spread), (10, 962, 8));
        assert_eq!(state.for_take(&p, InputRoute::Mix), Some(962));
        state.add(&route, m(3200));
        let values = state.summary().unwrap();
        assert_eq!(values.count, 10);
        assert_eq!(values.spread, 2242);
        assert_eq!(state.for_take(&p, InputRoute::Mix), None);
        state.clear();
        assert!(state.summary().is_none());
        state.add(&route, m(-837));
        state.add(&route, m(-836));
        assert_eq!(state.for_take(&p, InputRoute::Mix), Some(-837));
        state.add(
            &route,
            Measurement {
                inverted: [true, false],
                ..m(-837)
            },
        );
        assert_eq!(state.for_take(&p, InputRoute::Mix), None);
    }
}
