//! Channel inserts and shared effects for song tracks, nested channels and buses.
use super::ui::*;
use super::*;
use crate::effects::{Order, Sync};
use egui::{ComboBox, DragValue, Ui};

fn amount<'a>(v: &'a mut f32, label: &'static str, max: f32) -> DragValue<'a> {
    DragValue::new(v)
        .range(0.0..=max)
        .speed(0.01)
        .fixed_decimals(2)
        .prefix(label)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Inspector {
    #[default]
    Closed,
    Shared,
    Chorus(Id),
}

impl Studio {
    pub(super) fn chorus_target(&self) -> Option<Id> {
        let p = &self.session.p;
        let scope = self.scope();
        let selected = if scope == 0 && self.routing.open {
            self.routing.selected
        } else {
            self.lane_id()
        };
        volume_ui::Strip::get(p, scope, selected)
            .map(|_| selected)
            .or_else(|| p.tracks_in(scope)?.first().map(|t| t.id))
            .or_else(|| {
                if scope == 0 {
                    p.buses().first().map(|b| b.id)
                } else {
                    None
                }
            })
    }

    pub(super) fn chorus_panel(&mut self, ui: &mut Ui, id: Id) {
        let Some(strip) = volume_ui::Strip::get(&self.session.p, self.scope(), id) else {
            self.inspector = Inspector::Closed;
            return;
        };
        let name = strip.name.to_owned();
        let mut mix = strip.mix;
        let fx = &mut mix.chorus;
        let before = *fx;
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.push_id(("chorus", id), |ui| ui.horizontal_wrapped(|ui| {
                let enabled = ui.checkbox(&mut fx.on, "Chorus");
                self.mark("chorus-enable", enabled.rect);
                enabled.on_hover_text("Compare with the dry channel. Bypassing keeps your settings.");
                let title = egui::RichText::new(&name).color(LILAC).strong();
                ui.add_sized([130., 22.], egui::Label::new(title).truncate())
                    .on_hover_text(&name);
                ui.separator();
                let rate = ui.add(DragValue::new(&mut fx.rate_hz).range(0.01..=2.)
                    .speed(0.002).fixed_decimals(3).prefix("Rate ").suffix(" Hz"));
                self.mark("chorus-rate", rate.rect);
                rate.on_hover_text("Sweeps per second. Try 0.05 for a slow shimmer.");
                let depth = ui.add(DragValue::new(&mut fx.depth_ms).range(0.0..=5.0)
                    .speed(0.02).fixed_decimals(2).prefix("Depth ").suffix(" ms"));
                self.mark("chorus-depth", depth.rect);
                depth.on_hover_text("Left and right move in opposite directions around a 10 ms delay.");
                let wet = ui.add(amount(&mut fx.wet, "Mix ", 1.));
                self.mark("chorus-wet", wet.rect);
                wet.on_hover_text("0 is dry. 1 is the moving double alone. The blend also feeds this channel’s sends.");
                let reset = ui.button("Reset");
                self.mark("chorus-reset", reset.rect);
                if reset.on_hover_text("Restore this chorus only and switch it off.").clicked() {
                    *fx = Default::default();
                }
                let close = ui.button("Close");
                self.mark("chorus-close", close.rect);
                if close.on_hover_text("Hide the controls and keep the sound.").clicked() {
                    self.inspector = Inspector::Closed;
                }
            }));
        });
        if before != *fx {
            self.apply(Command::Mix {
                track: id,
                value: mix,
            });
        }
    }

    pub(super) fn effects_panel(&mut self, ui: &mut Ui) {
        let mut fx = self.session.p.effects;
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                overline(ui, "SHARED EFFECTS");
                let modes = [
                    (Order::Parallel, "Parallel", "effects-parallel"),
                    (Order::DelayThenRoom, "Delay into reverb", "effects-echo-room"),
                    (Order::RoomThenDelay, "Reverb into delay", "effects-room-echo"),
                ];
                let order = ComboBox::from_id_salt("effects-order")
                    .width(152.)
                    .selected_text(modes[fx.order as usize].1)
                    .show_ui(ui, |ui| {
                        for (mode, title, key) in modes {
                            let b = ui.selectable_value(&mut fx.order, mode, title);
                            self.mark(key, b.rect);
                        }
                    }).response;
                self.mark("effects-order", order.rect);
                order.on_hover_text("In series, the first effect also feeds the second. Both reach the shared return.");
                let reset = ui.button("Reset effects");
                self.mark("effects-reset", reset.rect);
                if reset.on_hover_text("Restore the processors. Keep all channel sends and the return fader.").clicked() {
                    fx = Default::default();
                }
                hint(ui, "Raise a channel send. Set the wet level with Return.");
            });
            ui.horizontal_wrapped(|ui| {
                let b = ui.checkbox(&mut fx.delay_on,"Delay");
                self.mark("echo-enable",b.rect);
                let modes = [
                    (Sync::Free, "Free time", "echo-free"),
                    (Sync::Sixteenth, "1/16", "echo-sixteenth"),
                    (Sync::Eighth, "1/8", "echo-eighth"),
                    (Sync::DottedEighth, "Dotted 1/8", "echo-dot-eighth"),
                    (Sync::Quarter, "1/4", "echo-quarter"),
                    (Sync::DottedQuarter, "Dotted 1/4", "echo-dot-quarter"),
                    (Sync::Half, "1/2", "echo-half"),
                ];
                let mode = ComboBox::from_id_salt("echo-mode")
                    .width(110.)
                    .selected_text(modes[fx.sync as usize].1)
                    .show_ui(ui, |ui| {
                        for (mode, title, key) in modes {
                            let b = ui.selectable_value(&mut fx.sync, mode, title);
                            self.mark(key, b.rect);
                        }
                    }).response;
                self.mark("echo-mode",mode.rect);
                mode.on_hover_text("Use milliseconds or let repeats follow the song tempo map.");
                if fx.sync == Sync::Free {
                    let t = ui.add(DragValue::new(&mut fx.delay_ms).range(1.0..=2000.).suffix(" ms"));
                    self.mark("echo-time",t.rect);
                }else{
                    ui.colored_label(LILAC, "Tempo sync");
                }
                let fb=ui.add(amount(&mut fx.feedback,"Feedback ",0.85));
                self.mark("echo-feedback",fb.rect);
                let wet=ui.add(amount(&mut fx.echo_mix,"Delay wet ",1.));
                self.mark("echo-wet",wet.rect);
            });
            ui.horizontal_wrapped(|ui| {
                let b = ui.checkbox(&mut fx.reverb_on,"Reverb");
                self.mark("room-enable",b.rect);
                let pre=ui.add(DragValue::new(&mut fx.pre_ms).range(0.0..=250.).speed(0.5).prefix("Pre-delay ").suffix(" ms"));
                self.mark("room-pre",pre.rect);
                let decay=ui.add(DragValue::new(&mut fx.decay).range(0.15..=9.).speed(0.02).fixed_decimals(2).prefix("Decay ").suffix(" s"));
                self.mark("room-decay",decay.rect);
                let damping=ui.add(amount(&mut fx.damping,"Damping ",1.));
                self.mark("room-damping",damping.rect);
                damping.on_hover_text("Turn up for darker reflections.");
                let wet=ui.add(amount(&mut fx.room_mix,"Reverb wet ",1.));
                self.mark("room-wet",wet.rect);
            });
        });
        if self.session.p.effects != fx {
            self.apply(Command::Effects(fx));
        }
    }
}
