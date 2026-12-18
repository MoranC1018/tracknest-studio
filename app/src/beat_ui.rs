//! A focused editor for drum groups. Painting creates a draft until release.
use super::ui::*;
use super::*;
use crate::beats::{late, Cell, Edit, Grid as Kit, MAX_BARS, SOUNDS, STEP, STEPS};
use egui::{
    pos2, vec2, Align2, Button, Color32, DragValue, FontId, Key, PointerButton, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
type Pad = (usize, u16);
const COLORS: [Color32; SOUNDS.len()] = [CORAL, CORAL, LILAC, LILAC, MINT, GOLD, BLUE, LILAC, GOLD];

#[derive(Default)]
pub(super) struct Editor {
    owner: Option<(Id, Id)>,
    at: Pad,
    strength: u8,
    swing: u8,
    draft: Option<Trace>,
}
impl Editor {
    pub(super) fn pin(&self, project: Id) -> Option<Id> {
        self.owner.filter(|p| p.0 == project).map(|p| p.1)
    }
    pub(super) fn cancel(&mut self) {
        self.draft = None;
    }
    fn sync(&mut self, project: Id, kit: &Kit) {
        if self.pin(project) != Some(kit.group) {
            *self = Self {
                owner: Some((project, kit.group)),
                at: (0, 0),
                strength: 96,
                swing: kit.swing().unwrap_or(50),
                draft: None,
            };
        }
        self.at.1 = self.at.1.min(u16::from(kit.bars) * STEPS - 1);
    }
    fn bar(&self) -> u8 {
        (self.at.1 / STEPS) as u8
    }
    fn to(&mut self, bar: u8) {
        self.at.1 = u16::from(bar) * STEPS + self.at.1 % STEPS;
    }
}
struct Trace {
    revision: u64,
    secondary: bool,
    last: Pad,
    velocity: u8,
    touched: BTreeSet<Pad>,
}
impl Trace {
    fn extend(&mut self, p: Pad) {
        // Interpolate skipped columns and rows when the mouse outruns a frame.
        let steps = self
            .last
            .0
            .abs_diff(p.0)
            .max(usize::from(self.last.1.abs_diff(p.1)))
            .max(1);
        for i in 0..=steps {
            let lerp = |a: usize, b: usize| (a * (steps - i) + b * i + steps / 2) / steps;
            self.touched.insert((
                lerp(self.last.0, p.0),
                lerp(self.last.1 as usize, p.1 as usize) as u16,
            ));
        }
        self.last = p;
    }
}

#[derive(Clone, Copy)]
struct Layout {
    area: Rect,
    label: f32,
    bar: u8,
}
impl Layout {
    fn cells(self) -> Rect {
        Rect::from_min_max(self.area.min + vec2(self.label, 22.), self.area.max)
    }
    fn row(self, r: usize) -> Rect {
        let cells = self.cells();
        let h = cells.height() / SOUNDS.len() as f32;
        Rect::from_min_size(
            pos2(self.area.left(), cells.top() + h * r as f32),
            vec2(self.area.width(), h),
        )
    }
    fn cell(self, r: usize, s: u16) -> Rect {
        let row = self.row(r);
        let cells = self.cells();
        let width = cells.width() / 4.;
        let lane = cells.left() + width * f32::from((s % STEPS) / 4);
        let w = (width - 5.) / 4.;
        Rect::from_min_size(
            pos2(lane + w * f32::from(s % 4) + 2., row.top()),
            vec2(w, row.height()),
        )
        .shrink2(vec2(1.7, 3.))
    }
    fn pad(self, pos: Pos2) -> Option<Pad> {
        let r = self.cells();
        if !r.contains(pos) {
            return None;
        }
        let row =
            (((pos.y - r.top()) / r.height() * SOUNDS.len() as f32) as usize).min(SOUNDS.len() - 1);
        let step = (((pos.x - r.left()) / r.width() * 16.) as u16).min(15);
        Some((row, u16::from(self.bar) * STEPS + step))
    }
}
fn velocity(n: &Note) -> u8 {
    (n.velocity * 127.).round().clamp(1., 127.) as u8
}

// The grid edits the shared drum. The inner clip may still override it.
#[derive(Clone, Copy, Default)]
struct VoiceSettings {
    clip: Playing,
    drum: Playing,
}

impl VoiceSettings {
    fn read(p: &Project, row: &crate::beats::Row) -> Option<Self> {
        let Kind::Notes { playing, .. } = &p.blocks.get(&row.block)?.kind else {
            return None;
        };
        let [clip] = p.track(row.track)?.clips.as_slice() else {
            return None;
        };
        Some(Self {
            clip: clip.playing,
            drum: *playing,
        })
    }

    fn base(self) -> Playing {
        self.clip.over(self.drum)
    }

    fn hint(self) -> String {
        format!(
            "{}{}",
            playing_ui::settings_line("Clip takes priority", self.clip),
            playing_ui::settings_line("Drum", self.drum)
        )
    }
}

impl Studio {
    pub(super) fn new_beat(&mut self) {
        let name = format!(
            "Beat {:02}",
            self.session
                .p
                .blocks
                .values()
                .filter(|b| matches!(b.kind, Kind::Group { .. }))
                .count()
                + 1
        );
        if let Some(id) = self.apply(Command::Beat(Edit::New { name })) {
            self.search.clear();
            self.open_beat(id);
        }
    }
    pub(super) fn open_beat(&mut self, id: Id) {
        if self.recording() {
            return;
        }
        self.punch = None;
        self.select_block(id);
        self.page = Page::Create;
        self.last_pick = None;
        self.tell(
            "Drag across steps to draw or erase. Use the wheel on a hit to change its strength.",
        );
    }
    fn paint_beat(&mut self, g: &Kit, hits: impl IntoIterator<Item = Pad>, level: u8) {
        let cells: Vec<_> = hits
            .into_iter()
            .filter_map(|(i, step)| {
                let n = g.note(i, step);
                if n.map_or(0, velocity) == level {
                    return None;
                }
                Some(Cell {
                    sound: g.sound(i).0.into(),
                    step,
                    velocity: level,
                    offset: n.is_none().then(|| late(step, self.beat.swing)),
                })
            })
            .collect();
        if !cells.is_empty() {
            self.apply(Command::Beat(Edit::Paint {
                group: g.group,
                cells,
            }));
        }
    }
    pub(super) fn beat_editor(&mut self, ui: &mut Ui, mut block: Block, kit: Kit) {
        let id = kit.group;
        self.beat.sync(self.session.p.id, &kit);
        let nested = self.scope() == id;
        let uses = self.session.p.uses(id);
        let compact = ui.available_width() < 815.;
        ui.spacing_mut().item_spacing.y = 5.;
        ui.horizontal_wrapped(|ui| {
            let b = ui.button(if nested { "Back to tracks" } else { "Arrange" });
            self.mark("beat-arrange", b.rect);
            if b.clicked() {
                self.page = Page::Arrange;
                self.beat.cancel();
            }
            let name = ui.add(
                egui::TextEdit::singleline(&mut block.name).desired_width(if compact {
                    116.
                } else {
                    185.
                }),
            );
            self.mark("beat-name", name.rect);
            if name.changed() {
                self.apply(Command::Edit(block.clone()));
            }
            ui.colored_label(if uses > 1 { GOLD } else { MUTED }, usage_label(uses));
            if !nested {
                let open = ui.button("Open tracks");
                self.mark("beat-open-tracks", open.rect);
                if open
                    .on_hover_text("Open the individual patterns in the multitrack editor")
                    .clicked()
                {
                    self.edit(id);
                }
            }
            let play = ui.add_enabled(kit.hits() > 0, Button::new("Hear beat"));
            self.mark("beat-hear", play.rect);
            if play.clicked() {
                self.preview(block.clone(), None);
            }
            if !nested {
                let b = primary(ui, "Place at cursor", MINT);
                self.mark("put", b.rect);
                if b.clicked() {
                    self.add_at_cursor();
                }
            }
        });
        if self.page != Page::Create {
            return;
        }
        ui.separator();
        self.beat_bars(ui, &kit);
        let height = (ui.ctx().screen_rect().bottom() - ui.next_widget_position().y - 158.)
            .clamp(237., 405.);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let layout = Layout {
            area,
            label: if compact { 158. } else { 184. },
            bar: self.beat.bar(),
        };
        let mut rows = ui.new_child(egui::UiBuilder::new().id_salt("drum-rows").max_rect(area));
        rows.spacing_mut().button_padding.x = 3.;
        self.beat_rows(&mut rows, &kit, layout);
        self.beat_input(ui, &kit, layout);
        self.beat_canvas(ui, &kit, layout);
        ui.add_space(4.);
        self.beat_values(ui, &kit);
    }

    fn beat_bars(&mut self, ui: &mut Ui, g: &Kit) {
        let bar = self.beat.bar();
        let group = g.group;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Beat grid");
            let prev = ui.add_enabled(bar > 0, Button::new("<"));
            self.mark("beat-prev", prev.rect);
            if prev.on_hover_text("Previous bar").clicked() {
                self.beat.to(bar - 1);
            }
            ui.label(format!("Bar {} of {}", bar + 1, g.bars));
            let next = ui.add_enabled(bar + 1 < g.bars, Button::new(">"));
            self.mark("beat-next", next.rect);
            if next.on_hover_text("Next bar").clicked() {
                self.beat.to(bar + 1);
            }
            ui.separator();
            for (key, name, repeat) in [
                ("beat-empty", "+ Bar", None),
                ("beat-repeat", "Repeat bar", Some(bar)),
            ] {
                let b = ui.add_enabled(g.bars < MAX_BARS, Button::new(name));
                self.mark(key, b.rect);
                if b.on_hover_text(if repeat.is_some() {
                    "Append a copy of these hits to the end. Each hit remains editable."
                } else {
                    "Add one empty bar at the end."
                })
                .clicked()
                    && self
                        .apply(Command::Beat(Edit::Append { group, repeat }))
                        .is_some()
                {
                    self.beat.to(g.bars);
                }
            }
            let b = ui.add_enabled(g.bars > 1, Button::new("Trim last"));
            self.mark("beat-trim", b.rect);
            if b.on_hover_text("Remove the last bar only if it is empty")
                .clicked()
                && self.apply(Command::Beat(Edit::Trim { group })).is_some()
            {
                self.beat.to(bar.min(g.bars - 2));
            }
            let sounds = ui.menu_button("Drum sounds", |ui| {
                ui.strong("Change a drum");
                hint(ui, "Keep hits, timing and mix.");
                ui.separator();
                egui::Grid::new("voices").spacing([12., 4.]).show(ui, |ui| {
                    for (i, color) in COLORS.iter().enumerate() {
                        let sound = g.sound(i);
                        for (n, next) in sound.alternates().enumerate() {
                            ui.colored_label(*color, if n == 0 { sound.name() } else { "" });
                            let b = ui.button(format!("Use {}", next.name()));
                            self.mark(format!("beat-swap-{i}-{}", next.0), b.rect);
                            let help = "Keep the timing, tuning and accents on this row. Click the drum name in the grid to listen.";
                            if b.on_hover_text(help).clicked() {
                                let edit = Edit::Replace {
                                    group,
                                    from: sound.0.into(),
                                    to: next.0.into(),
                                };
                                if self.apply(Command::Beat(edit)).is_some() {
                                    self.beat.at.0 = i;
                                    self.tell("Click a drum name in the grid to hear the current sound.");
                                }
                                ui.close_menu();
                            }
                            ui.end_row();
                        }
                    }
                });
                ui.separator();
                hint(ui, "Linked repeats change together.");
            });
            self.mark("beat-sounds", sounds.response.rect);
            sounds.response.on_hover_text("Try another kick, snare, clap or hi-hat on the same rhythm.");
            if ui.available_width() >= 86. {
                hint(ui, plural(g.hits(), "hit"));
            }
        });
    }

    fn beat_rows(&mut self, ui: &mut Ui, g: &Kit, l: Layout) {
        for (i, _) in SOUNDS.iter().enumerate() {
            let sound = g.sound(i);
            let row = l.row(i);
            let used = g.rows[i].as_ref();
            let h = (row.height() - 6.).clamp(22., 32.);
            let rect = |x: f32, w: f32| {
                Rect::from_min_size(pos2(row.left() + x, row.center().y - h / 2.), vec2(w, h))
            };
            let tint = COLORS[i];
            let settings = used
                .and_then(|row| VoiceSettings::read(&self.session.p, row))
                .unwrap_or_default();
            let name = ui.put(
                rect(0., l.label - 63.),
                Button::new(
                    RichText::new(sound.name())
                        .size(13.)
                        .color(if used.is_some() { tint } else { MUTED }),
                )
                .fill(ROW),
            );
            self.mark(format!("beat-sound-{i}"), name.rect);
            if !settings.base().empty() {
                ui.painter()
                    .circle_filled(name.rect.left_top() + vec2(5., 5.), 3., LILAC);
            }
            if let Some(row) = used {
                if name.secondary_clicked() {
                    self.open_performance(ui, playing_ui::Target::Piece(row.track));
                }
            }
            let info = if used.is_some() {
                format!("Right-click to edit this drum.{}", settings.hint())
            } else {
                "Add a hit to tune this drum.".to_owned()
            };
            if name
                .on_hover_text(format!("Hear a single {}. {info}", sound.name()))
                .clicked()
            {
                let mut n = Note::new(sound.1, 0, STEP / 2);
                n.velocity = f32::from(self.beat.strength) / 127.;
                n.playing = settings.base();
                self.preview(Block::notes(sound.name(), sound.0, PPQ, vec![n]), None);
            }
            let Some(part) = used else { continue };
            let Some(t) = self.session.p.track(part.track) else {
                continue;
            };
            let mut mix = t.mix;
            for (j, (label, on, color, key)) in [
                ("M", mix.mute, CORAL, "mute"),
                ("S", mix.solo, GOLD, "solo"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = ui.put(
                    rect(l.label - 59. + 27. * j as f32, 24.),
                    Button::new(RichText::new(label).size(12.).color(if on {
                        BASE
                    } else {
                        MUTED
                    }))
                    .fill(if on { color } else { TILE }),
                );
                self.mark(format!("beat-{key}-{i}"), b.rect);
                if b.on_hover_text(if j == 0 {
                    "Mute this drum track"
                } else {
                    "Solo this drum track inside the group"
                })
                .clicked()
                {
                    if j == 0 {
                        mix.mute = !mix.mute;
                    } else {
                        mix.solo = !mix.solo;
                    }
                    self.apply(Command::Mix {
                        track: part.track,
                        value: mix,
                    });
                }
            }
        }
    }
    fn beat_canvas(&mut self, ui: &Ui, g: &Kit, l: Layout) {
        let p = ui.painter_at(l.area);
        p.text(
            l.area.min + vec2(4., 2.),
            Align2::LEFT_TOP,
            "HEAR A SOUND",
            FontId::proportional(11.),
            MUTED,
        );
        let base = u16::from(l.bar) * STEPS;
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .and_then(|pos| l.pad(pos));
        let solo = g
            .rows
            .iter()
            .flatten()
            .any(|r| self.session.p.track(r.track).is_some_and(|t| t.mix.solo));
        for step in 0..STEPS {
            let label = match step % 4 {
                0 => format!("{}", step / 4 + 1),
                1 => "e".into(),
                2 => "&".into(),
                _ => "a".into(),
            };
            let top = l.cell(0, step);
            let head = step.is_multiple_of(4);
            p.text(
                pos2(top.center().x, l.area.top() + 10.),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(if head { 15. } else { 12. }),
                if head { TEXT } else { MUTED },
            );
        }
        for (i, &ink) in COLORS.iter().enumerate() {
            let quiet = g.rows[i].as_ref().is_some_and(|r| {
                r.muted || (solo && !self.session.p.track(r.track).is_some_and(|t| t.mix.solo))
            });
            let color = if quiet { MUTED } else { ink };
            for step in base..base + STEPS {
                let pos = (i, step);
                let area = l.cell(i, step);
                if self.silent {
                    self.mark(format!("step-{i}-{step}"), area);
                }
                let n = g.note(i, step);
                let strength = self
                    .beat
                    .draft
                    .as_ref()
                    .filter(|d| (!d.secondary || d.touched.len() > 1) && d.touched.contains(&pos))
                    .map_or_else(|| n.map_or(0, velocity), |d| d.velocity);
                let background = if (step / 4).is_multiple_of(2) {
                    ROW
                } else {
                    TILE
                };
                let fill = if strength == 0 {
                    background
                } else {
                    background.lerp_to_gamma(color, 0.25 + 0.75 * f32::from(strength) / 127.)
                };
                p.rect_filled(area, 4., fill);
                if strength > 0 {
                    let offset = n.map_or_else(
                        || u64::from(late(step, self.beat.swing)),
                        |note| note.at % STEP,
                    );
                    let x = area.center().x
                        + (offset as f32 / STEP as f32 - 0.25) * area.width() * 0.55;
                    let y = area.center().y - 1.;
                    p.circle_filled(pos2(x, y), 3.1, BASE);
                    let a = area.left_bottom() + vec2(4., -4.);
                    p.line_segment(
                        [
                            a,
                            a + vec2((area.width() - 8.) * f32::from(strength) / 127., 0.),
                        ],
                        Stroke::new(1.7_f32, BASE.gamma_multiply(0.7)),
                    );
                }
                if n.is_some_and(|v| !v.playing.empty()) {
                    let spot = area.right_top() + vec2(-6., 6.);
                    p.circle_filled(spot, 4., BASE);
                    p.circle_filled(spot, 2.5, LILAC);
                }
                if self.beat.at == pos || hover == Some(pos) {
                    let selected = self.beat.at == pos;
                    p.rect_stroke(
                        area.expand(1.),
                        5.,
                        Stroke::new(
                            if selected { 2.0_f32 } else { 1.0_f32 },
                            if selected { TEXT } else { MUTED },
                        ),
                        StrokeKind::Inside,
                    );
                }
            }
        }
    }

    fn beat_input(&mut self, ui: &mut Ui, g: &Kit, l: Layout) {
        let resp = ui
            .interact(
                l.cells(),
                ui.id().with(("drum-cells", g.group)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if !ui.is_enabled() {
            self.beat.cancel();
            return;
        }
        let (mouse, press, release, secondary, wheel, mods, escape) = ui.input(|i| {
            let pt = &i.pointer;
            let secondary = pt.button_pressed(PointerButton::Secondary);
            (
                pt.interact_pos().and_then(|v| l.pad(v)),
                pt.primary_pressed() || secondary,
                pt.primary_released() || pt.button_released(PointerButton::Secondary),
                secondary,
                i.raw_scroll_delta.y,
                i.modifiers,
                i.key_pressed(Key::Escape),
            )
        });
        if escape
            || self
                .beat
                .draft
                .as_ref()
                .is_some_and(|v| v.revision != self.session.rev)
        {
            self.beat.cancel();
            return;
        }
        if let Some(pad) = mouse {
            let n = g.note(pad.0, pad.1);
            if resp.hovered() {
                if let (Some(n), Some(row)) = (n, g.rows[pad.0].as_ref()) {
                    let settings = VoiceSettings::read(&self.session.p, row).unwrap_or_default();
                    resp.clone().on_hover_text(format!(
                        "Right-click for Performance.{}{}",
                        playing_ui::settings_line("Hit", n.playing),
                        settings.hint()
                    ));
                }
            }
            if press && (resp.hovered() || resp.is_pointer_button_down_on()) {
                resp.request_focus();
                self.beat.at = pad;
                if !mods.alt {
                    let velocity = if secondary {
                        0
                    } else if mods.shift {
                        127
                    } else if n.is_some() {
                        0
                    } else {
                        self.beat.strength
                    };
                    self.beat.draft = Some(Trace {
                        last: pad,
                        secondary,
                        velocity,
                        touched: BTreeSet::from([pad]),
                        revision: self.session.rev,
                    });
                }
            } else if let Some(d) = &mut self.beat.draft {
                d.extend(pad);
                self.beat.at = pad;
            } else if resp.hovered() && wheel != 0. {
                if let Some(n) = n {
                    ui.input_mut(|i| {
                        i.raw_scroll_delta.y = 0.;
                        i.smooth_scroll_delta.y = 0.;
                    });
                    let step = if mods.shift { 1 } else { 4 };
                    let v = velocity(n)
                        .saturating_add_signed(if wheel > 0. { step } else { -step })
                        .clamp(1, 127);
                    self.beat.at = pad;
                    self.paint_beat(g, [pad], v);
                }
            }
        }
        if release {
            if let Some(trace) = self.beat.draft.take() {
                if trace.secondary && trace.touched.len() == 1 {
                    let (i, s) = trace.last;
                    if let (Some(row), Some(n)) = (&g.rows[i], g.note(i, s)) {
                        self.open_performance(ui, playing_ui::Target::Hit(row.track, n.id));
                    }
                    return;
                }
                self.paint_beat(g, trace.touched, trace.velocity);
            }
        }
        if resp.has_focus() {
            self.mark("beat-focused", l.cells());
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    resp.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            if self.beat.draft.is_some() || mods.command || mods.alt {
                return;
            }
            let (row, step) = self.beat.at;
            let down = |key| ui.input(|i| i.key_pressed(key));
            if down(Key::ArrowLeft) {
                self.beat.at.1 = step.saturating_sub(1);
            }
            if down(Key::ArrowRight) {
                self.beat.at.1 = (step + 1).min(u16::from(g.bars) * STEPS - 1);
            }
            if down(Key::ArrowUp) {
                self.beat.at.0 = row.saturating_sub(1);
            }
            if down(Key::ArrowDown) {
                self.beat.at.0 = (row + 1).min(SOUNDS.len() - 1);
            }
            if down(Key::Delete) || down(Key::Backspace) {
                self.paint_beat(g, [self.beat.at], 0);
            }
            let toggle = ui.input(|i| {
                i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Enter | Key::Space,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            });
            if toggle {
                let (r, s) = self.beat.at;
                let value = if mods.shift {
                    127
                } else if g.note(r, s).is_some() {
                    0
                } else {
                    self.beat.strength
                };
                self.paint_beat(g, [self.beat.at], value);
            }
        }
    }

    fn beat_values(&mut self, ui: &mut Ui, g: &Kit) {
        let (r, s) = self.beat.at;
        let hit = g.note(r, s);
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{}  ·  Step {}", g.sound(r).name(), s % STEPS + 1));
            let mut value = hit.map_or(self.beat.strength, velocity);
            hint(ui, "Velocity");
            let v = ui.add_enabled(
                hit.is_some(),
                DragValue::new(&mut value)
                    .speed(1.)
                    .range(1..=127)
                    .update_while_editing(false),
            );
            self.mark("beat-velocity", v.rect);
            if v.changed() {
                self.paint_beat(g, [self.beat.at], value);
            }
            let mut offset = hit.map_or(0, |n| (n.at % STEP) as u16);
            hint(ui, "Late");
            let t = ui.add_enabled(
                hit.is_some(),
                DragValue::new(&mut offset)
                    .speed(1.)
                    .range(0..=239)
                    .suffix(" ticks")
                    .update_while_editing(false),
            );
            self.mark("beat-late", t.rect);
            if t.on_hover_text(
                "Move this hit later within its step. One quarter note has 960 ticks.",
            )
            .changed()
            {
                self.apply(Command::Beat(Edit::Timing {
                    group: g.group,
                    sound: g.sound(r).0.into(),
                    step: s,
                    offset,
                }));
            }
            ui.separator();
            hint(ui, "New hits");
            let b = ui.add(
                DragValue::new(&mut self.beat.strength)
                    .range(1..=127)
                    .speed(1.)
                    .update_while_editing(false),
            );
            self.mark("beat-brush", b.rect);
            b.on_hover_text("Strength of the next hits you draw. Shift paints an accent at 127.");
            if let Some(row) = &g.rows[r] {
                let changed =
                    VoiceSettings::read(&self.session.p, row).is_some_and(|v| !v.base().empty());
                self.performance_button(ui, playing_ui::Target::Piece(row.track), changed);
                if let Some(n) = hit {
                    self.performance_button(
                        ui,
                        playing_ui::Target::Hit(row.track, n.id),
                        !n.playing.empty(),
                    );
                }
            }
        });
        ui.horizontal_wrapped(|ui|{
            ui.strong("Swing");
            for (v,text) in [(50,"Straight"),(55,"55%"),(60,"60%"),(67,"67%"),(75,"75%")]{
                let b=pill(ui,text,self.beat.swing==v,LILAC);
                self.mark(format!("beat-swing-{v}"),b.rect);
                if b.on_hover_text("Set the swing for new hits. Apply to beat moves the existing offbeats.").clicked(){
                    self.beat.swing=v;
                }
            }
            let can=g.rows.iter().flatten().any(|row|row.hits.iter().any(|(s,n)|s%2==1&&n.at%STEP!=u64::from(late(*s,self.beat.swing))));
            let b=ui.add_enabled(can,Button::new("Apply to beat"));
            self.mark("beat-swing-apply",b.rect);
            if b.on_hover_text("Move every second sixteenth in every bar to this timing. Undo restores the performance.").clicked(){
                self.apply(Command::Beat(Edit::Swing{group:g.group,percent:self.beat.swing}));
            }
            if ui.available_width()>156.{
                hint(ui,if can{"New hits only"}else{"New offbeats follow swing"});
            }
        });
        hint(ui,"Right-click a drum or hit to tune  ·  Drag to draw or erase  ·  Shift to accent  ·  Alt-click to select");
    }
}
