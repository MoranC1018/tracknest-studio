use super::effects_ui::Inspector;
use super::ui::*;
use super::*;
use crate::{automation::Parameter, project::Id, render::db};
use egui::{
    self, pos2, vec2, Align2, Button, DragValue, FontId, RichText, Sense, Slider, Stroke, Ui,
};
fn level_name(v: f32) -> String {
    if v < 0.00001 {
        "−∞".to_owned()
    } else {
        format!("{:.1}", db(v))
    }
}
fn meter(ui: &mut Ui, level: device::Level, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(63., h), Sense::hover());
    let painter = ui.painter_at(rect);
    let position = |db: f32| rect.bottom() - h * ((db + 60.) / 66.).clamp(0., 1.);
    for mark in [-48, -36, -24, -18, -12, -6, 0] {
        if h < 137. && mark % 12 != 0 {
            continue;
        }
        let y = position(mark as f32);
        painter.hline(rect.x_range(), y, Stroke::new(0.75_f32, EDGE));
        painter.text(
            pos2(rect.right(), y),
            Align2::RIGHT_CENTER,
            mark.to_string(),
            FontId::monospace(10.),
            MUTED,
        );
    }
    for i in 0..2 {
        let x = rect.left() + i as f32 * 16.;
        painter.rect_filled(
            Rect::from_min_size(pos2(x, rect.top()), vec2(12., h)),
            2.,
            BASE,
        );
        for (value, width, c) in [
            (level.peak[i], 12., MINT.gamma_multiply(0.6)),
            (level.rms[i], 7., MINT),
        ] {
            let hh = position(db(value));
            for (a, b, color) in [(-60., -6., c), (-6., 0., GOLD), (0., 6., CORAL)] {
                let top = hh.max(position(b));
                let bottom = position(a);
                if top < bottom {
                    painter.rect_filled(
                        Rect::from_min_size(
                            pos2(x + (12. - width) / 2., top),
                            vec2(width, bottom - top),
                        ),
                        0.,
                        color,
                    );
                }
            }
        }
    }
}
fn fader(ui: &mut Ui, db: &mut f32, level: device::Level, h: f32) {
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.spacing_mut().slider_width = h;
        ui.add(
            Slider::new(db, -90.0..=12.0)
                .vertical()
                .step_by(0.1)
                .show_value(false),
        );
        meter(ui, level, h);
    });
    ui.horizontal(|ui| {
        ui.add(
            DragValue::new(db)
                .range(-90.0..=12.)
                .speed(0.1)
                .fixed_decimals(1)
                .suffix(" dB"),
        );
        if ui.small_button("0").on_hover_text("Unity gain").clicked() {
            *db = 0.
        }
    });
}
impl Studio {
    fn show_peak(&mut self, ui: &mut Ui, id: Id) {
        let v = self.held.get(&id).copied().unwrap_or(0.);
        let clipped = self.clipping.contains(&id);
        let label = if clipped {
            format!("CLIP {}", level_name(v))
        } else {
            format!("Peak {}", level_name(v))
        };
        if ui
            .add(
                Button::new(
                    RichText::new(label)
                        .monospace()
                        .size(11.5)
                        .color(if clipped { CORAL } else { MUTED }),
                )
                // Hold the adjacent insert still as the number changes.
                .min_size(vec2(if id == 0 { 0. } else { 80. }, 0.))
                .frame(false),
            )
            .on_hover_text("Reset peak hold")
            .clicked()
        {
            self.clipping.remove(&id);
            self.held.remove(&id);
        }
    }
    fn mix_strip(&mut self, ui: &mut Ui, id: Id, index: usize, h: f32) {
        let p = &self.session.p;
        let bus = p.bus(id).is_some();
        let (mut m, mut name, col, volume, motion) = if let Some(b) = p.bus(id) {
            (b.mix, b.name.clone(), LILAC, &b.volume, &b.motion)
        } else if let Some(t) = p.track(id) {
            let color = t.clips.first().map_or(MUTED, |c| tint(&p.blocks[&c.block]));
            (t.mix, t.name.clone(), color, &t.volume, &t.motion)
        } else {
            return;
        };
        let written = !volume.empty() || !motion.empty();
        let reading = volume.active() || motion.active();
        let pan_lane = motion.pan.active();
        let delay_lane = motion.delay.active();
        let original = m;
        let level = self
            .levels
            .tracks
            .iter()
            .find(|v| v.0 == id)
            .map(|v| v.1)
            .unwrap_or_default();
        ui.set_width(138.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding.x = 5.;
            let kind = if bus { "BUS" } else { "TRACK" };
            ui.colored_label(
                col,
                RichText::new(format!("{kind} {:02}", index + 1)).size(12.),
            );
            let b = pill(ui, "Automate", written, if reading { LILAC } else { GOLD });
            self.mark(format!("mix-volume-{id}"), b.rect);
            if b.on_hover_text(
                "Draw volume, pan or delay send in Arrange. The fader stays independent.",
            )
            .clicked()
            {
                self.open_lane(id, Parameter::Volume);
            }
        });
        if ui
            .add(egui::TextEdit::singleline(&mut name).desired_width(132.))
            .changed()
        {
            self.apply(Command::TrackName { track: id, name });
        }
        if self.scope() == 0 && !self.session.p.buses().is_empty() {
            self.bus_link(ui, id);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().button_padding.x = 5.;
            let b = pill(ui, "M", m.mute, CORAL);
            self.mark(format!("mute-{id}"), b.rect);
            if b.on_hover_text("Mute direct audio and sends").clicked() {
                m.mute = !m.mute
            }
            let solo = pill(ui, "S", m.solo, GOLD);
            self.mark(format!("solo-{id}"), solo.rect);
            if solo.on_hover_text("Solo").clicked() {
                m.solo = !m.solo
            }
            if pill(ui, "Ø", m.polarity, BLUE)
                .on_hover_text("Invert polarity")
                .clicked()
            {
                m.polarity = !m.polarity
            }
            if bus {
                let count = self.session.p.inputs(id).count();
                let inspect = ui.button(RichText::new(plural(count, "input")).size(12.));
                self.mark(format!("bus-open-{id}"), inspect.rect);
                if inspect
                    .on_hover_text("Manage the inputs of this bus.")
                    .clicked()
                {
                    self.inspect_bus(id);
                }
            }
        });
        ui.spacing_mut().slider_width = 83.;
        ui.horizontal(|ui| {
            if pan_lane {
                let b = ui.add_sized(
                    [138., 22.],
                    Button::new(RichText::new("Pan curve").color(LILAC)),
                );
                self.mark(format!("mix-lane-pan-{id}"), b.rect);
                if b.on_hover_text(
                    "Pan follows the curve. Open it to edit or bypass and return to the fixed pan.",
                )
                .clicked()
                {
                    self.open_lane(id, Parameter::Pan)
                }
                return;
            }
            hint(ui, "Pan");
            if ui
                .add(Slider::new(&mut m.pan, -1.0..=1.).show_value(false))
                .on_hover_text(format!("{:+.2} · Double-click to center", m.pan))
                .double_clicked()
            {
                m.pan = 0.
            }
        });
        if delay_lane {
            let b = ui.add_sized(
                [138., 22.],
                Button::new(RichText::new("Delay send curve").color(LILAC)),
            );
            self.mark(format!("mix-lane-delay-{id}"), b.rect);
            if b.on_hover_text("The send follows the curve. Open it to edit or bypass and return to the fixed send.").clicked(){
                self.open_lane(id,Parameter::Delay)
            }
        } else {
            let send = ui.add(
                DragValue::new(&mut m.send)
                    .range(0.0..=1.)
                    .speed(0.01)
                    .fixed_decimals(2)
                    .prefix("Delay send "),
            );
            self.mark(format!("delay-send-{id}"), send.rect);
        }
        let room = ui.add(
            DragValue::new(&mut m.reverb)
                .range(0.0..=1.)
                .speed(0.01)
                .fixed_decimals(2)
                .prefix("Reverb send "),
        );
        self.mark(format!("reverb-send-{id}"), room.rect);
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 0.;
            ui.spacing_mut().item_spacing.x = 4.;
            self.show_peak(ui, id);
            ui.spacing_mut().button_padding.x = 4.;
            let edit = pill(ui, "Chorus", m.chorus.on, LILAC);
            self.mark(format!("chorus-{id}"), edit.rect);
            if edit
                .on_hover_text("Edit stereo chorus on this channel. Highlighted when enabled.")
                .clicked()
            {
                self.inspector = Inspector::Chorus(id);
            }
        });
        let fader_area = ui.scope(|ui| fader(ui, &mut m.db, level, h)).response.rect;
        self.mark(format!("level-{id}"), fader_area);
        if self.advanced {
            ui.separator();
            overline(ui, "CHANNEL EQ");
            let bypass = ui.checkbox(&mut m.eq_bypass, "Bypass EQ");
            self.mark(format!("eq-bypass-{id}"), bypass.rect);
            for (v, title) in m.eq.iter_mut().zip(["Low ", "Mid ", "High "]) {
                ui.add(
                    DragValue::new(v)
                        .speed(0.2)
                        .range(-18.0..=18.)
                        .prefix(title)
                        .suffix(" dB"),
                );
            }
            let compress = ui.checkbox(&mut m.compression, "Compress");
            self.mark(format!("compress-{id}"), compress.rect);
            let threshold = ui.add_enabled(
                m.compression,
                DragValue::new(&mut m.threshold)
                    .range(-60.0..=0.)
                    .speed(0.2)
                    .prefix("At ")
                    .suffix(" dB"),
            );
            self.mark(format!("threshold-{id}"), threshold.rect);
            hint(ui, "3:1  /  10 ms  /  140 ms");
            let order = ui.checkbox(&mut m.compress_first, "Compress first");
            self.mark(format!("comp-first-{id}"), order.rect);
            order.on_hover_text("Compress before the EQ. Clear to equalize first.");
            if ui
                .button("Reset strip")
                .on_hover_text("Reset the fixed mixer settings. Drawn curves are preserved.")
                .clicked()
            {
                m = Mix::default()
            }
            if self.session.p.track(id).is_some_and(|t| t.clips.is_empty())
                && ui.button("Remove empty").clicked()
            {
                self.apply(Command::RemoveTrack(id));
                return;
            }
        }
        if m != original {
            self.apply(Command::Mix {
                track: id,
                value: m,
            });
        }
    }
    fn master(&mut self, ui: &mut Ui, h: f32) {
        let mut db = self.session.p.master_db;
        let mut ret = self.session.p.return_db;
        ui.set_width(144.);
        ui.colored_label(MINT, "MASTER");
        ui.label(RichText::new("Stereo out").strong().size(17.));
        ui.add_space(6.);
        if ui.button("Reset peaks").clicked() {
            self.held.clear();
            self.clipping.clear()
        }
        ui.add_space(2.);
        hint(ui, "Post fader · dBFS");
        ui.add_space(3.);
        let ret_ctl = ui.add(
            DragValue::new(&mut ret)
                .range(-90.0..=12.)
                .speed(0.1)
                .prefix("Return ")
                .suffix(" dB"),
        );
        self.mark("return-level", ret_ctl.rect);
        self.show_peak(ui, 0);
        fader(ui, &mut db, self.levels.main, h);
        if self.advanced {
            ui.separator();
            overline(ui, "SHARED RETURN");
            hint(ui, "Delay and reverb. Wet only, post-fader sends.");
            hint(
                ui,
                "Stems include one separate return. Master gain is excluded.",
            );
            if ui.button("Mute return").clicked() {
                ret = -90.
            }
        }
        if db != self.session.p.master_db || ret != self.session.p.return_db {
            self.apply(Command::Master { db, return_db: ret });
        }
    }
    pub(super) fn mixer(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Mixer");
            if self.scope() != 0 {
                ui.colored_label(LILAC, "Group channels");
                if ui.button("Back to song").clicked() {
                    self.back();
                    self.page = Page::Mixer
                }
            }
            if self.scope() == 0 {
                self.route_toolbar(ui);
            }
            if self.scope() != 0 || !self.routing.open {
                let advanced = pill(ui, "Details", self.advanced, MINT);
                self.mark("mix-details", advanced.rect);
                if advanced
                    .on_hover_text("Show EQ, compression and return settings.")
                    .clicked()
                {
                    self.advanced = !self.advanced;
                }
                let fx = pill(ui, "Effects", self.inspector == Inspector::Shared, LILAC);
                self.mark("mix-effects", fx.rect);
                if fx
                    .on_hover_text("Set delay, tempo sync, reverb and effect order.")
                    .clicked()
                {
                    self.inspector = if self.inspector == Inspector::Shared {
                        Inspector::Closed
                    } else {
                        Inspector::Shared
                    };
                }
                hint(ui, "Automate volume, pan and delay send.");
            } else {
                hint(
                    ui,
                    "One output per channel. Changing the routing stops playback.",
                );
            }
        });
        ui.add_space(5.);
        if self.scope() == 0 && self.routing.open {
            self.routing_panel(ui);
            return;
        }
        match self.inspector {
            Inspector::Closed => {}
            Inspector::Shared => self.effects_panel(ui),
            Inspector::Chorus(id) => self.chorus_panel(ui, id),
        }
        if self.inspector != Inspector::Closed {
            ui.add_space(6.);
        }
        let buses = if self.scope() == 0 {
            self.session
                .p
                .buses()
                .iter()
                .map(|b| b.id)
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let controls =
            if self.advanced { 550. } else { 337. } + if buses.is_empty() { 0. } else { 22. };
        let height = (ui.available_height() - controls).clamp(92., 315.);
        let ids = self
            .session
            .p
            .tracks_in(self.scope())
            .unwrap_or_default()
            .iter()
            .map(|t| t.id)
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt("strips-height")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    card().show(ui, |ui| ui.vertical(|ui| self.master(ui, height)));
                    if ids.is_empty() && buses.is_empty() {
                        ui.vertical(|ui| {
                            ui.add_space(48.);
                            ui.heading("No channels yet");
                            hint(
                                ui,
                                "Add a track to the arrangement. Its mixer channel appears here.",
                            );
                            if ui.button("Go to Arrange").clicked() {
                                self.page = Page::Arrange
                            }
                        });
                        return;
                    }
                    egui::ScrollArea::horizontal()
                        .id_salt("channels")
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                for (index, id) in buses
                                    .iter()
                                    .copied()
                                    .enumerate()
                                    .chain(ids.iter().copied().enumerate())
                                {
                                    ui.push_id(id, |ui| {
                                        let strip = card().show(ui, |ui| {
                                            ui.vertical(|ui| self.mix_strip(ui, id, index, height))
                                        });
                                        if self.routing.reveal == Some(id) {
                                            strip.response.scroll_to_me(Some(egui::Align::Min));
                                            self.routing.reveal = None;
                                        }
                                    });
                                }
                            });
                        });
                });
            });
    }
    fn go_to_measurement(&mut self, frame: u64) {
        if self.recording() {
            return;
        }
        self.stop(false);
        while !self.parents.is_empty() {
            self.back();
        }
        self.page = Page::Arrange;
        let tick = self.session.p.tick(frame);
        let end = self.session.p.length(0);
        self.seek_to(tick.min(end));
        self.view.first = self.view.cursor.saturating_sub(PPQ * 2);
        if tick > end {
            self.tell("The marker is in the effect tail. The playhead is at the song end.");
        }
    }
    fn master_waveform(&mut self, ui: &mut Ui, m: &formats::MasterCheck) {
        let h = (46. + (ui.ctx().screen_rect().height() - 640.) * 0.48).clamp(46., 156.);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        self.mark("master-waveform", rect);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3., BASE);
        let y = rect.center().y;
        let height = (rect.height() / 2. - 3.).max(1.);
        painter.hline(rect.x_range(), y, Stroke::new(1_f32, EDGE));
        let count = m.overview.len();
        let step = rect.width() / count.max(1) as f32;
        // Retain extrema for every interval even on narrow panels.
        for (i, &[lo, hi]) in m.overview.iter().enumerate() {
            let x = rect.left() + (i as f32 + 0.5) * step;
            let color = if hi >= 1. || lo <= -1. { CORAL } else { MINT };
            let top = y - hi.min(1.) * height;
            let bottom = y - lo.max(-1.) * height;
            if bottom > top {
                painter.vline(x, top..=bottom, Stroke::new(step.max(1.), color));
            }
        }
        if let Some(at) = m.peak_frame {
            let x = rect.left() + rect.width() * (at - m.start_frame) as f32 / m.frames as f32;
            painter.vline(x, rect.y_range(), Stroke::new(1.5_f32, GOLD));
        }
        if let Some(pos) = response.hover_pos() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0., 1.);
            let at = m.start_frame + (m.frames.saturating_sub(1) as f64 * t as f64).round() as u64;
            painter.vline(pos.x, rect.y_range(), Stroke::new(1_f32, TEXT));
            if response.clicked() {
                self.go_to_measurement(at);
            }
            response.on_hover_text(format!("{}   Click to go to Arrange", time(at)));
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(peak) = m.peak_frame {
                let button = ui
                    .button(format!("Go to peak   {}", time(peak)))
                    .on_hover_text("Find the loudest sample on the song timeline.");
                self.mark("master-peak", button.rect);
                if button.clicked() {
                    self.go_to_measurement(peak);
                }
            }
            if let Some(first) = m.first_clip {
                let button =
                    ui.button(RichText::new(format!("First clip   {}", time(first))).color(CORAL));
                self.mark("master-first-clip", button.rect);
                if button.clicked() {
                    self.go_to_measurement(first);
                }
            }
        });
    }
    fn master_panel(&mut self, ui: &mut Ui, enabled: bool) {
        ui.separator();
        ui.horizontal_wrapped(|ui|{
            let button=ui.add_enabled(enabled,Button::new("Check master"))
                .on_hover_text("Measure this song or range before dither with the current release setting. No speaker playback or level changes.");
            self.mark("check-master",button.rect);
            if button.has_focus(){self.mark("check-master-focus",button.rect);}
            if button.clicked(){self.check_master();}
            if let Some(reading)=self.current_check(){
                hint(ui,format!("{} measured",time(reading.frames)));
            }else{
                hint(ui,"Measure loudness and peaks without playback.");
            }
        });
        let Some(m) = self.current_check() else {
            return;
        };
        let fmt = |v: Option<f64>| v.map_or_else(|| "—".into(), |x| format!("{x:.1}"));
        ui.columns(3, |cols| {
            for (ui, (label, v, unit)) in cols.iter_mut().zip([
                ("INTEGRATED", m.lufs, "LUFS"),
                ("SAMPLE PEAK", m.sample_dbfs, "dBFS"),
                ("TRUE PEAK", m.true_dbtp, "dBTP"),
            ]) {
                overline(ui, label);
                ui.label(RichText::new(format!("{} {unit}", fmt(v))).strong().color(
                    if v.is_some_and(|x| x >= 0.) && unit != "LUFS" {
                        CORAL
                    } else {
                        MINT
                    },
                ));
            }
        });
        self.master_waveform(ui, &m);
        if m.sample_dbfs.is_none() {
            ui.colored_label(GOLD, "The mix is silent. Check mute, solo and routing.");
        } else if m.sample_dbfs.is_some_and(|x| x >= 0.) {
            ui.colored_label(CORAL, "Lower the master level before 24-bit export.");
        } else if m.true_dbtp.is_some_and(|x| x >= 0.) {
            ui.colored_label(
                GOLD,
                "Peaks between samples may clip. Lower the master to leave headroom.",
            );
        } else if m.lufs.is_none() {
            hint(
                ui,
                "The mix is too short or quiet for an integrated reading.",
            );
        }
    }
    pub(super) fn choose_delivery(&mut self, mode: ExportKind) {
        if mode == self.render_mode {
            return;
        }
        self.render_mode = mode;
        self.delivery.include_muted = false;
        let folder = match mode {
            ExportKind::Audio(Output::Stems) => "Stems",
            ExportKind::Audio(Output::TrackFeeds) => "Track feeds",
            ExportKind::Audio(Output::Blocks) => "Blocks",
            ExportKind::Audio(Output::Explode) => "Constituents",
            _ => return,
        };
        self.folder_name = folder.to_string();
    }
    pub(super) fn export_panel(&mut self, ui: &mut Ui) {
        let routed = !self.session.p.buses().is_empty();
        if !routed && self.render_mode == ExportKind::Audio(Output::TrackFeeds) {
            self.render_mode = ExportKind::Audio(Output::Stems);
            if self.folder_name == "Track feeds" {
                self.folder_name = "Stems".into();
            }
        }
        let populated = self.session.p.tracks.iter().any(|t| !t.clips.is_empty());
        let offline = self.session.p.offline_count();
        let duration = self.session.p.song_frames();
        egui::ScrollArea::vertical().id_salt("export").show(ui, |ui| {
            ui.heading("Export");
            hint(ui,format!("{}   /   {}   /   {}   /   48 kHz",self.session.p.name,plural(self.session.p.tracks.len(),"track"),time(duration)));
            ui.add_space(8.);
            ui.columns(2,|cols|{
                cols[0].vertical(|ui|{
                    ui.spacing_mut().item_spacing.y=if ui.available_height() < 510. { 3. } else { 5. };
                    overline(ui,"STEREO MASTER");
                    for (key,mode,label,help) in [
                        ("wav",ExportKind::Audio(Output::Master),"WAV · 24-bit","Dithered stereo mix. Clipping stops export."),
                        ("flac",ExportKind::Audio(Output::Flac),"FLAC · 24-bit","The same samples as 24-bit WAV, compressed losslessly."),
                        ("float",ExportKind::Audio(Output::Float),"WAV · 32-bit float","Full precision for further mastering."),
                        ("stems",ExportKind::Audio(Output::Stems),"Aligned stems",if routed{"Direct tracks, final buses and one wet return."}else{"One post-fader file per track plus one shared return."}),
                        ("feeds",ExportKind::Audio(Output::TrackFeeds),"Tracks before buses","One file per track for remixing. Includes a reference return."),
                        ("blocks",ExportKind::Audio(Output::Blocks),"Blocks and groups","Trim each placement. Keep groups together."),
                        ("parts",ExportKind::Audio(Output::Explode),"Constituent blocks","Expand groups into individual clips."),
                        ("midi",ExportKind::Midi,"MIDI","Instrument notes, velocities and song tempo."),
                    ] {
                        if key=="feeds" && !routed {continue;}
                        if key=="stems" || key=="midi" {
                            ui.add_space(2.);
                            ui.separator();
                            overline(ui,if key=="stems" {"SEPARATE AUDIO"} else {"NOTES"});
                        }
                        let choice=ui.radio(self.render_mode==mode,RichText::new(label).strong());
                        self.mark(format!("export-{key}"),choice.rect);
                        if choice.clicked(){self.choose_delivery(mode)}
                        hint(ui,help);
                    }
                });
                let bundle=self.render_mode.extension().is_none();
                card().show(&mut cols[1],|ui|{
                    ui.set_min_width(ui.available_width());
                    let mut valid=populated&&offline==0;
                    if ui.ctx().screen_rect().height() < 745. {ui.spacing_mut().item_spacing.y=3.;}else{overline(ui,"SETTINGS");}
                    if let ExportKind::Audio(mode)=self.render_mode{
                        valid &= self.delivery_choices(ui,mode,duration,valid);
                        if bundle {
                            ui.label("New folder");
                            ui.text_edit_singleline(&mut self.folder_name);
                            hint(ui,"The JSON manifest lists IDs, start times and tempo points.");
                        }
                        if ui.ctx().screen_rect().height()>=745. || bundle {
                        ui.separator();
                        hint(ui,match mode{
                            Output::Master|Output::Float=>"Includes the shared effects and master fader.",
                            Output::Flac=>"Includes the shared effects and master fader. Tracknest checks the full file before saving. Clipping stops export.",
                            Output::TrackFeeds=>"These track files skip bus effects and bus mutes. The separate wet return is for reference. Use Aligned stems to match the mix.",
                            Output::Stems if routed=>"Sum the final buses, direct tracks and one wet return. Apply master gain once after summing.",
                            Output::Stems=>"Sum all tracks and the wet return once. Apply the master gain after summing.",
                            Output::Blocks=>"Each group includes its internal mix. The parent track is bypassed.",
                            Output::Explode=>"Each clip plays before parent channels and shared group effects."
                        });}
                    }else{
                        let mut map = !self.delivery.literal_keys;
                        let drums=ui.checkbox(&mut map,"Drum sounds on MIDI channel 10");
                        self.mark("midi-percussion",drums.rect);
                        if drums.changed(){self.delivery.literal_keys = !map;}
                        hint(ui,if map{"Use kit keys for the drum sounds. Other instruments keep their written pitches."}else{"Keep every written pitch. All instruments use melodic channels."});
                        ui.separator();
                        hint(ui,"Whole song. Audio, effects and instrument sounds stay in your .nest project.");
                    }
                    if !bundle && self.render_mode!=ExportKind::Midi {
                        self.master_panel(ui,valid);
                    }
                    ui.add_space(10.);
                    let name=if bundle{"Choose parent folder"}else{"Choose destination"};
                    let button=ui.add_enabled(valid,Button::new(RichText::new(name).strong().color(BASE)).fill(MINT).min_size(vec2(ui.available_width().min(202.),36.)));
                    self.mark("export-destination",button.rect);
                    if valid {self.mark("export-ready",button.rect);}
                    if button.clicked(){self.export()}
                    if !populated{hint(ui,"Drag a block onto the timeline to enable export.")}
                    if offline>0{ui.colored_label(CORAL,"Restore missing media before exporting.");}
                    if self.clipping.contains(&0){ui.colored_label(CORAL,"The master clipped during playback.");}
                    ui.separator();
                    hint(ui,"Exports stay on this computer. Save the project separately to keep every take and edit.");
                });
            });
        });
    }
}
