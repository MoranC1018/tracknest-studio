use super::*;

use egui::{
    self, vec2, Align, Align2, Button, Color32 as Col, ComboBox, Context, DragValue, FontId, Frame,
    Key, Layout, Margin, Response, RichText, Stroke, TextStyle, Ui, Vec2, ViewportCommand,
};
pub(super) const BASE: Col = Col::from_rgb(16, 20, 26);
pub(super) const PANEL: Col = Col::from_rgb(23, 29, 37);
pub(super) const ROW: Col = Col::from_rgb(30, 37, 47);
pub(super) const TILE: Col = Col::from_rgb(38, 46, 57);
pub(super) const EDGE: Col = Col::from_rgb(51, 60, 73);
pub(super) const MUTED: Col = Col::from_rgb(159, 175, 194);
pub(super) const TEXT: Col = Col::from_rgb(228, 235, 243);
pub(super) const MINT: Col = Col::from_rgb(113, 228, 192);
pub(super) const CORAL: Col = Col::from_rgb(255, 139, 128);
pub(super) const BLUE: Col = Col::from_rgb(133, 185, 254);
pub(super) const LILAC: Col = Col::from_rgb(191, 160, 249);
pub(super) const GOLD: Col = Col::from_rgb(249, 197, 117);

/// A quick gesture can finish before egui reports a drag. A later hover in
/// the same frame must not replace either of the button coordinates.
pub(super) fn button_position(
    input: &egui::InputState,
    button: egui::PointerButton,
    down: bool,
) -> Option<Pos2> {
    input.events.iter().find_map(|event| match event {
        egui::Event::PointerButton {
            pos,
            button: b,
            pressed,
            ..
        } if *b == button && *pressed == down => Some(*pos),
        _ => None,
    })
}

pub(super) fn on_canvas_layer(ui: &Ui, pos: Pos2) -> bool {
    ui.ctx()
        .layer_id_at(pos)
        .is_some_and(|layer| layer == ui.layer_id() || layer.order == egui::Order::Tooltip)
}

