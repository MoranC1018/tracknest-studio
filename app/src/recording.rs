//! Device status and recovery controls for a single dry take.
use super::ui::*;
use super::*;
use egui::{pos2, vec2, Align, Align2, FontId, Layout, RichText, Sense, Stroke, Ui};

pub(super) fn dbfs(value: f32) -> String {
    if value <= 0.000001 {
        "−∞ dBFS".to_string()
    } else {
        format!("{:.1} dBFS", crate::render::db(value))
    }
}

fn meter(ui: &mut Ui, level: capture::InputLevel) -> Rect {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 49.), Sense::hover());
    let p = ui.painter_at(all);
    let bar = Rect::from_min_size(all.left_top() + vec2(13., 4.), vec2(all.width() - 26., 15.));
    let x = |db: f32| bar.left() + bar.width() * (1. + db / 60.).clamp(0., 1.);
    p.rect_filled(bar, 2., ROW);
    for (v, h, intensity) in [
        (level.live, bar.height(), 0.52),
        (level.rms, bar.height() * 0.48, 1.),
    ] {
        for (a, b, color) in [(-60., -12., MINT), (-12., -3., GOLD), (-3., 0., CORAL)] {
            let l = x(a);
            let r = x(crate::render::db(v).min(b));
            if r > l {
                p.rect_filled(
                    Rect::from_min_size(pos2(l, bar.center().y - h / 2.), vec2(r - l, h)),
                    0.,
                    color.gamma_multiply(intensity),
                );
            }
        }
    }
    for mark in [-60, -48, -36, -24, -18, -12, -6, -3, 0] {
        let at = x(mark as f32);
        p.vline(
            at,
            bar.bottom()..=bar.bottom() + 4.,
            Stroke::new(1.0_f32, MUTED),
        );
        p.text(
            pos2(at, bar.bottom() + 8.),
            Align2::CENTER_TOP,
            mark.to_string(),
            FontId::monospace(11.),
            MUTED,
        );
    }
    if level.peak > 0. {
        p.vline(
            x(crate::render::db(level.peak)),
            bar.expand(3.).y_range(),
            Stroke::new(2.0_f32, TEXT),
        );
    }
    all
}

