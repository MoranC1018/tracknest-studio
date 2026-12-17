//! Window-only input and output choices. Scanning and confirmation never
//! open a recording or playback stream.
use super::ui::*;
use super::*;
use device::ports::{Choices, Devices, Inspection, Selection, Side};
use egui::{vec2, Button, Context, Key, Modifiers, RichText, Ui};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct Picker {
    pair: bool,
    devices: Option<Devices>,
    task: Option<Receiver<Result<Devices>>>,
    error: Option<String>,
    column: Side,
    reveal: bool,
}
impl Picker {
    fn reload(&mut self, source: Inspection, selected: &Selection) {
        self.error = None;
        self.devices = None;
        self.reveal = true;
        let pair = self.pair;
        let previous = selected.clone();
        if !source.hardware() {
            self.receive(Devices::read(source, &previous, pair));
            return;
        }
        // Some audio drivers are slow to enumerate. Keep Cancel, the
        // window and the UI thread responsive. A closed receiver simply
        // discards the result. Device handles are rechecked on confirmation.
        let (send, reply) = mpsc::channel();
        match std::thread::Builder::new()
            .name("Audio devices".into())
            .spawn(move || {
                let _ = send.send(Devices::read(source, &previous, pair));
            }) {
            Ok(_) => self.task = Some(reply),
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn receive(&mut self, r: Result<Devices>) {
        self.task = None;
        match r {
            Ok(devices) => self.devices = Some(devices),
            Err(e) => self.error = Some(e),
        }
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(reply) = &self.task {
            match reply.try_recv() {
                Ok(result) => self.receive(result),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(30)),
                Err(TryRecvError::Disconnected) => {
                    self.receive(Err("Device check stopped. Try Refresh.".into()))
                }
            }
        }
    }
    fn arrows(&mut self, ctx: &Context) {
        let Some(menu) = &mut self.devices else {
            return;
        };
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if self.pair && key(Key::ArrowLeft) {
            self.column = Side::Input;
            self.reveal = true
        }
        if key(Key::ArrowRight) {
            self.column = Side::Output;
            self.reveal = true
        }
        let forward = key(Key::ArrowDown);
        if forward || key(Key::ArrowUp) {
            let col = if self.column == Side::Input {
                menu.input.as_mut().unwrap_or(&mut menu.output)
            } else {
                &mut menu.output
            };
            col.step(forward);
            self.error = None;
            self.reveal = true;
        }
    }
}
impl Studio {
    fn inspection(&self) -> Inspection {
        if self.silent {
            self.listen.simulation
        } else {
            Inspection::Native
        }
    }
    pub(crate) fn simulate_equipment(&mut self) -> Result<()> {
        if !self.silent || self.active() {
            return Err("Generated devices require a silent check.".into());
        }
        self.listen.simulation = Inspection::Rehearsal { unplugged: false };
        Ok(())
    }
    pub(crate) fn rehearsal_devices(&self) -> Result<(Option<usize>, bool)> {
        if !self.silent || !matches!(self.listen.simulation, Inspection::Rehearsal { .. }) {
            return Err("Only generated routes are available to a silent check.".into());
        }
        Ok((
            self.endpoint.as_ref().map(|info| info.input_channels),
            self.listen.selected.output.is_some(),
        ))
    }
    #[cfg(test)]
    pub(super) fn unplug_example_input(&mut self) {
        assert!(self.silent);
        self.listen.simulation = Inspection::Rehearsal { unplugged: true };
    }
    pub(super) fn invalidate_input(&mut self) {
        self.endpoint = None;
        self.input_route = Default::default();
        self.changed_io();
    }
    fn apply_equipment(&mut self, selected: Selection, pair: bool) -> Result<()> {
        if self.active() {
            return Err("Stop playback or recording before choosing devices.".into());
        }
        let source = self.inspection();
        if pair {
            let checked = source.check(&selected)?;
            let binding = checked.binding.as_deref().ok_or("Check both devices.")?;
            self.listen.selected = Selection::from(binding);
            self.checked_ports(checked);
            self.tell("Devices checked. Choose input channels before recording. Microphone off.");
        } else {
            let output = source.output(&selected)?;
            if self.listen.selected.output.as_ref() != Some(&output) {
                self.invalidate_input();
                self.tell("Listening output changed. Check devices before recording.");
            }
            self.listen.selected.output = Some(output);
        }
        self.listen.output = self
            .listen
            .selected
            .output
            .as_ref()
            .map(|o| Ok(o.description()));
        Ok(())
    }
    pub(super) fn inspect_pair(&mut self) {
        if self.active() || matches!(self.inspection(), Inspection::Disabled) {
            return;
        }
        if let Err(e) = self.apply_equipment(self.listen.selected.clone(), true) {
            self.invalidate_input();
            self.warn(e);
        }
    }
    pub(super) fn inspect_listening(&mut self) {
        if self.active() {
            return;
        }
        if let Err(e) = self.apply_equipment(self.listen.selected.clone(), false) {
            if !matches!(self.inspection(), Inspection::Disabled) {
                self.invalidate_input();
            }
            self.listen.output = Some(Err(e));
        }
    }
    pub(super) fn choose_equipment(&mut self, pair: bool) {
        if self.active() || self.busy() || self.intent.is_some() || self.equipment.is_some() {
            return;
        }
        let mut panel = Picker {
            pair,
            devices: None,
            task: None,
            error: None,
            column: if pair { Side::Input } else { Side::Output },
            reveal: true,
        };
        panel.reload(self.inspection(), &self.listen.selected);
        self.equipment = Some(panel);
    }
    fn equipment_list(
        &mut self,
        ui: &mut Ui,
        col: &mut Choices,
        current: &mut Side,
        reveal: bool,
    ) -> bool {
        let input = col.side == Side::Input;
        let label = if input {
            "Recording input"
        } else {
            "Listening output"
        };
        let accent = if input { MINT } else { BLUE };
        let heading = ui.label(
            RichText::new(label)
                .size(16.)
                .strong()
                .color(if *current == col.side { accent } else { TEXT }),
        );
        if *current == col.side {
            self.mark(format!("ports-focus-{}", col.side.label()), heading.rect);
        }
        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt(("hardware-list", col.side.label()))
            .max_height(218.)
            .min_scrolled_height(160.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if col.rows.is_empty() {
                    ui.colored_label(
                        GOLD,
                        format!(
                            "No compatible {}. Connect a device and choose Refresh.",
                            col.side.label()
                        ),
                    );
                }
                for (i, row) in col.rows.iter().enumerate() {
                    let title = row.title();
                    let format = row.details();
                    let pressed = col.selected == Some(i);
                    let (rect, response) = ui.allocate_exact_size(
                        vec2((ui.available_width() - 5.).max(64.), 54.),
                        egui::Sense::click(),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            pressed,
                            &title,
                        )
                    });
                    let fill = if pressed {
                        accent.gamma_multiply(0.15)
                    } else if response.hovered() {
                        TILE
                    } else {
                        ROW
                    };
                    let stroke = if response.has_focus() {
                        TEXT
                    } else if pressed {
                        accent
                    } else {
                        EDGE
                    };
                    ui.painter().rect(
                        rect,
                        6.,
                        fill,
                        egui::Stroke::new(1.0_f32, stroke),
                        egui::StrokeKind::Inside,
                    );
                    let clip = rect.shrink2(vec2(11., 3.));
                    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(clip));
                    for (y, s, size, color) in [
                        (8., &title, 15., if pressed { accent } else { TEXT }),
                        (29., &format, 13., MUTED),
                    ] {
                        let font = egui::FontId::proportional(size);
                        let mut job =
                            egui::text::LayoutJob::simple_singleline(s.to_string(), font, color);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(clip.width());
                        let galley = painter.layout_job(job);
                        painter.galley(egui::pos2(clip.left(), rect.top() + y), galley, color);
                    }
                    let code = col.side.label();
                    if rect.intersects(ui.clip_rect()) {
                        self.mark(format!("port-{code}-{i}"), rect);
                    }
                    if pressed {
                        self.mark(format!("port-{code}-picked-{i}"), rect);
                        if reveal {
                            if *current == col.side {
                                response.request_focus();
                            }
                            response.scroll_to_me(None);
                        }
                    }
                    if response.clicked() {
                        col.selected = Some(i);
                        *current = col.side;
                        changed = true;
                    }
                    response.on_hover_text(format!("{title}\n{format}"));
                }
            });
        if col.duplicate_names {
            ui.colored_label(GOLD, "Names repeat. Check the device before use.");
        } else if !col.rows.is_empty() && col.selected.is_none() {
            ui.colored_label(GOLD, format!("Choose an {} to continue.", col.side.label()));
        }
        changed
    }
    pub(super) fn equipment_panel(&mut self, ctx: &Context) {
        let Some(mut picker) = self.equipment.take() else {
            return;
        };
        if self.active() || self.busy() || self.intent.is_some() || self.closing {
            return;
        }
        picker.poll(ctx);
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return;
        }
        picker.arrows(ctx);
        let mut close = false;
        let mut apply = false;
        let mut refresh = false;
        let pair = picker.pair;
        let modal=egui::Modal::new(egui::Id::new("equipment-chooser")).frame(card().inner_margin(18))
            .backdrop_color(egui::Color32::from_black_alpha(146)).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-76.).clamp(420.,if pair{754.}else{468.}));
                ui.horizontal(|ui|{
                    ui.heading(if pair{"Audio devices"}else{"Choose output"});
                    if self.silent{ui.colored_label(BLUE,"Simulated  /  Devices off");}
                });
                if pair {hint(ui,"Choose a microphone or line input and where to hear the song. This window only.")}
                else{hint(ui,"All playback in this window. Your recordings and exports stay the same.")}
                ui.add_space(10.);
                if let Some(devices)=picker.devices.as_mut(){
                    let mut changed=false;
                    if let Some(input)=devices.input.as_mut(){
                        ui.columns(2,|cols|{
                            changed|=self.equipment_list(&mut cols[0],input,&mut picker.column,picker.reveal);
                            changed|=self.equipment_list(&mut cols[1],&mut devices.output,&mut picker.column,picker.reveal);
                        });
                    }else{
                        changed=self.equipment_list(ui,&mut devices.output,&mut picker.column,picker.reveal);
                    }
                    picker.reveal=false;
                    if changed{picker.error=None}
                }else if picker.task.is_some(){
                    ui.horizontal(|ui|{ui.spinner();ui.label("Checking available devices...");});
                }
                ui.add_space(8.);
                hint(ui,"Choose a numbered device to keep using it when the Windows default changes.");
                hint(ui,if pair{"Arrow keys select a device. No playback or recording starts here."}
                    else{"Up and Down select an output. No sound plays. No input is checked."});
                if let Some(message)=&picker.error {
                    let b=ui.colored_label(GOLD,message);
                    self.mark("ports-problem",b.rect);
                }
                ui.add_space(5.);
                ui.separator();
                ui.horizontal(|ui|{
                    let b=ui.add_enabled(picker.task.is_none(),Button::new("Refresh"));
                    self.mark("ports-refresh",b.rect);
                    refresh=b.clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        let ready=picker.devices.as_ref().is_some_and(|d|d.selection(&self.listen.selected).is_ok());
                        let label=if pair{"Use devices"}else{"Use output"};
                        let b=ui.add_enabled(ready,Button::new(RichText::new(label).color(BASE).strong()).fill(MINT).min_size(vec2(0.,29.)));
                        self.mark("ports-confirm",b.rect);
                        if b.has_focus(){self.mark("ports-confirm-focused",b.rect);}
                        apply=b.clicked();
                        let b=ui.button("Cancel");
                        self.mark("ports-close",b.rect);
                        close=b.clicked();
                    });
                });
            });
        self.mark("ports-panel", modal.response.rect);
        if close || modal.backdrop_response.clicked() {
            return;
        }
        if refresh {
            picker.reload(self.inspection(), &self.listen.selected)
        }
        if apply {
            let result = picker
                .devices
                .as_ref()
                .ok_or_else(|| "Refresh devices.".to_string())
                .and_then(|d| d.selection(&self.listen.selected))
                .and_then(|selection| self.apply_equipment(selection, pair));
            match result {
                Ok(()) => return,
                Err(e) => {
                    self.invalidate_input();
                    picker.error = Some(e);
                }
            }
        }
        self.equipment = Some(picker);
    }
}
