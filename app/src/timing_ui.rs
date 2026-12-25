//! Wired return checks live only in the recording screen. A completed
//! check leaves a few timing numbers. The test audio never enters a song.
use super::timing_series::{Comparisons, Route};
use super::ui::*;
use super::*;
use crate::timing::Measurement;
use egui::{Button, RichText, Ui};

#[derive(Default)]
pub(super) struct Timing {
    pub(super) open: bool,
    pub(super) series: Comparisons,
    consent: Option<Route>,
    testing: Option<Route>,
    message: Option<String>,
    fixture: Option<Box<Device>>,
}
impl Studio {
    pub(super) fn open_timing(&mut self) {
        if self.active() || self.busy() || self.scope() != 0 {
            return;
        }
        self.prepare_vocal();
        self.timing.open = true;
        self.tell("Input off. Start timing test opens the selected return for six seconds.");
    }
    pub(super) fn clear_test_setup(&mut self) {
        self.timing.consent = None;
        self.timing.fixture = None;
    }
    pub(super) fn leave_timing(&mut self) {
        self.clear_test_setup();
        if self.timing.open {
            self.tell("Input off. Disconnect the test cable before recording a performance.");
        }
        self.timing.open = false;
    }
    pub(super) fn changed_io(&mut self) {
        self.clear_test_setup();
        self.timing.series.clear();
        self.timing.message = None;
    }
    fn selected_route(&self) -> Result<Route> {
        let p = self
            .endpoint
            .as_ref()
            .ok_or("Check devices first. No streams will open.")?;
        Route::checked(p, self.input_route, self.listen.settings)
    }
    pub(super) fn timing_screen(&self) -> bool {
        self.page == Page::Create && self.focus == 0 && self.scope() == 0 && self.punch.is_none()
    }
    pub(crate) fn timing_readback(&self) -> Option<(usize, i64, i64)> {
        if !self.silent {
            return None;
        }
        let s = self.timing.series.summary()?;
        s.stable.then_some((s.count, s.median, s.latest.offset))
    }
    pub(crate) fn prepare_test_return(&mut self, frames: i64, limit: Option<usize>) -> Result<()> {
        if !self.silent || !self.timing.open || !self.timing_screen() || self.active() {
            return Err("Only a silent check can supply generated input.".into());
        }
        let r = self.selected_route()?;
        self.timing.fixture = Some(Box::new(device::cable::cable(
            r.monitor, &r.ports, r.channels, frames, limit,
        )?));
        Ok(())
    }
    fn start_timing(&mut self) {
        if !self.timing_screen()
            || !self.timing.open
            || self.active()
            || self.busy()
            || self.working()
        {
            return;
        }
        let Some(route) = self.timing.consent.take() else {
            return;
        };
        if self.selected_route().as_ref() != Ok(&route) {
            self.changed_io();
            self.warn("The audio route changed. Check devices again.");
            return;
        }
        self.timing.message = None;
        // Silent verification can only use the pre-built in-memory cable.
        let result = if self.silent {
            self.timing
                .fixture
                .take()
                .map(|d| *d)
                .ok_or_else(|| "No generated return in this check. Devices are off.".to_owned())
        } else {
            route.monitor.check_cable(&route.ports, route.channels)
        };
        match result {
            Ok(d) => {
                self.timing.testing = Some(route);
                self.start_audio(Ok(d), Transport::Timing);
            }
            Err(e) => {
                if !self.silent {
                    self.invalidate_input();
                }
                self.reject_timing(e)
            }
        }
    }
    pub(super) fn reject_timing(&mut self, reason: impl Into<String>) {
        self.timing.testing = None;
        self.clear_test_setup();
        self.timing.series.clear();
        let message = reason.into();
        self.timing.message = Some(message.clone());
        self.warn(message);
    }
    pub(super) fn timing_result(&mut self, route: Route, result: Result<Measurement>) {
        if self.selected_route().as_ref() != Ok(&route) {
            self.reject_timing("Route changed. Check the devices and run again.");
            return;
        }
        match result {
            Ok(m) => {
                self.timing.series.add(&route, m);
                self.timing.message = None;
                self.tell("Timing measured. Temporary audio discarded. Nothing was applied.");
            }
            Err(e) => self.reject_timing(e),
        }
    }
    pub(super) fn poll_timing(&mut self) {
        let Some(d) = self.device.as_ref() else {
            return;
        };
        if self.started.elapsed() > Duration::from_secs(12) {
            self.stop(false);
            self.invalidate_input();
            self.reject_timing(
                "Timing test timed out. Check both devices. Temporary input discarded.",
            );
            return;
        }
        if !d.done() {
            return;
        }
        let mut d = self.device.take().unwrap();
        d.finish_output();
        let report = d.playback_report();
        self.listen.last = Some(report);
        let Some(route) = self.timing.testing.take() else {
            self.reject_timing("Timing check stopped. No audio was kept.");
            return;
        };
        if let Some(e) = d.error() {
            self.invalidate_input();
            self.reject_timing(e);
            return;
        }
        if self.selected_route().as_ref() != Ok(&route) {
            self.reject_timing("Settings changed. Temporary audio discarded.");
            return;
        }
        // Release both streams before the worker sees the dry input.
        let take = d.stop_measured();
        let (audio, meter) = match take {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                self.reject_timing("No temporary input reached the recorder.");
                return;
            }
            Err(e) => {
                self.reject_timing(e);
                return;
            }
        };
        self.launch("Checking the wired return", false, false, move |_| {
            let result =
                device::cable::verified_return(audio, meter, report, &route.ports, route.channels);
            Ok(Outcome::Wired(route, result))
        });
    }
    pub(super) fn test_change_monitor(&mut self) {
        self.clear_test_setup();
        if self.active() && self.transport == Transport::Timing {
            self.stop(false);
            self.reject_timing("Playback settings changed. Test cancelled and input discarded.");
        }
    }
    pub(super) fn measured_delay(&self) -> Option<i64> {
        self.timing
            .series
            .for_take(self.endpoint.as_ref()?, self.input_route)
    }
}
fn millis(frames: i64) -> String {
    format!("{:.3} ms", frames as f64 / 48.)
}
impl Studio {
    pub(super) fn timing_panel(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Wired timing");
            ui.separator();
            let back = ui.button("Back to recording");
            self.mark("timing-back", back.rect);
            if back.clicked() {
                self.leave_timing();
            }
            self.inspect_devices(ui);
            if self.silent {
                ui.colored_label(BLUE, "Synthetic input  /  Devices off");
            }
        });
        hint(ui,"Measure the trip from line out to line in. Five quiet pulses, six seconds. Temporary audio is discarded.");
        ui.add_space(6.);
        if let Some(p) = &self.endpoint {
            for (side, name, rate) in [
                ("Output", &p.output, p.output_rate),
                ("Input", &p.input, p.input_rate),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [51., 21.],
                        egui::Label::new(RichText::new(side).size(13.).color(MUTED)),
                    );
                    ui.label(RichText::new(format!("{rate} Hz")).monospace());
                    ui.add(egui::Label::new(name).truncate())
                        .on_hover_text(name);
                });
            }
            let input_count = p.input_channels;
            let prior = self.input_route;
            ui.horizontal_wrapped(|ui| {
                use crate::capture::InputRoute;
                if input_count > 1 {
                    if let InputRoute::Mono(mut selection) = self.input_route {
                        super::editor::select_input(ui, "Return", &mut selection, input_count);
                        self.input_route = InputRoute::Mono(selection);
                    } else {
                        ui.label(self.input_route.title());
                        let one = ui
                            .button("One input")
                            .on_hover_text("Measure and record only the selected line input.");
                        self.mark("input-one", one.rect);
                        if one.clicked() {
                            self.input_route = InputRoute::Mono(0);
                        }
                    }
                } else {
                    ui.label(self.input_route.title());
                }
                ui.separator();
                let v = self.listen.settings;
                ui.colored_label(
                    if v.muted { CORAL } else { BLUE },
                    if v.muted {
                        "Monitor muted".to_owned()
                    } else {
                        format!("Monitor   {} dB", v.level_db)
                    },
                );
                if input_count > 1 {
                    hint(ui, "More channels in recording setup.");
                }
            });
            if self.input_route != prior {
                self.changed_io();
            }
        }
        ui.add_space(4.);
        ui.separator();
        let selection = self.selected_route();
        if self.timing.consent.is_some() && self.timing.consent.as_ref() != selection.as_ref().ok()
        {
            self.clear_test_setup();
        }
        let ready = selection.is_ok()
            && !self.active()
            && !self.working()
            && !self.busy()
            && self.timing.open
            && self.timing_screen();
        if let Err(e) = &selection {
            ui.colored_label(GOLD, e);
        } else {
            hint(ui,"Use compatible line connections at low level. Never use a speaker output, mic input or phantom power.");
        }
        let mut permit = self.timing.consent.is_some() && ready;
        let confirm = ui.add_enabled(
            ready,
            egui::Checkbox::new(
                &mut permit,
                "Line out is connected to line in. Speakers and direct monitoring are off.",
            ),
        );
        self.mark("timing-agree", confirm.rect);
        if confirm.changed() {
            self.timing.consent = selection.ok().filter(|_| permit);
        }
        ui.horizontal_wrapped(|ui|{
            let start=ui.add_enabled(permit&&ready,Button::new(RichText::new("Start timing test").strong().color(BASE)).fill(MINT).min_size(egui::vec2(0.,30.)));
            self.mark("timing-start",start.rect);
            if start.on_hover_text("Opens input and output for six seconds. Stop or Escape cancels and discards the test.").clicked(){
                self.start_timing();
            }
            hint(ui,"Opens input and output. Esc cancels.");
        });
        if let Some(e) = &self.timing.message {
            ui.colored_label(GOLD, e);
        }
        if let Some(s) = self.timing.series.summary() {
            ui.add_space(4.);
            ui.separator();
            let color = if s.stable { MINT } else { GOLD };
            ui.horizontal_wrapped(|ui| {
                let b = ui.label(
                    RichText::new(millis(s.median))
                        .monospace()
                        .strong()
                        .size(21.)
                        .color(color),
                );
                self.mark("timing-result", b.rect);
                hint(
                    ui,
                    format!(
                        "Median   /   {}   /   Spread {}",
                        plural(s.count, "run"),
                        millis(s.spread)
                    ),
                );
                let b = ui.button("Clear");
                self.mark("timing-clear", b.rect);
                if b.clicked() {
                    self.timing.series.clear();
                }
            });
            let last = s.latest;
            let detail = ui.label(
                RichText::new(format!(
                    "Last {}    /    Drift {}    /    Spread {}    /    Match {:.0}%",
                    millis(last.offset),
                    millis(last.drift),
                    millis(last.spread),
                    last.minimum * 100.
                ))
                .size(13.)
                .color(TEXT),
            );
            self.mark("timing-stats", detail.rect);
            detail.on_hover_text("First to last pulse, range of all five offsets and weakest correlation. The median uses up to ten runs.");
            if last.inverted.iter().any(|v| *v) {
                ui.colored_label(
                    GOLD,
                    match last.inverted {
                        [true, true] => "Both inputs have reversed polarity.",
                        [false, true] => "Right input has reversed polarity.",
                        _ if self.input_route.width() == 1 => "Input polarity is reversed.",
                        _ => "Left input has reversed polarity.",
                    },
                );
            }
            if s.stable {
                hint(ui,"Nothing moved. Disconnect the return before recording. A new take on this route can use the measured delay.");
            } else {
                ui.colored_label(
                    GOLD,
                    "Results disagree. No delay suggested. Check the routing, clear and run again.",
                );
            }
        } else if !self.active() {
            hint(
                ui,
                "Repeat to compare runs. Only a new take on this route can use the result.",
            );
        }
    }
    pub(super) fn offer_timing(&mut self, ui: &mut Ui, cue: &mut recording::TakeCue) {
        let Some(value) = cue.measured else { return };
        if cue.delay == value {
            if value == 0 {
                hint(ui, "Measured on time");
            } else {
                let reset = ui.button("Reset delay");
                self.mark("timing-reset", reset.rect);
                if reset
                    .on_hover_text("Return to the original take start before placing anything.")
                    .clicked()
                {
                    cue.delay = 0;
                    cue.accepted = None;
                }
            }
            return;
        }
        let b = ui.button(format!("Use measured {}", millis(value)));
        self.mark("timing-use", b.rect);
        if b.on_hover_text(
            "Preview the delay measured on this recording route. Place take confirms the position.",
        )
        .clicked()
        {
            cue.delay = value;
            cue.accepted = None;
        }
    }
}