pub(super) fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}
pub(super) fn usage_label(n: usize) -> String {
    match n {
        0 => "In Blocks".into(),
        1 => "Placed once".into(),
        _ => format!("{n} linked uses"),
    }
}
pub(super) fn tint(b: &Block) -> Col {
    match &b.kind {
        Kind::Audio { .. } => CORAL,
        Kind::Group { .. } => LILAC,
        Kind::Notes { .. } => [MINT, BLUE, GOLD][b.id as usize % 3],
    }
}
pub(super) fn card() -> Frame {
    Frame::new()
        .fill(PANEL)
        .corner_radius(7)
        .inner_margin(12)
        .stroke(Stroke::new(1.0_f32, EDGE))
}
pub(super) fn overline(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).strong().size(11.).color(MUTED));
}
pub(super) fn hint(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).size(12.5).color(MUTED));
}
pub(super) fn primary(ui: &mut Ui, label: &str, color: Col) -> Response {
    ui.add(
        Button::new(RichText::new(label).strong().color(BASE))
            .fill(color)
            .stroke(Stroke::NONE)
            .min_size(vec2(0., 30.)),
    )
}
pub(super) fn pill(ui: &mut Ui, name: &str, on: bool, color: Col) -> Response {
    ui.add(
        Button::new(
            RichText::new(name)
                .color(if on { BASE } else { TEXT })
                .strong(),
        )
        .fill(if on { color } else { TILE })
        .stroke(Stroke::NONE),
    )
}
pub(super) fn bars(t: u64) -> String {
    format!("{:03}.{}.{:03}", t / BAR + 1, t % BAR / PPQ + 1, t % PPQ)
}
pub(super) fn time(frame: u64) -> String {
    let ms = frame * 1000 / RATE as u64;
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
pub(super) fn note_name(key: u8) -> String {
    format!(
        "{}{}",
        ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][key as usize % 12],
        key as i16 / 12 - 1
    )
}
pub(super) fn choose_step(ui: &mut Ui, id: &str, value: &mut u64, off: bool) {
    let options = [
        (BAR, "Bar"),
        (PPQ, "1/4"),
        (480, "1/8"),
        (320, "1/8 T"),
        (240, "1/16"),
        (120, "1/32"),
        (60, "1/64"),
        (1, "Off"),
    ];
    let label = options
        .iter()
        .find(|v| v.0 == *value)
        .map_or("Custom", |v| v.1);
    ComboBox::from_id_salt(id)
        .width(69.)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (ticks, text) in options {
                if off || ticks != 1 {
                    ui.selectable_value(value, ticks, text);
                }
            }
        });
}
pub fn theme(ctx: &Context) {
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    let v = &mut s.visuals;
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.faint_bg_color = ROW;
    v.extreme_bg_color = BASE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Col::from_rgb(42, 101, 90);
    v.selection.stroke = Stroke::new(1.0_f32, MINT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    for (state, bg, fg) in [
        (&mut v.widgets.inactive, TILE, TEXT),
        (
            &mut v.widgets.hovered,
            Col::from_rgb(53, 68, 83),
            Col::WHITE,
        ),
        (&mut v.widgets.active, Col::from_rgb(40, 90, 81), MINT),
        (&mut v.widgets.open, EDGE, MINT),
    ] {
        state.bg_fill = bg;
        state.weak_bg_fill = bg;
        state.fg_stroke = Stroke::new(1.5_f32, fg);
        state.bg_stroke = Stroke::NONE;
        state.corner_radius = 5.into();
    }
    s.spacing.button_padding = vec2(10., 5.);
    s.spacing.item_spacing = vec2(7., 7.);
    s.spacing.interact_size = vec2(30., 26.);
    s.spacing.slider_width = 100.;
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Heading, FontId::proportional(21.));
    s.text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.));
    ctx.set_style(s)
}
impl Studio {
    pub(super) fn logo(&mut self, ui: &mut Ui) {
        let side = crate::brand::header_size(ui.ctx().pixels_per_point());
        if self.header_mark.as_ref().map(|m| m.0) != Some(side) {
            let data = crate::brand::header(side);
            let texture = ui
                .ctx()
                .load_texture("Tracknest", data, egui::TextureOptions::LINEAR);
            self.header_mark = Some((side, texture));
        }
        if let Some((_, handle)) = &self.header_mark {
            let tint = crate::brand::header_color(ui.visuals().dark_mode);
            let glyph = ui.add(egui::Image::new((handle.id(), Vec2::splat(32.))).tint(tint));
            self.mark("header-glyph", glyph.rect);
        }
        ui.label(RichText::new("Tracknest").strong().size(18.));
    }
    pub(super) fn select_panel(&mut self, page: Page) {
        self.page = page;
        self.drag = None;
        self.timeline_press = None;
        self.edge = None;
        self.grid.gesture = None;
    }
    pub(super) fn session_title(&self) -> String {
        let title = self
            .path
            .as_deref()
            .and_then(Path::file_name)
            .map(|v| v.to_string_lossy().to_string())
            .unwrap_or_else(|| self.session.p.name.clone());
        format!("{}{}", if self.session.dirty() { "* " } else { "" }, title)
    }
    fn top(&mut self, ui: &mut Ui) {
        self.logo(ui);
        ui.add_space(5.);

        ui.separator();
        for (page, label) in [
            (Page::Arrange, "Arrange"),
            (Page::Create, "Create"),
            (Page::Mixer, "Mixer"),
            (Page::Export, "Export"),
        ] {
            let on = self.page == page;
            let out = self.workspace.out(page);
            let b = ui.add_enabled(
                !self.recording(),
                Button::new(
                    RichText::new(label)
                        .size(15.)
                        .color(if on {
                            MINT
                        } else if out {
                            LILAC
                        } else {
                            MUTED
                        })
                        .strong(),
                )
                .fill(if on { Col::from_rgb(34, 58, 58) } else { PANEL })
                .sense(egui::Sense::click_and_drag())
                .min_size(vec2(70., 28.)),
            );
            self.mark(format!("page-{label}"), b.rect);
            self.tab_drag(ui, page, &b);
            if b.on_hover_text(if out {
                "Bring the separate window to the front. Right-click to dock."
            } else {
                "Drag away from the tabs to float, or right-click for window options."
            })
            .clicked()
            {
                self.select_panel(page);
            }
        }
        ui.separator();
        let wide = ui.ctx().screen_rect().width() > 1120.;
        let find = ui
            .add_enabled(
                !self.recording(),
                Button::new(if wide { "Find    Ctrl+K" } else { "Find" }),
            )
            .on_hover_text("Find a command by name or task    Ctrl+K");
        self.mark("find-open", find.rect);
        if find.clicked() {
            self.begin_find(ui.ctx())
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!self.recording(), Button::new("Save"))
                .clicked()
            {
                self.save(false, false)
            }
            if ui
                .add_enabled(
                    !self.recording() && self.session.can_redo(),
                    Button::new("Redo"),
                )
                .clicked()
            {
                self.history(true)
            }
            if ui
                .add_enabled(
                    !self.recording() && self.session.can_undo(),
                    Button::new("Undo"),
                )
                .clicked()
            {
                self.history(false)
            }
            let title = self.session_title();
            let color = if self.session.dirty() { GOLD } else { MUTED };
            let item = ui.add_sized(
                [ui.available_width().clamp(65., 320.), 24.],
                egui::Label::new(RichText::new(&title).color(color)).truncate(),
            );
            self.mark("session-title", item.rect);
            let tooltip = self.path.as_ref().map_or_else(
                || "Unsaved project".to_owned(),
                |path| path.display().to_string(),
            );
            item.on_hover_text(format!("{}\n{}", self.session.p.name, tooltip));
        });
    }
    pub(super) fn transport_bar(&mut self, ui: &mut Ui) {
        let recording = self.recording();
        let button = if self.active() {
            primary(
                ui,
                if self.transport == Transport::Timing {
                    "Stop test"
                } else if recording {
                    "Stop + keep"
                } else {
                    "Stop"
                },
                if recording { CORAL } else { MINT },
            )
        } else {
            primary(
                ui,
                if self.scope() == 0 {
                    "Play"
                } else {
                    "Play group"
                },
                MINT,
            )
        };
        self.mark("transport-play", button.rect);
        if button.on_hover_text("Space").clicked() {
            if self.active() {
                self.stop(true)
            } else {
                self.play()
            }
        }
        if let Some(d) = self.device.as_ref().filter(|_| recording) {
            let pos = d.elapsed();
            if self.transport == Transport::Timing {
                ui.colored_label(CORAL, "TIMING TEST");
                hint(ui, "Space or Esc cancels and discards the input.");
                return;
            }
            ui.colored_label(
                CORAL,
                if let Some(plan) = d.passage {
                    if pos < d.lead {
                        if plan.range.lead == crate::punch::Lead::Backing {
                            format!("LEAD-IN   {}", time(d.lead - pos))
                        } else {
                            format!("COUNT IN   {}", 4 - pos * 4 / d.lead)
                        }
                    } else {
                        let t = pos - d.lead;
                        format!(
                            "PASS {} / {}   {}",
                            (1 + t / plan.period()).min(u64::from(plan.range.passes)),
                            plan.range.passes,
                            time(t % plan.period())
                        )
                    }
                } else if pos < d.lead {
                    format!("COUNT IN   {}", 4 - pos * 4 / d.lead)
                } else {
                    format!("RECORDING   {}", time(pos - d.lead))
                },
            );
            let multi = d.passage.is_some_and(|p| p.range.passes > 1);
            if self.discard_pending {
                if ui.button("Keep recording").clicked() {
                    self.discard_pending = false;
                }
                let confirm = ui.button(RichText::new("Discard permanently").color(CORAL));
                self.mark("confirm-discard", confirm.rect);
                if confirm.clicked() {
                    self.stop(false);
                }
            } else {
                let discard = ui.button(if multi {
                    "Discard all passes"
                } else {
                    "Discard take"
                });
                self.mark("discard-take", discard.rect);
                if discard.clicked() {
                    self.discard_pending = true;
                }
            }
            if ui.available_width() > 240. {
                hint(
                    ui,
                    if multi {
                        "Space or Esc keeps all passes."
                    } else {
                        "Space or Esc stops and keeps the take."
                    },
                );
            }
            return;
        }
        if ui
            .button("Go to start")
            .on_hover_text("Return to the beginning")
            .clicked()
        {
            self.stop(false);
            self.view.cursor = 0;
            self.view.first = 0
        }
        let cycle = pill(ui, "Loop", self.view.cycle.repeat, BLUE);
        self.mark("loop", cycle.rect);
        if self.view.cycle.repeat {
            self.mark("loop-active", cycle.rect);
        }
        let help = if self.view.cycle.span.is_some() {
            "L repeats the marked range. Turn it off during playback to continue into the rest of the song."
        } else {
            "L repeats from the starting playhead. Drag on the ruler to loop part of the song."
        };
        if cycle.on_hover_text(help).clicked() {
            self.change_loop();
        }
        let b = ui.add(Button::new(RichText::new("Record").color(CORAL).strong()));
        self.mark("prepare", b.rect);
        if b.on_hover_text("Prepare a take in Create. The mic remains off.")
            .clicked()
        {
            self.prepare_vocal()
        }
        ui.separator();
        ui.label(
            RichText::new(bars(self.view.cursor))
                .monospace()
                .size(17.)
                .color(MINT),
        );
        let tick = self.view.at + self.view.cursor;
        if ui.available_width() > 650. {
            ui.label(
                RichText::new(time(self.session.p.frame(tick)))
                    .monospace()
                    .color(MUTED),
            );
        }
        ui.separator();
        let displayed = self.session.p.bpm(tick);
        let mut bpm = displayed;
        if self.scope() == 0 {
            let t = ui.add(
                DragValue::new(&mut bpm)
                    .range(20.0..=400.)
                    .speed(0.1)
                    .max_decimals(2)
                    .update_while_editing(false)
                    .suffix(" BPM"),
            );
            self.mark("song-tempo", t.rect);
            if std::mem::take(&mut self.focus_tempo) {
                t.request_focus();
            }
            if t.has_focus() {
                self.mark("tempo-focused", t.rect)
            }
            t.on_hover_text("Change or insert a song tempo point at the playhead");
            // The inner text editor also reports a change on each keystroke.
            // Insert a point only when the numeric value itself has committed.
            if displayed != bpm {
                self.apply(Command::Tempo {
                    at: tick,
                    bpm: (bpm * 1000.).round() as u32,
                });
            }
            let active = self.session.p.tempos.iter().any(|t| t.at == tick);
            if active && tick > 0 {
                if ui.button("Clear tempo").clicked() {
                    self.apply(Command::RemoveTempo(tick));
                }
            } else if !active && ui.button("+ Tempo").clicked() {
                self.apply(Command::Tempo {
                    at: tick,
                    bpm: (bpm * 1000.).round() as u32,
                });
            }
        } else {
            ui.label(format!("{bpm:.1} BPM · song"));
        }
        if ui.available_width() > 180. {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                choose_step(ui, "arrange-snap", &mut self.snap, true);
                hint(ui, "Snap");
                if self.page == Page::Arrange && ui.available_width() > 153. {
                    if ui.button("+").on_hover_text("Zoom in").clicked() {
                        self.zoom = (self.zoom * 1.25).min(240.)
                    }
                    if ui.button("−").on_hover_text("Zoom out").clicked() {
                        self.zoom = (self.zoom / 1.25).max(5.)
                    }
                    hint(ui, "Zoom");
                }
            });
        }
    }

    pub(super) fn keys(&mut self, ctx: &Context) {
        if self.cycle_drag.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.cycle_drag = None;
            self.tell("Cancelled the range edit.");
            return;
        }
        if self.edge.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.edge = None;
            self.tell("Cancelled the clip edit.");
            return;
        }
        if self.recording() {
            // A focused button must never swallow a stop request or turn
            // Space into a second click on the discard action.
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, Key::Escape)
                    || i.consume_key(egui::Modifiers::NONE, Key::Space)
            }) {
                self.stop(true);
            }
            return;
        }
        if self.future_format.is_some() {
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, Key::Escape)
                    || i.consume_key(egui::Modifiers::NONE, Key::Enter)
            }) {
                self.future_format = None;
            }
            return;
        }
        if self.intent.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.intent = None;
            }
            return;
        }
        if self.busy() {
            return;
        }
        if self.escape_monitor(ctx) {
            return;
        }
        if self.timing.open
            && !self.active()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.leave_timing();
            return;
        }
        // Escape clears egui's focus before this frame. Leave the event for
        // the field that had focus, without clearing the timeline selection.
        if self.had_edit_focus && ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        // Windows may deliver a chord and its release between paints. Bind
        // each command to the modifiers on its own press, in event order.
        let commands = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command || (modifiers.alt && *key == Key::ArrowLeft) => {
                        Some((*key, *modifiers))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        // A button can pass commands through. A text field owns undo,
        // including the editor inside a DragValue.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
            self.key_command(ctx, Key::F1, egui::Modifiers::NONE);
            return;
        }
        if let Some(id) = ctx.memory(|m| m.focused()) {
            if commands.is_empty() || egui::TextEdit::load_state(ctx, id).is_some() {
                return;
            }
        }
        if commands
            .iter()
            .any(|(k, m)| *k == Key::K && m.command && !m.alt && !m.shift)
        {
            self.key_command(ctx, Key::K, egui::Modifiers::COMMAND);
            return;
        }
        let down = |key| ctx.input(|i| i.key_pressed(key));
        if down(Key::Escape) {
            self.grid.gesture = None;
            self.beat.cancel();
            self.drag = None;
            self.timeline_press = None;
            if self.active() {
                self.stop(true)
            } else if self.page == Page::Arrange && self.view.cycle.open {
                self.view.cycle.open = false;
            } else if self.page == Page::Arrange && self.view.volume {
                self.toggle_volume()
            } else {
                self.view.selected.clear()
            }
            return;
        }
        if down(Key::Space) {
            self.key_command(ctx, Key::Space, egui::Modifiers::NONE);
            return;
        }
        if self.recording() {
            return;
        }
        if !commands.is_empty() {
            for (key, mods) in commands {
                self.key_command(ctx, key, mods);
                if self.busy() || self.intent.is_some() {
                    return;
                }
            }
        } else if self.page == Page::Arrange {
            let mods = ctx.input(|i| i.modifiers);
            if !mods.alt && !mods.shift && down(Key::L) {
                self.key_command(ctx, Key::L, mods);
                return;
            }
            if !mods.alt && !self.view.volume {
                for (key, brace) in [
                    (Key::OpenBracket, Key::OpenCurlyBracket),
                    (Key::CloseBracket, Key::CloseCurlyBracket),
                ] {
                    if down(key) || down(brace) {
                        self.key_command(
                            ctx,
                            key,
                            egui::Modifiers {
                                shift: mods.shift || down(brace),
                                ..Default::default()
                            },
                        );
                        return;
                    }
                }
            }
            if !mods.alt {
                for key in [
                    Key::A,
                    Key::Delete,
                    Key::Enter,
                    Key::Insert,
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ] {
                    if down(key) && self.level_key(key, mods) {
                        return;
                    }
                }
            }
            if down(Key::Delete) {
                self.key_command(ctx, Key::Delete, egui::Modifiers::NONE);
            }
            if down(Key::Enter) {
                if let Some(c) = self
                    .view
                    .selected
                    .first()
                    .and_then(|id| self.session.p.clip(*id))
                {
                    self.edit(c.block)
                } else {
                    self.add_at_cursor()
                }
            }
            if down(Key::Home) {
                self.seek_to(0);
                self.view.first = 0
            }
            if down(Key::End) {
                self.seek_to(self.view.length(&self.session.p));
                self.view.first = self.view.cursor.saturating_sub(BAR)
            }
            if down(Key::ArrowLeft) {
                self.seek_to(self.view.cursor.saturating_sub(self.snap))
            }
            if down(Key::ArrowRight) {
                self.seek_to((self.view.cursor + self.snap).min(END))
            }
        }
    }
    fn overlays(&mut self, ctx: &Context) {
        if self.held_take.is_some() && self.job.is_none() {
            self.rescue_prompt(ctx);
            return;
        }
        if let Some(version) = self.future_format {
            egui::Window::new("Newer project format")
                .anchor(Align2::CENTER_CENTER,Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx,|ui| {
                    ui.set_width(400.);
                    ui.strong(format!("File format {version}    /    Tracknest supports up to {}",storage::LATEST));
                    ui.label("Opening this project could lose edits or media. Use a newer version of Tracknest or open an earlier backup. Your file and current session are unchanged.");
                    let cancel=primary(ui,"Cancel",MINT);
                    self.mark("future-cancel",cancel.rect);
                    if cancel.on_hover_text("Esc or Enter").clicked() {
                        self.future_format=None;
                    }
                });
            return;
        }
        if let Some(a) = self.intent {
            egui::Window::new("Unsaved session")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_min_width(394.);
                    let action = match a {
                        Intent::New => "starting a new session",
                        Intent::Open => "opening another project",
                        Intent::Midi => "opening the MIDI session",
                        Intent::Close => "closing Tracknest",
                    };
                    ui.label(format!("Save your edits and takes before {action}?"));
                    ui.horizontal(|ui| {
                        let keep = primary(ui, "Keep editing", MINT);
                        self.mark("keep-editing", keep.rect);
                        if keep.on_hover_text("Esc").clicked() {
                            self.intent = None
                        }
                        let response = ui.button("Save first");
                        self.mark("save-first", response.rect);
                        if response.clicked() {
                            self.save_first(a);
                        }
                        if ui
                            .button(RichText::new("Discard changes").color(CORAL))
                            .clicked()
                        {
                            self.perform(a)
                        }
                    });
                });
        }
        if let Some(j) = self.job.as_ref().filter(|j| !j.background) {
            egui::Window::new("Working")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(&j.title);
                        if j.cancellable && ui.button("Cancel").clicked() {
                            j.abort.store(true, Ordering::Release)
                        }
                    });
                });
        }
    }
    pub(super) fn workspace_enabled(&self) -> bool {
        !self.busy()
            && self.performance.is_none()
            && self.opening.is_none()
            && self.intent.is_none()
            && self.finder.is_none()
            && self.guide.is_none()
            && self.drafts.is_none()
            && self.equipment.is_none()
            && self.comp.is_none()
            && !self.closing
    }
    pub(super) fn draw_panel(&mut self, ctx: &Context, enabled: bool) {
        if !self.recording()
            && self.held_take.is_none()
            && matches!(self.page, Page::Arrange | Page::Create)
        {
            egui::SidePanel::left(egui::Id::new((ctx.viewport_id(), "blocks")))
                .default_width(220.)
                .width_range(190.0..=340.)
                .frame(Frame::new().fill(PANEL).inner_margin(11))
                .show(ctx, |ui| {
                    if !enabled || self.recording() {
                        ui.disable()
                    }
                    self.bin(ui)
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BASE).inner_margin(12))
            .show(ctx, |ui| {
                if self.recording() {
                    self.capture_panel(ui);
                    return;
                }
                if self.held_take.is_some() {
                    return;
                }
                if !enabled {
                    ui.disable()
                }
                match self.page {
                    Page::Arrange => self.arrange(ui),
                    Page::Create => self.create(ui),
                    Page::Mixer => self.mixer(ui),
                    Page::Export => self.export_panel(ui),
                }
            });
    }
    pub(super) fn frame(&mut self, ctx: &Context) {
        // A confirmation or dismissal applies once per physical press.
        // A held Enter must not activate the page underneath a closed dialog.
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key {
                        key: Key::Enter | Key::Escape,
                        repeat: true,
                        pressed: true,
                        ..
                    }
                )
            })
        });
        self.hits.clear();
        self.route_page(ctx);
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.session.begin_gesture()
        }
        if self.timing.open
            && !self.timing_screen()
            && !self.workspace.out(Page::Create)
            && !self.recording()
        {
            self.leave_timing();
        }
        self.poll_audio();
        self.poll_job();
        self.poll_peaks();
        self.wave.detail.poll();
        self.clean_selection();
        let requested = ctx.input(|i| i.viewport().close_requested());
        if requested && !self.closing {
            self.cancel_performance();
            self.opening = None;
            if let Some(draft) = self.comp.as_mut() {
                draft.close = true;
                draft.confirm = true;
                self.stop(false)
            } else {
                self.request(Intent::Close)
            }
        }
        if self.closing {
            // Accept the original native close. Cancelling and reissuing it
            // in one frame can strand the root when child windows disappear.
            if !requested {
                // A save or discard decision completed after the first veto.
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }
        if requested {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.comp.is_some() {
            self.cue = Default::default();
            self.comp_editor(ctx);
            if ctx.input(|i| !i.pointer.any_down()) {
                self.session.end_gesture();
            }
            if self.active() || self.working() {
                ctx.request_repaint_after(Duration::from_millis(24))
            } else if self.path.is_some() && self.session.dirty() {
                ctx.request_repaint_after(Duration::from_secs(10))
            }
            return;
        }
        if self.performance.is_none()
            && self.opening.is_none()
            && self.finder.is_none()
            && self.guide.is_none()
            && self.drafts.is_none()
            && self.equipment.is_none()
            && !self.menu_open
            && !ctx.memory(|m| m.any_popup_open())
        {
            self.keys(ctx);
        }
        let title = format!("{}  |  Tracknest", self.session_title());
        if self.last_title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        let enabled = self.workspace_enabled();
        if enabled && !self.recording() {
            let dropped = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            });
            if !dropped.is_empty() {
                self.import_files(dropped)
            }
        }
        let strip = |color| {
            Frame::new()
                .fill(color)
                .inner_margin(Margin::symmetric(12, 2))
                .stroke(Stroke::new(1.0_f32, EDGE))
        };
        egui::TopBottomPanel::top("menu")
            .exact_height(25.)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(10, 1)),
            )
            .show(ctx, |ui| {
                if !enabled || self.recording() {
                    ui.disable();
                }
                ui.spacing_mut().button_padding.y = 2.;
                ui.spacing_mut().interact_size.y = 21.;
                self.menu_bar(ui);
            });
        egui::TopBottomPanel::top("workflow")
            .exact_height(37.)
            .frame(strip(PANEL))
            .show(ctx, |ui| {
                if !enabled {
                    ui.disable()
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.top(ui);
                    self.dock_hint(ui);
                });
            });
        self.route_page(ctx);
        egui::TopBottomPanel::top("transport")
            .exact_height(39.)
            .frame(strip(ROW))
            .show(ctx, |ui| {
                if !enabled {
                    ui.disable()
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.transport_bar(ui)
                });
            });
        egui::TopBottomPanel::bottom("feedback")
            .exact_height(30.)
            .frame(strip(PANEL))
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.monitor_button(ui, enabled);
                    if self.recording() {
                        if self.device.as_ref().is_some_and(Device::microphone_open) {
                            ui.colored_label(CORAL, "MIC ON");
                        } else {
                            let tag = ui.colored_label(BLUE, "SYNTHETIC INPUT  /  DEVICES OFF");
                            self.mark("simulated-input", tag.rect);
                        }
                    } else if self.job.as_ref().is_some_and(|j| j.background) {
                        ui.spinner();
                        hint(ui, "Autosaving")
                    } else {
                        hint(
                            ui,
                            format!(
                                "48 kHz   /   {}   /   {}",
                                plural(self.session.p.tracks.len(), "track"),
                                plural(self.session.p.blocks.len(), "block")
                            ),
                        )
                    }
                    ui.separator();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Some(draft) = self.edge {
                            let t = ui.add(
                                egui::Label::new(RichText::new(draft.help()).size(13.).color(TEXT))
                                    .truncate(),
                            );
                            self.mark("edge-instructions", t.rect);
                            return;
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.alert).size(13.).color(if self.warning {
                                    CORAL
                                } else {
                                    MUTED
                                }),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&self.alert);
                    });
                });
            });
        self.draw_panel(ctx, enabled);
        if enabled {
            self.monitor_panel(ctx);
        }
        self.overlays(ctx);
        self.performance_panel(ctx);
        self.opening_panel(ctx);
        self.equipment_panel(ctx);
        self.drafts_panel(ctx);
        self.finder_panel(ctx);
        self.guide_panel(ctx);
        let focus = ctx.memory(|m| m.focused());
        self.had_keyboard_focus = focus.is_some();
        self.had_edit_focus = focus.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        self.route_page(ctx);
        let child_down = self.float_windows(ctx);
        let down = child_down || ctx.input(|i| i.pointer.any_down());
        if !down || (self.page != Page::Create && !self.workspace.out(Page::Create)) {
            self.beat.cancel();
        }
        if !down {
            self.session.end_gesture();
            self.cycle_drag = None;
            self.edge = None;
            self.drag = None;
            self.timeline_press = None;
            self.grid.gesture = None
        }
        if self.silent
            || self.active()
            || self.busy()
            || self.view.cursor == 0
            || self.scope() != 0
            || (self.view.cycle.repeat && self.view.cycle.span.is_some())
        {
            self.cue = Default::default();
        } else if !down {
            let frame = self.session.p.frame(self.view.at + self.view.cursor);
            if let Some(wait) = self.cue.idle(&self.session, frame, Instant::now()) {
                ctx.request_repaint_after(wait);
            }
        }
        if self.active() || self.working() {
            ctx.request_repaint_after(Duration::from_millis(24))
        } else if self.path.is_some() && self.session.dirty() {
            ctx.request_repaint_after(Duration::from_secs(10))
        }
    }
}