impl Studio {
    pub(super) fn capture_panel(&mut self, ui: &mut Ui) {
        let Some(device) = &self.device else { return };
        let Some((level, peaks)) = device.input_snapshot((ui.available_width() / 2.) as usize)
        else {
            return;
        };
        let cue = device.elapsed() < device.lead;
        let start = self.view.at + self.reset_at;
        let frames = level.frames as u64 * RATE as u64 / level.rate as u64;
        let total = level.capacity as u64 * RATE as u64 / level.rate as u64;
        let progress = level.frames as f32 / level.capacity as f32;
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.heading(format!("Take {:02}", self.session.p.media.len() + 1));
            ui.separator();
            hint(
                ui,
                format!(
                    "{} Hz   /   Mono   /   {} bars   /   From {}",
                    level.rate,
                    self.bars,
                    bars(start)
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}  /  {}", time(frames), time(total)))
                        .size(18.)
                        .monospace()
                        .color(if cue { GOLD } else { CORAL }),
                );
            });
        });
        ui.add_space(14.);
        let h = (ui.available_height() * 0.54).clamp(173., 364.);
        let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        self.mark("take-wave", outer);
        let p = ui.painter_at(outer);
        let wave = Rect::from_min_max(outer.min + vec2(0., 24.), outer.max);
        p.rect_filled(outer, 2., PANEL);
        let now = wave.left() + progress * wave.width();
        p.rect_filled(
            Rect::from_min_max(wave.min, pos2(now, wave.bottom())),
            0.,
            egui::Color32::from_rgb(44, 34, 41),
        );
        p.hline(outer.x_range(), wave.top(), Stroke::new(1.0_f32, EDGE));
        let origin = self.session.p.frame(start);
        for i in 0..self.bars {
            let tick = start + i * BAR;
            let offset = self.session.p.frame(tick).saturating_sub(origin);
            let at = wave.left() + wave.width() * offset as f32 / total.max(1) as f32;
            if at >= wave.right() {
                break;
            }
            p.vline(at, wave.y_range(), Stroke::new(1.0_f32, EDGE));
            if self.bars <= 16 || i % 2 == 0 {
                p.text(
                    pos2(at + 6., outer.top() + 12.),
                    Align2::LEFT_CENTER,
                    format!("{}", tick / BAR + 1),
                    FontId::monospace(12.),
                    MUTED,
                );
            }
        }
        p.hline(wave.x_range(), wave.center().y, Stroke::new(1.0_f32, EDGE));
        let dx = wave.width() / peaks.len() as f32;
        for (n, peak) in peaks.into_iter().enumerate() {
            let x = wave.left() + (n as f32 + 0.5) * dx;
            if x > now + dx {
                break;
            }
            let size = (peak * (wave.height() * 0.46)).max(0.6);
            if peak > 0. {
                p.vline(
                    x,
                    (wave.center().y - size)..=(wave.center().y + size),
                    Stroke::new(dx.max(1.), if peak >= 1. { GOLD } else { CORAL }),
                );
            }
        }
        p.vline(
            now.clamp(wave.left() + 1., wave.right() - 1.),
            outer.y_range(),
            Stroke::new(2.0_f32, CORAL),
        );
        if cue {
            p.text(
                wave.center(),
                Align2::CENTER_CENTER,
                "Start singing after four beats",
                FontId::proportional(25.),
                TEXT,
            );
        }
        ui.add_space(15.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Input level").strong());
            hint(ui, format!("RMS   {}", dbfs(level.rms)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if cue {
                    "Waiting for downbeat".to_owned()
                } else {
                    format!("Take peak   {}", dbfs(level.peak))
                };
                let r = ui.label(
                    RichText::new(label)
                        .monospace()
                        .strong()
                        .color(if level.clipped { CORAL } else { MINT }),
                );
                self.mark("input-peak", r.rect);
            });
        });
        let bar = meter(ui, level);
        self.mark("input-level", bar);
        if level.invalid {
            ui.colored_label(
                CORAL,
                "The device sent invalid samples. Check the input before the next take.",
            );
        } else if level.clipped {
            ui.colored_label(
                CORAL,
                "Input reached full scale. Lower the input gain to avoid distortion.",
            );
        } else if frames > RATE as u64 && level.peak < 0.001 {
            ui.colored_label(
                GOLD,
                "Very little signal. Check your input and microphone level.",
            );
        } else {
            hint(
                ui,
                "Dry mono recording. The microphone is never sent to the speakers.",
            );
        }
        ui.add_space(6.);
        hint(
            ui,
            "Stop + keep adds a separate block. The count-in stays out of the recording.",
        );
    }

    pub(super) fn rescue_prompt(&mut self, ctx: &egui::Context) {
        let Some(held) = self.held_take.as_ref() else {
            return;
        };
        let duration = held.audio.frames as f64 / held.audio.rate as f64;
        let reason = held.reason.clone();
        egui::Window::new("Take still in memory")
            .id(egui::Id::new("take-rescue"))
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .default_width(430.)
            .show(ctx, |ui| {
                ui.set_min_width(430.);
                ui.label(format!("This {duration:.2} s recording could not be added to the project."));
                hint(ui, reason);
                ui.add_space(8.);
                ui.label("Save the original mono take as a new WAV. You can import it into a different project later.");
                if self.warning {
                    ui.add_space(4.);
                    ui.colored_label(GOLD, &self.alert);
                }
                ui.add_space(8.);
                ui.horizontal(|ui| self.rescue_buttons(ui));
            });
    }

    fn rescue_buttons(&mut self, ui: &mut Ui) {
        if self.discard_pending {
            let back = primary(ui, "Back to save", MINT);
            self.mark("rescue-keep", back.rect);
            if back.clicked() {
                self.discard_pending = false;
            }
            // Keep the final destructive target away from the initiating click.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirm = ui.button(RichText::new("Discard permanently").color(CORAL));
                self.mark("rescue-confirm", confirm.rect);
                if confirm.clicked() {
                    self.held_take = None;
                    self.discard_pending = false;
                    self.tell("Unplaced recording discarded.");
                }
            });
        } else {
            let save = primary(ui, "Save take as WAV", MINT);
            self.mark("rescue-wave", save.rect);
            if save.clicked() {
                self.save_held_take();
            }
            let discard = ui.button("Discard take");
            self.mark("rescue-discard", discard.rect);
            if discard.clicked() {
                self.discard_pending = true;
            }
        }
    }
}
