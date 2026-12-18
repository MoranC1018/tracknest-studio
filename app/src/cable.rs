//! A six-second, zero-lead window through the same render worker and
//! callback pair that a performance uses. Only the temporary score plays.
use super::*;
use crate::timing::{self, Measurement};

fn check(monitor: Monitor, ports: &Endpoints, route: InputRoute) -> Result<Window> {
    ports.check_route(ports, route)?;
    if monitor.muted {
        return Err("Monitor is muted. Keep the output quiet and unmute it only when the cable is connected.".into());
    }
    if !(8000..=192000).contains(&ports.input_rate) || !(8000..=192000).contains(&ports.output_rate)
    {
        return Err("Use audio rates from 8 to 192 kHz.".into());
    }
    Ok(Window::new(0, 0, Some(timing::FRAMES)))
}
impl Monitor {
    /// Called only by the acknowledged test button in the recording panel.
    pub(crate) fn check_cable(self, ports: &Endpoints, route: InputRoute) -> Result<Device> {
        let w = check(self, ports, route)?;
        Device::start(
            self.on(None),
            &timing::score()?,
            w,
            Some((ports, route)),
            false,
        )
    }
}
pub(crate) fn verified_return(
    raw: Asset,
    meter: InputLevel,
    report: PlaybackReport,
    ports: &Endpoints,
    route: InputRoute,
) -> Result<Measurement> {
    ports.check_route(ports, route)?;
    if meter.invalid || meter.clipped {
        return Err(
            "Input clipped or had invalid samples. Check the input level and run the test again."
                .into(),
        );
    }
    if meter.frames != meter.capacity
        || meter.frames as u64 != raw.frames
        || meter.rate != ports.input_rate
        || raw.rate != ports.input_rate
        || usize::from(raw.channels) != route.width()
    {
        return Err("The return was incomplete or the input changed. Check the connection.".into());
    }
    // Input callbacks can finish slightly ahead of output callbacks. Require
    // clean playback past the final pulse, including the full search margin.
    if report.sample_rate != ports.output_rate
        || report.channels != ports.output_channels
        || report.missing_frames > 0
        || report.invalid_frames > 0
        || report.hot_frames > 0
        || report.callbacks == 0
        || report.delivered_frames.saturating_mul(100) < u64::from(ports.output_rate) * 590
    {
        return Err(
            "The output changed, stopped or dropped audio. Check Monitor and try again.".into(),
        );
    }
    timing::measure(&raw)
}

