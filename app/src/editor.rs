//! Drawing, recording and analysis share the same reusable block library.
use super::ui::*;
use super::*;
use egui::{
    self, pos2, vec2, Align2, Button, Color32, ComboBox, DragValue, FontId, RichText, Sense,
    Slider, Stroke as Line, StrokeKind, Ui,
};
/// Integer frames remain authoritative. Use microseconds only when milliseconds
/// would round-trip to a different frame at this source rate.
pub(super) fn source_time(frame: u64, rate: u32) -> String {
    let rate = u64::from(rate);
    let us = (frame * 1_000_000 + rate / 2) / rate;
    let minutes = us / 60_000_000;
    let seconds = us / 1_000_000 % 60;
    if us.is_multiple_of(1000) {
        format!("{minutes}:{seconds:02}.{:03}", us / 1000 % 1000)
    } else {
        format!("{minutes}:{seconds:02}.{:06}", us % 1_000_000)
    }
}
pub(super) fn parse_time(text: &str, rate: u32) -> Option<f64> {
    let t = text.trim().trim_end_matches('s').trim_end();
    let seconds = if let Some((m, s)) = t.split_once(':') {
        let min = m.parse::<u32>().ok()?;
        let sec = s.parse::<f64>().ok()?;
        if !(0.0..60.).contains(&sec) {
            return None;
        }
        f64::from(min) * 60. + sec
    } else {
        t.parse::<f64>().ok()?
    };
    if !(0.0..=86400.).contains(&seconds) {
        return None;
    }
    Some((seconds * f64::from(rate)).round())
}
pub(super) fn trim_field(
    ui: &mut Ui,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    prefix: &str,
    rate: u32,
    frames: bool,
) -> egui::Response {
    let field = DragValue::new(value).range(range).prefix(prefix);
    if frames {
        ui.add(field.speed(1.))
            .on_hover_text("Original sample frames. Drag to fine-tune or click to type.")
    } else {
        ui.add(
            field
                .speed(f64::from(rate) / 500.)
                .custom_formatter(move |v, _| source_time(v.round().max(0.) as u64, rate))
                .custom_parser(move |s| parse_time(s, rate)),
        )
        .on_hover_text("Drag to trim or enter minutes and seconds, such as 1:02.5 or 62.5.")
    }
}
pub(super) fn bars_field(ui: &mut Ui, value: &mut u64) -> egui::Response {
    ui.add(
        DragValue::new(value)
            .range(1..=32)
            .update_while_editing(false)
            .custom_formatter(|n, _| plural(n as usize, "bar"))
            .custom_parser(|s| s.split_whitespace().next()?.parse().ok()),
    )
}
pub(super) fn select_input(ui: &mut Ui, side: &str, index: &mut usize, channels: usize) {
    ui.label(side);
    ComboBox::from_id_salt(("input-port", side))
        .width(87.)
        .show_index(ui, index, channels, |i| format!("Input {}", i + 1));
}
fn pitch_at(top: u8, canvas: Rect, point: Pos2, row: f32) -> u8 {
    top.saturating_sub(((point.y - canvas.top()) / row).max(0.) as u8)
}
fn overlaps(notes: &[Note]) -> bool {
    let mut sorted = notes
        .iter()
        .map(|n| (n.key, n.at, n.at + n.len))
        .collect::<Vec<_>>();
    sorted.sort_unstable();
    sorted
        .windows(2)
        .any(|p| p[0].0 == p[1].0 && p[0].2 > p[1].1)
}
fn paint_cell(g: &mut Gesture, key: u8, tick: u64, step: u64, duration: u64) {
    let length = g.block.length;
    let Some(notes) = g.block.notes_mut() else {
        return;
    };
    let erase = matches!(g.mode, Stroke::Erase);
    let (last, a) = g.old.unwrap_or((key, tick));
    let count = (tick.abs_diff(a) / step).clamp(1, 1024);
    for j in 1..=count {
        let f = j as f64 / count as f64;
        let pitch = (last as f64 + (key as f64 - last as f64) * f).round() as u8;
        let at = if tick >= a {
            a + j * (tick - a) / count
        } else {
            a - j * (a - tick) / count
        };
        if at >= length {
            continue;
        }
        if erase {
            notes.retain(|n| n.key != pitch || n.at > at || n.at + n.len <= at)
        } else if !notes
            .iter()
            .any(|n| n.key == pitch && at >= n.at && at < n.at + n.len)
        {
            let until = notes
                .iter()
                .filter(|n| n.key == pitch && n.at > at)
                .map(|n| n.at)
                .min()
                .unwrap_or(length);
            notes.push(Note::new(pitch, at, duration.min(until - at).max(1)));
        }
    }
    g.old = Some((key, tick));
}
impl Gesture {
    fn is_right_click(&self) -> bool {
        matches!(self.mode, Stroke::Erase) && !self.dragged
    }
}
impl Studio {
    fn record_button(&mut self, ui: &mut Ui) {
        let ok = self
            .endpoint
            .as_ref()
            .is_some_and(|info| info.check_route(info, self.input_route).is_ok());
        let b = ui.add_enabled(
            ok && !self.active(),
            Button::new(RichText::new("Start recording").strong().color(BASE))
                .fill(CORAL)
                .min_size(vec2(0., 30.)),
        );
        self.mark("record-confirm", b.rect);
        if b.clicked() {
            self.record()
        }
    }
    pub(super) fn inspect_devices(&mut self, ui: &mut Ui) {
        let check = ui.add_enabled(!self.active(), Button::new("Check devices"));
        self.mark("check-devices", check.rect);
        if check
            .on_hover_text("Check the chosen devices and channel counts without recording.")
            .clicked()
        {
            self.inspect_pair();
        }
        let choose = ui.add_enabled(!self.active(), Button::new("Choose devices"));
        self.mark("choose-devices", choose.rect);
        if choose
            .on_hover_text("Choose an input and output for this window. No sound or recording.")
            .clicked()
        {
            self.choose_equipment(true);
        }
    }
    fn microphone(&mut self, ui: &mut Ui) {
        if self.timing.open && self.timing_screen() {
            self.timing_panel(ui);
            return;
        }
        let old_route = self.input_route;
        use capture::InputRoute as Route;
        if self.punch.is_some() && self.scope() != 0 {
            self.punch = None;
        }
        if self.punch.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Record a part");
                if self.scope() == 0 {
                    ui.separator();
                    let b = ui.button("Punch / repeat").on_hover_text(
                        "Choose the passage to record on new tracks. Loop for several takes.",
                    );
                    self.mark("punch-mode", b.rect);
                    if b.clicked() {
                        self.start_punch(None);
                    }
                    let test = ui.add_enabled(!self.active(), Button::new("Check timing"));
                    self.mark("timing-setup", test.rect);
                    if test
                        .on_hover_text("Measure a wired line return. Setup alone opens no stream.")
                        .clicked()
                    {
                        self.open_timing();
                    }
                }
            });
            hint(
                ui,
                "Use headphones. The microphone stays off until you start recording.",
            );
        }
        if self.punch.is_some() {
            self.punch_setup(ui);
        }
        ui.add_space(5.);
        ui.horizontal_wrapped(|ui| {
            self.inspect_devices(ui);
            if let Some(setup) = self.punch {
                if let Ok(plan) = setup.validate(self) {
                    let preview = ui
                        .add_enabled(!self.active(), Button::new("Hear guide"))
                        .on_hover_text("Play the lead-in and all passes with the mic off.");
                    self.mark("punch-preview", preview.rect);
                    if preview.clicked() && !self.silent {
                        let res = self
                            .listen
                            .path()
                            .preview_passes(&self.session, plan.request());
                        self.start_audio(res, Transport::Preview);
                    }
                    self.record_button(ui);
                    if self.endpoint.is_none() {
                        hint(ui, "Check devices to enable recording.")
                    }
                }
                return;
            }
            bars_field(ui, &mut self.bars);
            let at = self.view.at + self.view.cursor;
            match device::record_range(&self.session.p, at, self.bars) {
                Ok((_, n)) => {
                    hint(
                        ui,
                        format!(
                            "Four beats in  /  {:.1} s at {}",
                            n as f64 / RATE as f64,
                            bars(at)
                        ),
                    );
                    self.record_button(ui);
                }
                Err(e) => {
                    ui.colored_label(CORAL, e);
                }
            }
        });
        if let Some(info) = self.endpoint.clone() {
            ui.add_space(4.);
            hint(
                ui,
                format!(
                    "Input   {}   ·   {} Hz   ·   {}",
                    info.input,
                    info.input_rate,
                    plural(info.input_channels, "channel")
                ),
            );
            hint(
                ui,
                format!("Output   {}   ·   {} Hz", info.output, info.output_rate),
            );
            if info.input_channels > 1 {
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Record");
                    for (id, label, enabled, mode) in [
                        (
                            "input-mix",
                            "Mono mix",
                            self.input_route == Route::Mix,
                            Route::Mix,
                        ),
                        (
                            "input-one",
                            "One input",
                            matches!(self.input_route, Route::Mono(_)),
                            Route::Mono(0),
                        ),
                        (
                            "input-stereo",
                            "Stereo pair",
                            matches!(self.input_route, Route::Stereo(..)),
                            Route::Stereo(0, 1),
                        ),
                    ] {
                        let r = pill(ui, label, enabled, MINT);
                        self.mark(id, r.rect);
                        if r.clicked() && !enabled {
                            self.input_route = mode
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| match self.input_route {
                    Route::Mix => hint(
                        ui,
                        "Average all inputs into one channel. Choose one input to isolate a voice.",
                    ),
                    Route::Mono(mut pick) => {
                        select_input(ui, "Mono", &mut pick, info.input_channels);
                        self.input_route = Route::Mono(pick);
                        hint(ui, "Only this input is kept.");
                    }
                    Route::Stereo(mut left, mut right) => {
                        let before = (left, right);
                        select_input(ui, "L", &mut left, info.input_channels);
                        select_input(ui, "R", &mut right, info.input_channels);
                        if left == right {
                            (left, right) = (before.1, before.0)
                        }
                        let swap = ui.button("Swap L/R");
                        self.mark("input-swap", swap.rect);
                        if swap.clicked() {
                            std::mem::swap(&mut left, &mut right)
                        }
                        self.input_route = Route::Stereo(left, right);
                        hint(ui, "Keep two separate channels.");
                    }
                });
            } else if info.input_channels == 1 {
                hint(ui, "One channel available. The take will be mono.");
            } else {
                ui.colored_label(
                    CORAL,
                    "No input channels available. Check Windows audio settings.",
                );
            }
        }
        if old_route != self.input_route {
            self.changed_io();
        }
        if self.punch.is_none() && !self.timing.open {
            if let Some(frames) = self.measured_delay() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        MINT,
                        format!("Measured delay   {:.3} ms", frames as f64 / 48.),
                    );
                    hint(
                        ui,
                        "Disconnect the return before recording. Apply after the take.",
                    );
                });
            }
        }
    }
    fn sounds(&mut self, ui: &mut Ui) {
        let name = looproom_instruments::preset(&self.sound)
            .map_or(crate::instrument::name(&self.sound), |v| v.name);
        let picker = ComboBox::from_id_salt("instrument")
            .width(160.)
            .selected_text(name)
            .show_ui(ui, |ui| {
                if !self.session.p.sampled.is_empty() {
                    overline(ui, "IN THIS PROJECT");
                    let keys = self.session.p.sampled.keys().cloned().collect::<Vec<_>>();
                    for id in keys {
                        let item = ui.selectable_value(
                            &mut self.sound,
                            id.clone(),
                            crate::instrument::name(&id),
                        );
                        self.mark(format!("sound-{id}"), item.rect);
                    }
                    ui.separator();
                }
                let mut last = None;
                for preset in &looproom_instruments::PRESETS {
                    if last != Some(preset.family) {
                        overline(ui, format!("{:?}", preset.family).to_uppercase());
                        last = Some(preset.family);
                    }
                    let item =
                        ui.selectable_value(&mut self.sound, preset.id.to_string(), preset.name);
                    self.mark(format!("sound-{}", preset.id), item.rect);
                }
                self.mark("instrument-list", ui.clip_rect().intersect(ui.min_rect()));
            });
        self.mark("instrument-picker", picker.response.rect);
        if ui.button("Hear demo").clicked() {
            let demo = self.session.p.sampled.get(&self.sound).map_or_else(
                || capture::audition_block(&self.sound),
                |s| Ok(s.demo(&self.sound)),
            );
            match demo {
                Ok(b) => self.preview(b, None),
                Err(e) => self.warn(e),
            }
        }
        let loaded = ui.button("Load instrument…");
        self.mark("load-samples", loaded.rect);
        if loaded
            .on_hover_text(
                "Select WAVs like Piano 48.wav and Piano 60.wav. The number is the MIDI key.",
            )
            .clicked()
        {
            self.pick_instrument()
        }
    }
    pub(super) fn create(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("creation")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let Some(mut block) = self.session.p.blocks.get(&self.focus).cloned() else {
                    ui.add_space(4.);
                    if self.punch.is_none() && !self.timing.open {
                        ui.heading("Create a block");
                        hint(
                            ui,
                            "Sing one part at a time, draw a pattern or bring your own recording.",
                        );
                        ui.add_space(10.);
                    }
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.microphone(ui);
                    });
                    if self.punch.is_some() || self.timing.open {
                        return;
                    }
                    ui.add_space(5.);
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading("Draw notes");
                        hint(ui, "Try an instrument before starting a blank pattern.");
                        ui.horizontal_wrapped(|ui| {
                            self.sounds(ui);
                            if primary(ui, "Draw a pattern", MINT).clicked() {
                                self.new_pattern()
                            }
                            let b = primary(ui, "Draw a beat", LILAC);
                            self.mark("create-beat", b.rect);
                            if b.on_hover_text("Draw drum hits together on a step grid")
                                .clicked()
                            {
                                self.new_beat();
                            }
                        });
                    });
                    ui.add_space(5.);
                    card().show(ui,|ui|{
     ui.set_min_width(ui.available_width());
     ui.heading("Use an audio file");
     hint(ui,"Import WAV, MP3, FLAC, AIFF, Ogg Vorbis or M4A. Keep the take or extract notes.");
     if ui.button("Choose audio files").clicked(){self.pick_audio()}
    });
                    return;
                };
                if matches!(block.kind, Kind::Group { .. }) {
                    if let Ok(kit) = crate::beats::Grid::read(&self.session.p, block.id) {
                        self.beat_editor(ui, block, kit);
                        return;
                    }
                }
                let linked = self.session.p.uses(block.id);
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Arrange")
                        .on_hover_text("Return to the timeline with this block in the library")
                        .clicked()
                    {
                        self.page = Page::Arrange
                    }
                    changed |= ui
                        .add(egui::TextEdit::singleline(&mut block.name).desired_width(155.))
                        .changed();
                    ui.colored_label(if linked > 1 { GOLD } else { MUTED }, usage_label(linked));
                    if ui.button("Hear block").clicked() {
                        self.preview(block.clone(), None)
                    }
                    let b = primary(ui, "Place at cursor", MINT);
                    self.mark("put", b.rect);
                    if b.clicked() {
                        self.add_at_cursor()
                    }
                    if let Kind::Notes {playing,..}=&block.kind { self.performance_button(ui,playing_ui::Target::Pattern(block.id),!playing.empty()); }
                });
                if linked == 0 && block.is_audio() && !changed {
                    self.cue_row(ui, &block)
                }
                ui.separator();
                match block.kind.clone() {
                    Kind::Notes { preset, .. } => {
                        ui.horizontal_wrapped(|ui| {
                            self.sounds(ui);
                            if ui.button("Try melody").clicked() {
                                let mut audition = block.clone();
                                if let Kind::Notes { preset, .. } = &mut audition.kind {
                                    preset.clone_from(&self.sound)
                                }
                                self.preview(audition, None)
                            }
                            let apply =
                                ui.add_enabled(self.sound != preset, Button::new("Apply sound"));
                            self.mark("apply-sound", apply.rect);
                            if apply.clicked() {
                                if let Kind::Notes { preset, .. } = &mut block.kind {
                                    preset.clone_from(&self.sound);
                                    changed = true
                                }
                            }
                            let name = looproom_instruments::preset(&preset)
                                .map_or(crate::instrument::name(&preset), |v| v.name);
                            hint(ui, format!("Using {name}"));
                            if let Kind::Notes { strum_ms, .. } = &mut block.kind {
                                let strum = ui.add(DragValue::new(strum_ms).range(-120..=120).prefix("Strum ").suffix(" ms"));
                                self.mark("chord-strum",strum.rect);
                                changed |= strum.changed();
                                strum.on_hover_text("Spread simultaneous chord notes low to high. Use a negative time for an upstroke. Zero plays together.");
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let min = block
                                .notes_ref()
                                .iter()
                                .map(|n| n.at + n.len)
                                .max()
                                .unwrap_or(1)
                                .max(1);
                            let mut len = block.length as f64 / BAR as f64;
                            if ui
                                .add(
                                    DragValue::new(&mut len)
                                        .speed(0.25)
                                        .range(min as f64 / BAR as f64..=60_000.)
                                        .suffix(" bars"),
                                )
                                .changed()
                            {
                                block.length = ((len * BAR as f64).round() as u64).max(min);
                                changed = true;
                            }
                            hint(ui, "Grid");
                            choose_step(ui, "draw-grid", &mut self.grid.step, false);
                            hint(ui, "Length");
                            let labels = [
                                (120, "1/32 note"),
                                (160, "1/16 triplet"),
                                (240, "1/16 note"),
                                (320, "1/8 triplet"),
                                (360, "Dotted 1/16"),
                                (480, "1/8 note"),
                                (640, "1/4 triplet"),
                                (720, "Dotted 1/8"),
                                (960, "1/4 note"),
                                (1440, "Dotted 1/4"),
                                (1920, "1/2 note"),
                                (3840, "Whole note"),
                            ];
                            self.grid.duration = self.grid.duration.clamp(1, block.length);
                            let shown = labels
                                .iter()
                                .find(|(n, _)| *n == self.grid.duration)
                                .map(|v| v.1.to_owned())
                                .unwrap_or_else(|| {
                                    format!("{:.3} beats", self.grid.duration as f64 / PPQ as f64)
                                });
                            let duration = ComboBox::from_id_salt("note-duration")
                                .selected_text(shown)
                                .width(104.)
                                .show_ui(ui, |ui| {
                                    for (ticks, label) in labels {
                                        if ticks <= block.length {
                                            ui.selectable_value(
                                                &mut self.grid.duration,
                                                ticks,
                                                label,
                                            );
                                        }
                                    }
                                    ui.separator();
                                    ui.label("Custom length");
                                    ui.add(
                                        DragValue::new(&mut self.grid.duration)
                                            .range(1..=block.length)
                                            .speed(1.)
                                            .suffix(" ticks"),
                                    );
                                });
                            self.mark("duration", duration.response.rect);
                            duration.response.on_hover_text(
                                "Length of new notes. Use the wheel on a note to resize it.",
                            );
                            if ui.button("−").clicked() {
                                self.grid.zoom = (self.grid.zoom / 1.3).max(0.15)
                            }
                            if ui.button("+").clicked() {
                                self.grid.zoom = (self.grid.zoom * 1.3).min(8.)
                            }
                            if ui.button("Lower").clicked() {
                                self.grid.top = self.grid.top.saturating_sub(12).max(16)
                            }
                            if ui.button("Higher").clicked() {
                                self.grid.top = self.grid.top.saturating_add(12).min(127)
                            }
                        });
                        changed |= self.piano(ui, &mut block);
                        changed |= self.note_controls(ui, &mut block);
                        self.harmony(ui, &block);
                    }
                    Kind::Audio { .. } => {
                        changed |= self.audio_editor(ui, &mut block);
                    }
                    Kind::Group { .. } => {
                        ui.heading("Shared arrangement");
                        if primary(ui, "Open group", LILAC).clicked() {
                            self.edit(block.id)
                        }
                    }
                }
                if changed {
                    self.apply(Command::Edit(block));
                }
            });
    }

    fn audio_editor(&mut self, ui: &mut Ui, block: &mut Block) -> bool {
        let changed = self.edit_wave(ui, block);
        ui.add_space(9.);
        card().show(ui,|ui|{
      ui.set_min_width(ui.available_width());
      let compact=ui.ctx().screen_rect().height()<710.;
      if !compact{ui.heading("Hum to notes");}
      let dual=matches!(&block.kind,Kind::Audio{source,channels,..} if self.session.p.media[source].channels==2 && channels.layout.input().is_none());
      let instructions=if dual{"Extract the trimmed audio at original speed, including channel edits. Solo a side to isolate its melody."}
      else{"Extract the trimmed part at original speed, including edits. The source remains in Blocks."};
      if !compact {hint(ui,instructions);}
      ui.horizontal_wrapped(|ui|{
       if compact{ui.heading("Hum to notes").on_hover_text(instructions);}
       self.sounds(ui);
       ui.checkbox(&mut self.grid.snap_pitch,"Snap");
       if self.grid.snap_pitch{choose_step(ui,"extract-grid",&mut self.grid.step,false)}
       let extract=primary(ui,"Extract notes",MINT);
       self.mark("extract",extract.rect);
       if extract.on_hover_text(instructions).clicked(){self.extract()}
      });
     });
        changed
    }
    fn piano(&mut self, ui: &mut Ui, block: &mut Block) -> bool {
        let mut changed = false;
        let h = (ui.ctx().screen_rect().height() - 449.).clamp(210., 460.);
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        let canvas = Rect::from_min_max(r.min + vec2(44., 21.), r.max);
        self.mark("piano", canvas);
        let painter = ui.painter_at(r);
        let step = self.grid.step;
        let top = self.grid.top;
        let row = canvas.height() / 17.;
        let width = canvas.width() * self.grid.zoom / BAR as f32;
        let span = (canvas.width() / width) as u64;
        let limit = block.length.saturating_sub(span);
        let first = self.grid.first.min(limit);
        self.grid.first = first;
        let x = |at: u64| canvas.left() + (at as f64 - first as f64) as f32 * width;
        let raw = |pos: Pos2| first + ((pos.x - canvas.left()).max(0.) / width).round() as u64;
        let bound = block.length;
        let snapped = |tick: u64| ((tick + step / 2) / step * step).min(bound);
        let y = |key: u8| canvas.top() + (top as f32 - key as f32) * row;
        let rect = |n: &Note| {
            Rect::from_min_max(
                pos2(x(n.at) + 1., y(n.key) + 1.),
                pos2(
                    (x(n.at + n.len) - 1.).max(x(n.at) + 4.),
                    y(n.key) + row - 1.,
                ),
            )
        };
        painter.rect_filled(r, 4., PANEL);
        for i in 0..17 {
            let key = top.saturating_sub(i);
            let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
            let m = Rect::from_min_size(
                pos2(canvas.left(), y(key)),
                vec2(canvas.width(), row - 0.75),
            );
            painter.rect_filled(
                m,
                0.,
                if black {
                    Color32::from_rgb(20, 26, 34)
                } else {
                    ROW
                },
            );
            painter.text(
                pos2(r.left() + 8., y(key) + row * 0.5),
                Align2::LEFT_CENTER,
                note_name(key),
                FontId::monospace(11.),
                if key % 12 == 0 {
                    MINT
                } else if black {
                    MUTED
                } else {
                    TEXT
                },
            );
        }
        let art = painter.with_clip_rect(canvas);
        for at in
            (first / step * step..=(first + span + step).min(block.length)).step_by(step as usize)
        {
            let xx = x(at);
            let beat = at % PPQ == 0;
            art.vline(
                xx,
                canvas.y_range(),
                Line::new(
                    if beat { 1.5_f32 } else { 0.75_f32 },
                    if beat { EDGE } else { TILE },
                ),
            );
            if beat && xx >= canvas.left() && (width * PPQ as f32 > 42. || at % BAR == 0) {
                painter.text(
                    pos2(xx + 4., r.top() + 3.),
                    Align2::LEFT_TOP,
                    format!("{}.{}", at / BAR + 1, at % BAR / PPQ + 1),
                    FontId::monospace(11.),
                    MUTED,
                );
            }
        }
        if x(block.length) < canvas.right() {
            art.rect_filled(
                Rect::from_min_max(pos2(x(block.length), canvas.top()), canvas.max),
                0.,
                BASE,
            );
        }
        let visible = canvas.intersect(ui.clip_rect());
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| visible.contains(*p));
        let note_at = |notes: &[Note], pos: Pos2| {
            notes.iter().enumerate().rev().find_map(|(index, n)| {
                let r = rect(n);
                r.contains(pos).then_some((index, r))
            })
        };
        let hit = pointer.and_then(|point| note_at(block.notes_ref(), point));
        if self.silent {
            for (index, n) in block.notes_ref().iter().enumerate() {
                let rn = rect(n);
                if rn.intersects(canvas) {
                    self.mark(format!("note-{index}"), rn.intersect(canvas));
                }
            }
        }
        if response.hovered() {
            // A hover hint must not cover the next press or a moving note.
            if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released())
                && self.grid.gesture.is_none()
            {
                if let (Some((index, _)), Kind::Notes { playing, .. }) = (hit, &block.kind) {
                    response
                        .clone()
                        .on_hover_text_at_pointer(playing_ui::note_description(
                            &block.notes_ref()[index],
                            *playing,
                        ));
                }
            }
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0. {
                ui.input_mut(|i| {
                    i.smooth_scroll_delta.y = 0.;
                    i.raw_scroll_delta.y = 0.
                });
                let adjust = |old: u64, max: u64| {
                    let new = if wheel > 0. {
                        old.saturating_add(step)
                    } else {
                        old.saturating_sub(step).max(step)
                    };
                    new.min(max).max(1)
                };
                if let Some((index, _)) = hit {
                    let n = &block.notes_ref()[index];
                    let max = block
                        .notes_ref()
                        .iter()
                        .filter(|m| m.key == n.key && m.at > n.at)
                        .map(|m| m.at)
                        .min()
                        .unwrap_or(block.length)
                        - n.at;
                    let len = adjust(n.len, max);
                    changed = n.len != len;
                    block.notes_mut().unwrap()[index].len = len;
                    self.grid.selected = Some(index);
                    if !changed {
                        self.tell("Note ends at the pattern boundary or the next note.")
                    }
                } else {
                    self.grid.duration = adjust(self.grid.duration, block.length)
                }
            }
        }
        let erase = self
            .grid
            .gesture
            .as_ref()
            .is_some_and(|g| matches!(g.mode, Stroke::Erase));
        // Press, motion and release may arrive before one repaint. A released
        // button has no press_origin in egui, so read both event positions.
        // Hover still uses the live pointer even if it moved after release.
        let (press, up, held, secondary) = ui.input(|i| {
            let secondary = erase || (self.grid.gesture.is_none() && i.pointer.secondary_pressed());
            let button = if secondary {
                egui::PointerButton::Secondary
            } else {
                egui::PointerButton::Primary
            };
            let position = |down| {
                i.events.iter().find_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button: b,
                        pressed,
                        ..
                    } if *b == button && *pressed == down => Some(*pos),
                    _ => None,
                })
            };
            (
                position(true),
                position(false),
                i.pointer.button_down(button),
                secondary,
            )
        });
        let release = up.is_some();
        let current = up.or(pointer).filter(|p| visible.contains(*p));
        let distance = ui.ctx().options(|o| o.input_options.max_click_dist);
        if let Some(origin) = press.filter(|p| {
            ui.is_enabled()
                && self.grid.gesture.is_none()
                && response.contains_pointer()
                && visible.contains(*p)
                && ui.ctx().layer_id_at(*p).is_some_and(|layer| {
                    layer == ui.layer_id() || layer.order == egui::Order::Tooltip
                })
        }) {
            let tick = raw(origin);
            let at = tick / step * step;
            if at < block.length {
                let mode = if secondary {
                    Stroke::Erase
                } else if let Some((i, rr)) = note_at(block.notes_ref(), origin) {
                    self.grid.selected = Some(i);
                    let margin = 4f32.min(rr.width() * 0.22);
                    if origin.x < rr.left() + margin {
                        Stroke::Left(i)
                    } else if origin.x > rr.right() - margin {
                        Stroke::Right(i)
                    } else {
                        Stroke::Move(i, tick.saturating_sub(block.notes_ref()[i].at))
                    }
                } else {
                    self.grid.selected = None;
                    Stroke::Draw
                };
                let mut g = Gesture {
                    mode,
                    origin,
                    dragged: false,
                    block: block.clone(),
                    old: None,
                };
                if matches!(mode, Stroke::Draw | Stroke::Erase) {
                    paint_cell(
                        &mut g,
                        pitch_at(top, canvas, origin, row),
                        if secondary { tick } else { at },
                        step,
                        self.grid.duration,
                    );
                }
                self.grid.gesture = Some(g);
            }
        }
        if let Some(pos) = current.filter(|_| {
            ui.is_enabled() && (response.contains_pointer() || self.grid.gesture.is_some())
        }) {
            let tick = raw(pos);
            let at = tick / step * step;
            let key = pitch_at(top, canvas, pos, row);
            if let Some(g) = self.grid.gesture.as_mut().filter(|_| held || release) {
                let length = g.block.length;
                // egui also starts a drag on a stationary long press. Hold
                // preserves the performed timing and cannot count as erasing.
                let threshold = if matches!(g.mode, Stroke::Erase) {
                    4.
                } else {
                    distance
                };
                g.dragged |= g.origin.distance(pos) > threshold;
                match g.mode {
                    Stroke::Draw => paint_cell(g, key, at, step, self.grid.duration),
                    Stroke::Erase => {
                        paint_cell(g, key, tick, step, self.grid.duration);
                    }
                    Stroke::Move(i, delta) => {
                        let n = &mut g.block.notes_mut().unwrap()[i];
                        if g.dragged {
                            // Correcting pitch must not quantize an off-grid performance.
                            // Allow a little hand movement, bounded by the visible grid.
                            let start = block.notes_ref()[i].at;
                            let moved = tick.saturating_sub(delta);
                            let tolerance = 3.0_f32.min(step as f32 * width * 0.25);
                            n.at = if moved.abs_diff(start) as f32 * width <= tolerance {
                                start
                            } else {
                                snapped(moved).min(length - n.len)
                            };
                            n.key = key;
                        }
                    }
                    Stroke::Left(_) | Stroke::Right(_) if !g.dragged => {}
                    Stroke::Left(i) => {
                        let n = &mut g.block.notes_mut().unwrap()[i];
                        let end = n.at + n.len;
                        n.at = snapped(tick).min(end - 1);
                        n.len = end - n.at;
                    }
                    Stroke::Right(i) => {
                        let n = &mut g.block.notes_mut().unwrap()[i];
                        n.len = snapped(tick).saturating_sub(n.at).max(1).min(length - n.at)
                    }
                }
            } else if hit.is_none() && at < block.length {
                let ghost = Note::new(key, at, self.grid.duration.min(block.length - at));
                art.rect_stroke(
                    rect(&ghost),
                    3.,
                    Line::new(1.0_f32, MINT),
                    StrokeKind::Inside,
                );
            }
            if let Some((_, r)) = hit {
                ui.ctx().set_cursor_icon(
                    if (pos.x - r.left()).abs() < 4. || (pos.x - r.right()).abs() < 4. {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::Grab
                    },
                )
            }
        }
        if release {
            if let Some(g) = self.grid.gesture.take() {
                if g.is_right_click() {
                    if let Some((i, _)) = note_at(block.notes_ref(), g.origin) {
                        self.grid.selected = Some(i);
                        self.open_performance(
                            ui,
                            playing_ui::Target::Note(block.id, block.notes_ref()[i].id),
                        );
                    }
                } else if g.block.notes_ref() != block.notes_ref() {
                    if overlaps(g.block.notes_ref()) && !overlaps(block.notes_ref()) {
                        self.warn("That edit overlaps another note of the same pitch. The previous notes are unchanged.")
                    } else {
                        match g.mode {
                            // Drawing appends in stroke order, even when dragging left.
                            Stroke::Draw => {
                                self.grid.selected = g.block.notes_ref().len().checked_sub(1)
                            }
                            Stroke::Erase => self.grid.selected = None,
                            _ => {}
                        }
                        *block = g.block;
                        changed = true
                    }
                }
            }
        }
        let displayed = self
            .grid
            .gesture
            .as_ref()
            .filter(|g| !g.is_right_click())
            .map_or(block.notes_ref(), |g| g.block.notes_ref());
        for (i, n) in displayed.iter().enumerate() {
            let shape = rect(n);
            if !shape.intersects(canvas) {
                continue;
            }
            let selected = self.grid.selected == Some(i);
            art.rect_filled(
                shape,
                3.,
                if selected {
                    GOLD
                } else {
                    MINT.gamma_multiply(0.55 + 0.45 * n.velocity)
                },
            );
            if shape.width() > 36. && row >= 13. {
                art.text(
                    shape.left_center() + vec2(5., 0.),
                    Align2::LEFT_CENTER,
                    note_name(n.key),
                    FontId::monospace(10.),
                    BASE,
                );
            }
            if !n.playing.empty() {
                if self.silent {
                    self.hits
                        .insert(format!("note-touch-{i}"), shape.intersect(canvas));
                }
                let corner = shape.right_top() + vec2(-8., 5.);
                art.circle_filled(corner, 4., BASE);
                art.circle_filled(corner, 2.5, LILAC);
            }
            if shape.width() > 17. {
                art.vline(
                    shape.right() - 3.,
                    (shape.top() + 3.)..=(shape.bottom() - 3.),
                    Line::new(1.0_f32, BASE),
                );
            }
        }
        if limit > 0 {
            ui.horizontal(|ui| {
                hint(ui, format!("From {}", bars(first)));
                ui.spacing_mut().slider_width = (ui.available_width() - 30.).max(60.);
                ui.add(
                    Slider::new(&mut self.grid.first, 0..=limit)
                        .step_by(step as f64)
                        .show_value(false),
                );
            });
        }
        changed
    }

    fn note_controls(&mut self, ui: &mut Ui, block: &mut Block) -> bool {
        let mut changed = false;
        let length = block.length;
        if let Some(i) = self.grid.selected.filter(|i| *i < block.notes_ref().len()) {
            let mut delete = false;
            let block_id = block.id;
            let n = &mut block.notes_mut().unwrap()[i];
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GOLD, note_name(n.key));
                let mut edit = |name: &str, field: DragValue<'_>| {
                    let response = ui.add(field);
                    self.mark(name, response.rect);
                    changed |= response.changed();
                };
                edit(
                    "note-key",
                    DragValue::new(&mut n.key).range(0..=127).prefix("Key "),
                );
                edit(
                    "note-at",
                    DragValue::new(&mut n.at)
                        .range(0..=length - n.len)
                        .prefix("Start "),
                );
                edit(
                    "note-length",
                    DragValue::new(&mut n.len)
                        .range(1..=length - n.at)
                        .prefix("Length "),
                );
                edit(
                    "note-velocity",
                    DragValue::new(&mut n.velocity)
                        .range(0.0..=1.)
                        .speed(0.01)
                        .prefix("Velocity "),
                );
                self.performance_button(
                    ui,
                    playing_ui::Target::Note(block_id, n.id),
                    !n.playing.empty(),
                );
                if ui.button("Delete note").clicked() {
                    delete = true
                }
                if let Some([from, to, confidence]) = n.performance {
                    hint(
                        ui,
                        format!(
                            "Sung {from:.2}–{to:.2} s  ·  {:.0}% pitch confidence",
                            confidence * 100.
                        ),
                    )
                }
            });
            if delete {
                block.notes_mut().unwrap().remove(i);
                self.grid.selected = None;
                changed = true
            }
        } else {
            hint(ui,"Drag to paint or move  ·  Edge or wheel to resize  ·  Right-click for Performance  ·  Right-drag to erase")
        }
        ui.horizontal_wrapped(|ui|{
   ui.add(Slider::new(&mut self.grid.strength,0.0..=1.).text("Strength").fixed_decimals(2));
   if ui.button("Quantize").on_hover_text("Move starts toward the current grid without discarding the original performance").clicked(){
    let mut candidate=block.clone();
    let step=self.grid.step;
    for n in candidate.notes_mut().unwrap(){
     let rounded=(n.at+step/2)/step*step;
     n.at=(n.at as f64+(rounded as f64-n.at as f64)*self.grid.strength as f64).round()as u64;
     n.at=n.at.min(length-n.len)
    }
    if overlaps(candidate.notes_ref()){self.warn("Quantizing would overlap notes. Reduce strength or shorten them first.")}
    else if candidate.notes_ref()!=block.notes_ref(){*block=candidate;changed=true}
   }
   if block.notes_ref().iter().any(|n|n.performance.is_some())&&ui.button("Restore sung timing").clicked(){
    let start=self.view.cursor+self.view.at;
    let frame=self.session.p.frame(start);
    let tick=|s:f32|self.session.p.tick(frame+(s*RATE as f32).round()as u64).saturating_sub(start);
    let mut new_len=length;
    for n in block.notes_mut().unwrap(){
     if let Some([a,b,_])=n.performance{n.at=tick(a);n.len=tick(b).saturating_sub(n.at).max(1);new_len=new_len.max(n.at+n.len)}
    }
    block.length=new_len;changed=true
   }
  });
        changed
    }
    fn harmony(&mut self, ui: &mut Ui, block: &Block) {
        ui.collapsing("Try harmony", |ui| {
            hint(
                ui,
                "Audition a chord with this line. Only Place adds a harmony track.",
            );
            let mut tonic = self.session.p.tonic;
            let mut minor = self.session.p.minor;
            ui.horizontal(|ui| {
                let names = [
                    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
                ];
                ComboBox::from_id_salt("song-key")
                    .selected_text(names[tonic as usize])
                    .show_ui(ui, |ui| {
                        for (i, label) in names.into_iter().enumerate() {
                            ui.selectable_value(&mut tonic, i as u8, label);
                        }
                    });
                ui.selectable_value(&mut minor, false, "Major");
                ui.selectable_value(&mut minor, true, "Minor");
                if tonic != self.session.p.tonic || minor != self.session.p.minor {
                    self.apply(Command::Key { tonic, minor });
                }
            });
            let pitches = block.notes_ref().iter().map(|n| n.key).collect::<Vec<_>>();
            ui.horizontal_wrapped(|ui| {
                for option in looproom_core::suggest_chords(&pitches, tonic, minor) {
                    ui.push_id(&option.name, |ui| {
                        ui.vertical(|ui| {
                            let harmony = Block::notes(
                                format!("{} harmony", option.name),
                                "string-pad",
                                block.length,
                                option
                                    .notes
                                    .map(|key| Note::new(key, 0, block.length))
                                    .into(),
                            );
                            if pill(ui, &option.name, false, LILAC)
                                .on_hover_text("Hear with this melody")
                                .clicked()
                            {
                                self.preview(block.clone(), Some(harmony.clone()))
                            }
                            if ui.small_button("Place").clicked() {
                                let scope = self.scope();
                                let at = self.view.cursor;
                                let r = self.session.transaction(|p| {
                                    let id = p.add(harmony);
                                    let t = p.add_track(scope, "Harmony")?;
                                    p.track_mut(t)?.mix.db = -6.;
                                    p.place(t, id, at)
                                });
                                if let Some(id) = self.result(r) {
                                    self.stop(false);
                                    self.select_clip(id, false);
                                    self.page = Page::Arrange
                                }
                            }
                        });
                    });
                }
            });
        });
    }
}

