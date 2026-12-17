//! Listening controls belong to the window. They never touch the session,
//! master bus, system volume, capture device or offline renderer.
use super::ui::*;
use super::*;
use egui::{vec2, Button, Context, Key, Modifiers, RichText, Ui};

#[derive(Default)]
pub(super) struct Listening {
    pub(super) settings: device::Monitor,
    pub(super) last: Option<device::PlaybackReport>,
    pub(super) open: bool,
    focus_level: bool,
    beside_starters: bool,
    pub(super) output: Option<Result<String>>,
    pub(super) selected: device::ports::Selection,
    pub(super) simulation: device::ports::Inspection,
}
impl Listening {
    pub(super) fn path(&self) -> device::OutputPath<'_> {
        self.settings.on(self.selected.output.as_ref())
    }
}

impl Studio {
    pub(crate) fn rehearse_monitor(
        &mut self,
        buffer: usize,
    ) -> Result<(Vec<[f32; 2]>, device::PlaybackReport)> {
        if !self.silent || self.active() {
            return Err("Only available in the silent check".into());
        }
        let (pcm, health) =
            device::rehearse_monitor(&self.session.p, RATE, buffer, self.listen.settings)?;
        self.listen.last = Some(health);
        self.tell("Silent check. Generated guide and instruments. Audio devices off.");
        Ok((pcm, health))
    }
    pub(super) fn show_monitor(&mut self) {
        self.listen.open = true;
        self.listen.focus_level = true;
        self.listen.beside_starters =
            self.page == Page::Arrange && self.session.p.tracks.is_empty();
    }
    pub(super) fn escape_monitor(&mut self, ctx: &Context) -> bool {
        if self.listen.open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.listen.open = false;
            ctx.memory_mut(|m| m.stop_text_input());
            return true;
        }
        false
    }
    fn output_report(&self) -> Option<device::PlaybackReport> {
        self.device
            .as_ref()
            .map(Device::playback_report)
            .or(self.listen.last)
    }
    pub(super) fn monitor_button(&mut self, ui: &mut Ui, enabled: bool) {
        let settings = self.listen.settings;
        let r = self.output_report().unwrap_or_default();
        let mut text = "Monitor".to_owned();
        if settings.muted {
            text.push_str("  MUTED");
        } else if settings.level_db != 0 {
            text.push_str(&format!("  {} dB", settings.level_db));
        }
        if settings.mono {
            text.push_str("  Mono");
        }
        if r.missing_frames > 0 {
            text.push_str("  Gap");
        } else if r.invalid_frames > 0 {
            text.push_str("  Fault");
        } else if r.hot_frames > 0 {
            text.push_str("  Over");
        }
        let color = if settings.muted || r.missing_frames > 0 || r.invalid_frames > 0 {
            CORAL
        } else if r.hot_frames > 0 {
            GOLD
        } else if self.listen.open || settings != device::Monitor::default() {
            MINT
        } else {
            BLUE
        };
        let button = ui.add_enabled(
            enabled,
            Button::new(RichText::new(text).strong().size(12.5).color(color))
                .fill(if self.listen.open { TILE } else { ROW })
                .stroke(egui::Stroke::new(1.0_f32, EDGE)),
        );
        self.mark("monitor", button.rect);
        if settings.muted {
            self.mark("monitor-muted", button.rect);
        }
        if r.missing_frames > 0 {
            self.mark("monitor-gap", button.rect);
        }
        if button
            .on_hover_text("Headphone level, mono and playback health. The mix stays unchanged.")
            .clicked()
        {
            if self.listen.open {
                self.listen.open = false;
            } else {
                self.show_monitor();
            }
        }
    }

    pub(super) fn monitor_panel(&mut self, ctx: &Context) {
        if !self.listen.open {
            return;
        }
        let mut open = true;
        let mut bounds = ctx.screen_rect().shrink2(vec2(10., 0.));
        bounds.min.y += 105.;
        bounds.max.y -= 40.;
        // Keep the controls still when moving quickly between a slider and
        // a switch. Additional status lines grow downwards into the editor.
        let x = if self.listen.beside_starters {
            if self.page != Page::Arrange || !self.session.p.tracks.is_empty() {
                self.listen.open = false;
                return;
            }
            bounds.left() + 2.
        } else {
            bounds.right() - 368.
        };
        let window = egui::Window::new("Monitor")
            .id(egui::Id::new("tracknest-monitor"))
            .collapsible(false)
            .resizable(false)
            .default_size(vec2(366., 230.))
            .fixed_pos(egui::pos2(x, bounds.top() + 6.))
            .constrain_to(bounds)
            .open(&mut open)
            .show(ctx, |ui| self.monitor_body(ui));
        if let Some(shown) = window {
            self.mark("monitor-window", shown.response.rect);
        }
        self.listen.open = open;
    }
    fn monitor_body(&mut self, ui: &mut Ui) {
        ui.set_width(352.);
        ui.spacing_mut().item_spacing.y = 7.;
        hint(ui, "Playback only. Takes, mix and exports stay unchanged.");
        let mut settings = self.listen.settings;
        ui.horizontal(|ui| {
            ui.label("Level");
            ui.spacing_mut().slider_width = 205.;
            let slider =
                ui.add(egui::Slider::new(&mut settings.level_db, -60..=0).show_value(false));
            self.mark("monitor-level", slider.rect);
            if std::mem::take(&mut self.listen.focus_level) {
                slider.request_focus();
            }
            if slider.has_focus() {
                self.mark("monitor-focused", slider.rect);
            }
            slider.on_hover_text("Adjust playback here. Use the arrow keys for 1 dB steps.");
            ui.label(
                RichText::new(format!("{} dB", settings.level_db))
                    .monospace()
                    .color(if settings.muted { MUTED } else { MINT }),
            );
        });
        ui.horizontal(|ui| {
            let mute = pill(ui, "Mute", settings.muted, CORAL);
            self.mark("monitor-mute", mute.rect);
            if mute
                .on_hover_text("Silence playback while the song and recording keep running.")
                .clicked()
            {
                settings.muted = !settings.muted;
            }
            let mono = pill(ui, "Mono", settings.mono, BLUE);
            self.mark("monitor-mono", mono.rect);
            if mono
                .on_hover_text("Hear the average of left and right in both ears.")
                .clicked()
            {
                settings.mono = !settings.mono;
            }
            let unity = ui.add_enabled(settings.level_db != 0, Button::new("Reset level"));
            self.mark("monitor-unity", unity.rect);
            if unity
                .on_hover_text("Return to 0 dB. Mute and Mono stay as set.")
                .clicked()
            {
                settings.level_db = 0;
            }
        });
        if self.listen.settings != settings {
            self.test_change_monitor();
            self.listen.settings = settings;
            if let Some(d) = &self.device {
                d.set_monitor(settings);
            }
        }
        if settings.muted {
            ui.colored_label(CORAL, "Playback muted in this window.");
        }
        ui.separator();
        if let Some(r) = self.output_report().filter(|r| r.callbacks > 0) {
            self.transfer_details(ui, r);
        } else if self.active() {
            hint(ui, "Waiting for the first playback buffer.");
        } else {
            hint(ui, "Play a section to check for gaps in the output.");
        }
        if !self.active() {
            self.inspect_output(ui);
        }
    }
    fn inspect_output(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            let b = ui.button("Check output");
            self.mark("monitor-output", b.rect);
            let help = "Read the output name and format. Does not play or query the mic.";
            if b.on_hover_text(help).clicked() {
                self.inspect_listening();
            }
            let b = ui.button("Choose output");
            self.mark("choose-output", b.rect);
            if b.on_hover_text("Pick a listening device. No playback or microphone.")
                .clicked()
            {
                self.choose_equipment(false);
            }
            hint(ui, "No test tone.");
        });
        if let Some(output) = &self.listen.output {
            let (message, color) = match output {
                Ok(name) => (name, BLUE),
                Err(e) => (e, GOLD),
            };
            let label = egui::Label::new(RichText::new(message).color(color).size(13.)).truncate();
            let status = ui.add(label).on_hover_text(message);
            if output.is_err() {
                self.mark("monitor-no-device", status.rect);
            }
        }
    }
    fn transfer_details(&mut self, ui: &mut Ui, r: device::PlaybackReport) {
        let live = self.active();
        let rate = f64::from(r.sample_rate.max(1));
        let title = if live { "NOW PLAYING" } else { "LAST PLAYBACK" };
        ui.horizontal(|ui| {
            let t = ui.label(RichText::new(title).color(MUTED).size(11.5).strong());
            self.mark(if live { "monitor-live" } else { "monitor-last" }, t.rect);
            ui.label(
                RichText::new(format!(
                    "{}   /   {} Hz   /   {} ch",
                    if r.delivered_frames < r.sample_rate as u64 / 100 {
                        plural(r.delivered_frames as usize, "frame")
                    } else {
                        format!("{:.2} s", r.delivered_frames as f64 / rate)
                    },
                    r.sample_rate,
                    r.channels
                ))
                .size(13.)
                .color(TEXT),
            );
        });
        if r.missing_frames > 0 {
            let t = ui.colored_label(
                CORAL,
                format!(
                    "Missed {} in {}",
                    plural(r.missing_frames as usize, "frame"),
                    plural(r.starved_buffers as usize, "buffer")
                ),
            );
            self.mark("monitor-missing", t.rect);
            hint(
                ui,
                format!(
                    "First gap at +{:.3} s    /    Longest {:.2} ms",
                    r.first_gap_after.unwrap_or(0) as f64 / rate,
                    1000. * r.longest_gap as f64 / rate
                ),
            );
        } else if r.delivered_frames == 0 {
            hint(ui, "Waiting for audio.");
        } else {
            ui.colored_label(MINT, "No gaps in the playback queue");
        }
        if r.hot_frames > 0 {
            ui.colored_label(
                GOLD,
                format!(
                    "{} over 0 dBFS before Monitor",
                    plural(r.hot_frames as usize, "frame")
                ),
            );
        }
        if r.invalid_frames > 0 {
            ui.colored_label(
                CORAL,
                format!(
                    "Silenced {}",
                    plural(r.invalid_frames as usize, "invalid frame")
                ),
            );
        }
        hint(
            ui,
            format!(
                "{}   /   Up to {}",
                plural(r.callbacks as usize, "buffer"),
                plural(r.largest_buffer as usize, "frame")
            ),
        );
        hint(
            ui,
            format!(
                "Padding in frames    Start {}    End {}",
                r.startup_silence, r.end_padding
            ),
        );
    }
}
