//! A temporary mark stays separate from saved song ranges. Only explicit
//! Save, Update and Remove actions enter the project history.
use super::{ui::*, *};
use crate::{
    regions::{Edit, Span},
    render::Excerpt,
};
use egui::{Button, ComboBox, DragValue, TextEdit, Ui};

fn beat_field(ui: &mut Ui, tick: &mut u64, offset: u64, prefix: &str) -> egui::Response {
    let mut local = tick.saturating_sub(offset);
    let field = ui
        .add(
            DragValue::new(&mut local)
                .prefix(prefix)
                .range(0..=END.saturating_sub(offset))
                .speed(1.)
                .custom_formatter(|v, _| bars(v.round() as u64))
                .custom_parser(volume_ui::parse_position)
                .update_while_editing(false),
        )
        .on_hover_text(
            "Bar.beat.tick (1.1.0 is the start). Click to type or drag one tick at a time.",
        );
    if field.changed() {
        *tick = offset + local;
    }
    field
}
impl Studio {
    // Copy the current song bounds only when requested. Later edits on
    // either page are independent, including a disabled repeat switch.
    pub(super) fn use_arrange_range(&mut self, ui: &mut Ui, tag: &str) -> Option<Excerpt> {
        if self.scope() != 0 {
            return None;
        }
        let span = self.view.cycle.span?;
        let result = span.playable(&self.session.p);
        let tip = match &result {
            Ok(w) => format!(
                "Copy {} to {} from Arrange once. Later edits are independent.",
                time(w.start),
                time(w.end)
            ),
            Err(e) => e.clone(),
        };
        let b = ui
            .add_enabled(result.is_ok(), Button::new("Use Arrange range"))
            .on_hover_text(tip.clone())
            .on_disabled_hover_text(tip);
        self.mark(tag, b.rect);
        if b.clicked() {
            result.ok()
        } else {
            None
        }
    }
    pub(super) fn opening_panel(&mut self, ctx: &egui::Context) {
        let Some(mut bars) = self.opening else { return };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.opening = None;
            return;
        }
        let mut confirmed = false;
        let mut cancelled = false;
        egui::Modal::new(egui::Id::new("opening-bars"))
            .frame(card().inner_margin(18))
            .show(ctx, |ui| {
                ui.set_width(408.);
                ui.spacing_mut().item_spacing.y = 8.;
                overline(ui, "ARRANGE");
                ui.label(
                    egui::RichText::new("Add opening bars")
                        .strong()
                        .size(19.)
                        .color(MINT),
                );
                ui.label("Make space for an intro. All tracks move together, including time-locked vocals.");
                ui.horizontal(|ui| {
                    ui.label("Empty bars");
                    let field = DragValue::new(&mut bars)
                        .speed(0.1)
                        .range(1..=END / BAR - 1)
                        .update_while_editing(false);
                    let entry = ui.add_sized([68., 26.], field);
                    self.mark("opening-count", entry.rect);
                    let tempo = self.session.p.bpm(0);
                    let seconds = bars as f64 * 240. / f64::from(tempo);
                    hint(ui, format!("{seconds:.2} s at {tempo} BPM"));
                });
                ui.separator();
                ui.label(format!("The current bar 1 becomes bar {}.", bars + 1));
                hint(ui, "Tempo changes, automation, saved ranges and take choices move with the song.");
                hint(ui, "Temporary loop, punch and export selections will clear.");
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    let go = primary(ui, "Insert bars", MINT);
                    self.mark("opening-confirm", go.rect);
                    confirmed = go.clicked();
                    let back = ui.button("Cancel");
                    self.mark("opening-cancel", back.rect);
                    cancelled = back.on_hover_text("Esc").clicked();
                });
            });
        self.opening = (!cancelled && !confirmed).then_some(bars);
        if confirmed && self.scope() == 0 && self.apply(Command::OpeningBars { bars }).is_some() {
            self.view.cycle = Default::default();
            self.punch = None;
            self.delivery.range = None;
            self.view.level = None;
            self.view.reveal = None;
            self.view.cursor = 0;
            self.view.first = 0;
            self.view.reveal_cursor = false;
            self.select_panel(Page::Arrange);
            self.tell(format!(
                "Your previous first bar is now bar {}. Ctrl+Z restores the arrangement.",
                bars + 1
            ));
        }
    }
    pub(super) fn open_ranges(&mut self) {
        if self.view.volume {
            self.toggle_volume();
        }
        self.view.cycle.open = true;
        self.page = Page::Arrange;
    }
    pub(super) fn sync_range(&mut self) {
        let c = &mut self.view.cycle;
        if let Some(old) = &c.saved {
            let current = self.session.p.region(old.id);
            if current != Some(old) {
                if let Some(rev) = current {
                    c.span = Some(rev.span);
                    c.label.clone_from(&rev.name);
                }
                c.saved = current.cloned();
            }
        }
    }
    pub(super) fn loop_selected(&mut self) {
        let p = &self.session.p;
        let mut total: Option<Excerpt> = None;
        for id in self.selected() {
            let Some(c) = p.clip(*id) else {
                return self.warn("Select a clip in the visible arrangement.");
            };
            let part = formats::clip_bounds(p, &self.view.resolve(p, c));
            total = Some(if let Some(w) = total {
                Excerpt {
                    start: w.start.min(part.start),
                    end: w.end.max(part.end),
                }
            } else {
                part
            });
        }
        let Some(w) = total else {
            return self.warn("Select one or more clips in Arrange first.");
        };
        if let Err(e) = self.set_cycle(w.into()) {
            self.warn(e);
        }
    }
    fn recall_range(&mut self, id: Id) {
        let Some(saved) = self.session.p.region(id).cloned() else {
            return;
        };
        let label = saved.name.clone();
        if let Err(e) = self.set_cycle(saved.span) {
            // Keep even an overlong mark visible so it can be repaired.
            self.stop(false);
            self.view.cycle.span = Some(saved.span);
            self.view.cycle.repeat = true;
            self.warn(e)
        }
        self.view.cycle.saved = Some(saved);
        self.view.cycle.label = label;
    }
    fn range_list(&mut self, ui: &mut Ui) {
        let current = self.view.cycle.saved.as_ref().map(|x| x.id);
        let count = self.session.p.regions().len();
        let mut pick = None;
        let menu = ui
            .add_enabled_ui(count > 0, |ui| {
                ComboBox::from_id_salt("saved-passages")
                    .width(104.)
                    .selected_text(format!("Recall ({count})"))
                    .show_ui(ui, |ui| {
                        for i in 0..count {
                            let row = &self.session.p.regions()[i];
                            let id = row.id;
                            let text = format!("{}   {}", i + 1, arrange::short(&row.name, 32));
                            let detail = row
                                .span
                                .frames(&self.session.p)
                                .map(|w| {
                                    format!(
                                        "{} to {}   ·   {}",
                                        time(w.start),
                                        time(w.end),
                                        row.name
                                    )
                                })
                                .unwrap_or_default();
                            let item = ui
                                .selectable_label(current == Some(id), text)
                                .on_hover_text(detail);
                            self.mark(format!("cycle-load-{id}"), item.rect);
                            if item.clicked() {
                                pick = Some(id);
                                ui.close_menu();
                            }
                        }
                    })
                    .response
            })
            .inner;
        self.mark("cycle-list", menu.rect);
        if let Some(id) = pick {
            self.recall_range(id)
        }
    }
    fn range_header(&mut self, ui: &mut Ui) {
        let song = self.scope() == 0;
        ui.horizontal_wrapped(|ui| {
            ui.strong(if song { "Loop range" } else { "Group loop" });
            let bar = ui
                .button("One bar")
                .on_hover_text("Mark one bar starting at the playhead.");
            self.mark("cycle-bar", bar.rect);
            if bar.clicked() {
                let start = self.view.at + self.view.cursor;
                if let Err(e) = self.set_cycle(Span::Beats {
                    start,
                    end: start + BAR,
                }) {
                    self.warn(e)
                }
            }
            let clips = ui
                .add_enabled(!self.selected().is_empty(), Button::new("Use clips"))
                .on_hover_text(
                    "Use the exact times of the selected clips, including any gaps (Ctrl+L).",
                );
            self.mark("cycle-selection", clips.rect);
            if clips.clicked() {
                self.loop_selected()
            }
            if song {
                self.range_list(ui);
            }
            let clear = ui
                .add_enabled(self.view.cycle.span.is_some(), Button::new("Clear"))
                .on_hover_text("Stop repeat and clear the temporary mark. Keep all saved ranges.");
            self.mark("cycle-clear", clear.rect);
            if clear.clicked() {
                self.stop(false);
                self.view.cycle = cycle_ui::Cycle {
                    open: true,
                    ..Default::default()
                };
            }
            let close = ui
                .button("Close")
                .on_hover_text("Hide this panel and keep the range (Esc).");
            self.mark("cycle-close", close.rect);
            if close.clicked() {
                self.view.cycle.open = false;
            }
            if ui.available_width() > 185. {
                hint(ui, "L toggles repeat");
            }
        });
    }
    fn range_fields(&mut self, ui: &mut Ui, mut span: Span) -> Span {
        let is_time = matches!(span, Span::Time { .. });
        let mut to_beats = false;
        let mut to_time = false;
        ui.horizontal_wrapped(|ui| {
            let beats = ui
                .selectable_label(!is_time, "Beats")
                .on_hover_text("Follow the tempo map. Converting from Time rounds to ticks.");
            self.mark("cycle-beats", beats.rect);
            to_beats = beats.clicked() && is_time;
            let seconds = ui
                .selectable_label(is_time, "Time")
                .on_hover_text("Anchor both ends in time, even if the song tempo changes.");
            self.mark("cycle-time", seconds.rect);
            to_time = seconds.clicked() && !is_time;
            let (l, r) = match &mut span {
                Span::Beats { start, end } => {
                    let at = self.view.at;
                    (
                        beat_field(ui, start, at, "In  "),
                        beat_field(ui, end, at, "Out  "),
                    )
                }
                Span::Time { start, end } => {
                    let bounds = 0..=u64::from(RATE) * 86400 * 64;
                    let a = editor::trim_field(
                        ui,
                        start,
                        bounds.clone(),
                        "In  ",
                        RATE,
                        self.view.cycle.frames,
                    );
                    let b =
                        editor::trim_field(ui, end, bounds, "Out  ", RATE, self.view.cycle.frames);
                    let units = ui
                        .selectable_label(self.view.cycle.frames, "Frames")
                        .on_hover_text("Show exact song frames at 48,000 per second.");
                    self.mark("cycle-frames", units.rect);
                    if units.clicked() {
                        self.view.cycle.frames = !self.view.cycle.frames;
                    }
                    (a, b)
                }
            };
            self.mark("cycle-in", l.rect);
            self.mark("cycle-out", r.rect);
            if let Ok(w) = span.frames(&self.session.p) {
                hint(ui, format!("{} long", time(w.end - w.start)));
            }
        });
        let p = &self.session.p;
        if to_time {
            if let Ok(w) = span.frames(p) {
                return w.into();
            }
        }
        if to_beats {
            if let Ok(w) = span.frames(p) {
                let beats = Span::Beats {
                    start: p.tick(w.start),
                    end: p.tick(w.end),
                };
                if beats.check().is_ok() && p.tick(w.start) >= self.view.at {
                    return beats;
                }
                self.warn("Keep this exact time range. It cannot be represented in local beats.");
            }
        }
        span
    }
    fn save_range_row(&mut self, ui: &mut Ui, span: Span, valid: bool) {
        let old = self.view.cycle.saved.clone();
        ui.horizontal_wrapped(|ui|{
            let field=ui.add(TextEdit::singleline(&mut self.view.cycle.label)
                .hint_text("Name this range").desired_width(151.).char_limit(120));
            self.mark("cycle-name",field.rect);
            let name=self.view.cycle.label.trim().to_owned();
            let allowed=valid&&!name.is_empty();
            let create=ui.add_enabled(allowed,Button::new(if old.is_some(){"Save new"}else{"Save range"}))
                .on_hover_text("Keep a new named range in this project.");
            self.mark("cycle-save",create.rect);
            let mut edit=None;
            if create.clicked(){edit=Some(Edit::Add{name:name.clone(),span});}
            if let Some(old)=&old{
                let modified=old.name!=name||old.span!=span;
                let update=ui.add_enabled(allowed&&modified,Button::new("Update"))
                    .on_hover_text(format!("Apply this name and both positions to {}.",old.name));
                self.mark("cycle-update",update.rect);
                if update.clicked(){edit=Some(Edit::Update{id:old.id,name,span});}
                let remove=ui.button("Remove").on_hover_text(format!("Remove only the saved name {}. Keep the current mark.",old.name));
                self.mark("cycle-remove",remove.rect);
                if remove.clicked(){edit=Some(Edit::Remove(old.id));}
                if modified{
                    let count=(ui.available_width()/9.).clamp(12.,64.) as usize;
                    ui.colored_label(GOLD,format!("Editing  ·  {}",arrange::short(&old.name,count.saturating_sub(8))))
                        .on_hover_text(format!("Update changes the saved range {}. Save new keeps both.",old.name));
                }else{
                    ui.colored_label(MINT,"Saved in project")
                        .on_hover_text("Use File > Save to write the project to disk.");
                }
            } else if ui.available_width()>190. { hint(ui,"Temporary until saved"); }
            if let Some(action)=edit{
                if let Some(id)=self.apply(Command::Region(action)){
                    if let Some(saved)=self.session.p.region(id).cloned(){
                        self.view.cycle.label.clone_from(&saved.name);
                        self.view.cycle.saved=Some(saved);
                        self.tell("Range stored in this project. Save the project to keep it on disk.");
                    }else{
                        self.tell("Removed the saved range. The mark is still available. Ctrl+Z restores the name.");
                    }
                }
            }
        });
    }
    pub(super) fn cycle_panel(&mut self, ui: &mut Ui) {
        self.range_header(ui);
        let Some(start) = self.view.cycle.span else {
            hint(ui,"Drag across the ruler to mark a passage. Hold Shift for precise time. Use clips to loop a selection.");
            return;
        };
        let span = self.range_fields(ui, start);
        if span != start {
            self.stop(false);
            self.view.cycle.span = Some(span);
        }
        let valid = if self.scope() == 0 {
            span.playable(&self.session.p)
        } else {
            span.frames(&self.session.p)
        };
        if self.scope() == 0 {
            self.save_range_row(ui, span, valid.is_ok());
        } else {
            hint(
                ui,
                "This temporary loop stays in the open group. Return to Song to name a range.",
            );
        }
        if let Err(e) = valid {
            ui.colored_label(egui::Color32::from_rgb(255, 177, 119), e);
        }
    }
}