#[cfg(test)]
mod source_trim_tests {
    use super::*;

    #[test]
    fn typing_a_time_edits_the_intended_frame_and_undo_preserves_the_recording() {
        let mut r = Rig::new(980., 640.);
        let id = r
            .app
            .session
            .p
            .add_audio("Lead line", Asset::mono(vec![0.125; 96000], 48000).unwrap())
            .unwrap();
        let before = r.app.session.p.blocks[&id].clone();
        r.app.edit(id);
        r.frame(vec![]);
        r.await_job().unwrap();
        r.frame(vec![]);
        let set_text = |r: &mut Rig, text: &str| {
            r.press("trim-time").unwrap();
            r.frame(vec![egui::Event::Text(text.into())]);
            for pressed in [true, false] {
                r.frame(vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: Some(egui::Key::Enter),
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            r.frame(vec![]);
        };
        set_text(&mut r, "0:00.250");
        assert!(
            matches!(
                r.app.session.p.blocks[&id].kind,
                Kind::Audio {
                    from: 12000,
                    to: 96000,
                    ..
                }
            ),
            "{:?}",
            r.app.session.p.blocks[&id]
        );
        assert!(r.app.session.undo());
        assert_eq!(r.app.session.p.blocks[&id], before);
        let source = before.source().unwrap();
        assert_eq!(r.app.session.p.media[source].hash().unwrap(), source);
        set_text(&mut r, "1.250");
        assert!(matches!(
            r.app.session.p.blocks[&id].kind,
            Kind::Audio { from: 60000, .. }
        ));
    }
    #[test]
    fn time_entry_round_trips_frames_at_all_source_rates() {
        for rate in [8000, 44100, 48000, 96000, 192000] {
            for sample in [
                0,
                1,
                13,
                16384,
                rate as u64 * 60 - 1,
                rate as u64 * 60 + 1,
                rate as u64 * 7199 + 123,
            ] {
                let value = source_time(sample, rate);
                assert_eq!(
                    parse_time(&value, rate).unwrap() as u64,
                    sample,
                    "{value} at {rate} Hz"
                );
            }
        }
        assert_eq!(source_time(324000, 48000), "0:06.750");
        assert_eq!(parse_time("1:03.5", 48000), Some(3048000.));
        assert_eq!(parse_time("0.25 s", 48000), Some(12000.));
        for invalid in [
            "-1", "1:63", "1:-2", "NaN", "inf", "0:", "a:b", "::", "-1:30",
        ] {
            assert!(parse_time(invalid, 48000).is_none(), "{invalid}");
        }
    }
    use crate::check::Rig;
    #[test]
    fn the_editor_can_find_a_single_loud_sample_and_show_times_or_native_frames() {
        let mut r = Rig::new(980., 640.);
        let mut samples = vec![0f32; 1_048_577];
        samples[1] = -0.9375;
        let dry = r
            .app
            .session
            .p
            .add_audio("Transient", Asset::mono(samples, 44100).unwrap())
            .unwrap();
        let source = r.app.session.p.blocks[&dry].source().unwrap().to_owned();
        r.app.edit(dry);
        r.frame(vec![]);
        r.await_job().unwrap();
        r.frame(vec![]);
        let peak = r.app.peaks.values[&source]
            .bins
            .iter()
            .flatten()
            .map(|x| x.abs())
            .fold(0.0f32, f32::max);
        assert_eq!(
            peak, 0.9375,
            "a single-sample peak was invisible in the editor"
        );
        let before = r.app.session.p.blocks[&dry].clone();
        for id in ["trim-time", "trim-units", "source-peak"] {
            let pos = r.hit(id).unwrap();
            assert!(
                pos.left() >= 0. && pos.right() <= 980. && pos.bottom() < 610.,
                "{id} {pos:?}"
            );
        }
        r.press("trim-units").unwrap();
        r.hit("trim-frames").unwrap();
        assert_eq!(r.app.session.p.blocks[&dry], before);
        r.press("trim-units").unwrap();
        r.hit("trim-time").unwrap();
        assert_eq!(r.app.session.p.blocks[&dry], before);
        assert!(!r.app.session.dirty());
    }
}