/// In-memory cable for device-free acceptance. It cannot construct host
/// streams and never reads a project, a real recording or a file.
pub(crate) fn cable(
    monitor: Monitor,
    ports: &Endpoints,
    route: InputRoute,
    delay: i64,
    limit: Option<usize>,
) -> Result<Device> {
    let window = check(monitor, ports, route)?;
    if ports.output_channels != 2
        || ports.input_channels > 4
        || delay.unsigned_abs() > u64::from(RATE)
    {
        return Err("Use a stereo test output and up to four generated inputs.".into());
    }
    let hz = ports.output_rate;
    let pipe = Arc::new(Pipe::new(hz));
    pipe.monitor(monitor);
    let mut renderer = window
        .adapter(&timing::score()?, hz, &pipe)?
        .ok_or("No temporary guide")?;
    let cap = Arc::new(input_buffer(
        ports.input_rate,
        ports.input_channels,
        route,
        0,
        timing::FRAMES,
    )?);
    let mut transfer = Transfer {
        arm: Some(cap.clone()),
        ..Default::default()
    };
    let mut source = Vec::with_capacity(renderer.count as usize);
    let mut buffer = [0.; 382];
    while source.len() < renderer.count as usize {
        while !pipe.eof.load(Acquire) && (!pipe.ready.load(Acquire) || pipe.queue.len() < 191) {
            renderer.pump(&pipe)?;
        }
        let n = 191.min(pipe.queue.len());
        if n == 0 {
            return Err("Generated cable stopped early.".into());
        }
        pipe.output::<f32>(&mut buffer[..2 * n], 2, &mut transfer);
        source.extend(buffer[..2 * n].as_chunks::<2>().0.iter().map(|v| v[0]));
    }
    let mut input = Vec::with_capacity(113 * ports.input_channels);
    let count = cap.level().capacity;
    for i in 0..limit.unwrap_or(count).min(count) {
        let t = i as f64 / f64::from(ports.input_rate) - delay as f64 / f64::from(RATE);
        let x = t * f64::from(hz);
        let mut v = 0.;
        if (0.0..(source.len() - 1) as f64).contains(&x) {
            let k = x as usize;
            v = source[k] + (source[k + 1] - source[k]) * (x - k as f64) as f32;
        }
        input.extend(std::iter::repeat_n(v, ports.input_channels));
        if input.len() == 113 * ports.input_channels {
            cap.push(&input, ports.input_channels);
            input.clear()
        }
    }
    if !input.is_empty() {
        cap.push(&input, ports.input_channels)
    }
    Ok(Device {
        input: None,
        output: None,
        pipe,
        capture: Some(cap),
        passage: None,
        start: 0,
        lead: 0,
        hz,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ports() -> Endpoints {
        Endpoints {
            input: "Synthetic input".into(),
            output: "Silent bus".into(),
            input_rate: 44100,
            output_rate: 48000,
            input_channels: 2,
            output_channels: 2,
            binding: None,
        }
    }
    #[test]
    fn the_actual_monitor_and_capture_use_the_same_first_frame_and_measured_direction() {
        for route in [
            InputRoute::Mix,
            InputRoute::Mono(1),
            InputRoute::Stereo(1, 0),
        ] {
            let mut d = cable(
                Monitor {
                    level_db: -12,
                    ..Default::default()
                },
                &ports(),
                route,
                1501,
                None,
            )
            .unwrap();
            assert!(d.done() && d.recorded() && !d.microphone_open() && d.output.is_none());
            d.finish_output();
            let report = d.playback_report();
            assert_eq!(report.delivered_frames, 288_000);
            assert!(report.callbacks > 1400);
            let (raw, meter) = d.stop_measured().unwrap().unwrap();
            assert_eq!(raw.frames, 264600);
            assert_eq!(usize::from(raw.channels), route.width());
            assert!(meter.peak > 0.005 && meter.peak < 0.007);
            let measured = verified_return(raw, meter, report, &ports(), route).unwrap();
            assert!((measured.offset - 1501).abs() <= 1);
        }
    }
    #[test]
    fn silent_or_partial_or_damaged_streams_supply_no_estimate() {
        let route = InputRoute::Mono(1);
        let p = ports();
        assert!(cable(
            Monitor {
                muted: true,
                ..Default::default()
            },
            &p,
            route,
            1,
            None
        )
        .is_err());
        let mut bad = p.clone();
        bad.output_channels = 0;
        assert!(cable(Monitor::default(), &bad, route, 1, None).is_err());
        let d = cable(Monitor::default(), &p, route, 900, Some(10000)).unwrap();
        assert!(!d.done() && !d.microphone_open());
        let report = d.playback_report();
        let (raw, meter) = d.stop_measured().unwrap().unwrap();
        assert!(verified_return(raw, meter, report, &p, route).is_err());
        let d = cable(Monitor::default(), &p, route, 900, None).unwrap();
        let report = d.playback_report();
        let (raw, meter) = d.stop_measured().unwrap().unwrap();
        for m in [
            InputLevel {
                invalid: true,
                ..meter
            },
            InputLevel {
                clipped: true,
                ..meter
            },
        ] {
            assert!(verified_return(raw.clone(), m, report, &p, route).is_err());
        }
        for changed in [
            PlaybackReport {
                sample_rate: 44100,
                ..report
            },
            PlaybackReport {
                channels: 1,
                ..report
            },
            PlaybackReport {
                missing_frames: 1,
                ..report
            },
            PlaybackReport {
                hot_frames: 1,
                ..report
            },
            PlaybackReport {
                invalid_frames: 1,
                ..report
            },
            PlaybackReport {
                delivered_frames: 240000,
                ..report
            },
        ] {
            assert!(verified_return(raw.clone(), meter, changed, &p, route).is_err())
        }
        assert!(verified_return(raw, meter, report, &p, InputRoute::Stereo(0, 1)).is_err());
    }
}
