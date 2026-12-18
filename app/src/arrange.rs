use super::ui::*;
use super::*;
use crate::project::Id;
use egui::{
    self, pos2, vec2, Align, Align2, Color32, DragValue, FontId, Layout, Pos2, Rect, RichText,
    Sense, Stroke as Line, StrokeKind, Ui,
};
const HEADER: f32 = 144.;
const RULER: f32 = 45.;
const HEIGHT: f32 = 77.;
pub(super) fn short(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_string()
    } else {
        format!(
            "{}…",
            text.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    }
}
use super::ruler::Ruler;
pub(super) fn draw_peaks(
    painter: &egui::Painter,
    rect: Rect,
    cache: &PeakBins,
    range: std::ops::Range<f64>,
    channel: Option<usize>,
    color: Color32,
) {
    draw_columns(painter, rect, cache, channel, color, |x| {
        let t = f64::from((x - rect.left()) / rect.width());
        range.start + (range.end - range.start) * t
    });
}
fn draw_columns(
    painter: &egui::Painter,
    rect: Rect,
    cache: &PeakBins,
    channel: Option<usize>,
    color: Color32,
    position: impl Fn(f32) -> f64,
) {
    if cache.is_empty() || !rect.is_positive() {
        return;
    }
    let scale = cache.len() as f64;
    let visible = rect.intersect(painter.clip_rect());
    if !visible.is_positive() {
        return;
    }
    // Cover the first and last sample even under the one-pixel border.
    let bin = |x: f32| (scale * position(x).clamp(0., 1.)) as usize;
    let left = visible.left().floor() as i32;
    let right = visible.right().ceil() as i32;
    let mut next = bin(if visible.left() <= rect.left() + 1.5 {
        rect.left()
    } else {
        left as f32
    });
    for x in left..right {
        let i = next;
        let j = bin(if x + 1 == right && visible.right() >= rect.right() - 1.5 {
            rect.right()
        } else {
            (x + 1) as f32
        });
        next = j;
        let mut v = [0f32; 2];
        for pair in &cache[i.min(cache.len() - 1)..(j + 1).min(cache.len())] {
            if let Some(which) = channel {
                v[0] = v[0].min(pair[which * 2]);
                v[1] = v[1].max(pair[which * 2 + 1]);
            } else {
                v[0] = v[0].min(pair[0]).min(pair[2]);
                v[1] = v[1].max(pair[1]).max(pair[3]);
            }
        }
        let h = rect.height() * 0.49;
        let mid = rect.center().y;
        painter.vline(
            x as f32,
            mid - h * v[1].min(1.) - 0.5..=mid - h * v[0].max(-1.) + 0.5,
            Line::new(1.0_f32, color),
        );
    }
}
fn one_line(
    painter: &egui::Painter,
    at: Pos2,
    width: f32,
    label: String,
    size: f32,
    color: Color32,
) {
    if width < 12. {
        return;
    }
    let mut job =
        egui::text::LayoutJob::simple_singleline(label, FontId::proportional(size), color);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(at, galley, color);
}
pub(super) fn miniature(
    painter: &egui::Painter,
    rect: Rect,
    peaks: &mut Peaks,
    p: &Project,
    b: &Block,
    c: &Placement,
    col: Color32,
) {
    ClipArt {
        p,
        peaks,
        ruler: None,
    }
    .paint(painter, rect, b, c, col)
}
struct ClipArt<'a> {
    p: &'a Project,
    peaks: &'a mut Peaks,
    ruler: Option<Ruler<'a>>,
}
impl ClipArt<'_> {
    fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        b: &Block,
        c: &Placement,
        col: Color32,
    ) {
        let p = self.p;
        if rect.width() < 5. || rect.height() < 2. {
            return;
        }
        let visible = painter.clip_rect().intersect(rect);
        if !visible.is_positive() {
            return;
        }
        let painter = painter.with_clip_rect(visible);
        match &b.kind {
            Kind::Audio {
                source,
                from,
                to,
                channels,
                ..
            } => {
                let total = p.media[source].frames as f64;
                let dur = b.audio_frames(p).unwrap_or(1).max(1);
                let pos =
                    |f: u64| (*from as f64 + (*to - *from) as f64 * f as f64 / dur as f64) / total;
                let region = pos(c.offset)..pos(c.offset + c.span.unwrap_or(dur - c.offset));
                let key = self
                    .peaks
                    .request(b.input_source().unwrap_or(source), channels);
                let Some(cache) = self.peaks.values.get(&key) else {
                    painter.hline(rect.x_range(), rect.center().y, Line::new(1.0_f32, col));
                    return;
                };
                if let Some(axis) = self.ruler {
                    let start = p.start(c);
                    let frames = start..start + c.span.unwrap_or(dur - c.offset);
                    let actual = Rect::from_min_max(
                        pos2(axis.x(start), rect.top()),
                        pos2(axis.x(frames.end), rect.bottom()),
                    );
                    draw_columns(&painter, actual, &cache.bins, None, col, |x| {
                        axis.source(x, frames.clone(), region.clone())
                    });
                } else {
                    // Punch and comp lanes already use a linear sample ruler.
                    draw_peaks(&painter, rect, &cache.bins, region, None, col);
                }
            }
            Kind::Notes { notes, .. } => {
                let low = notes
                    .iter()
                    .map(|n| n.key)
                    .min()
                    .unwrap_or(60)
                    .saturating_sub(2);
                let high = notes
                    .iter()
                    .map(|n| n.key)
                    .max()
                    .unwrap_or(72)
                    .saturating_add(2);
                let width = rect.width() / c.span.unwrap_or(b.length - c.offset) as f32;
                for n in notes {
                    let y =
                        rect.bottom() - rect.height() * (n.key - low) as f32 / (high - low) as f32;
                    let start = n.at.max(c.offset);
                    let end = (n.at + n.len).min(c.offset + c.span.unwrap_or(b.length - c.offset));
                    if end <= start {
                        continue;
                    }
                    let x = self.ruler.map_or_else(
                        || rect.left() + width * (start - c.offset) as f32,
                        |axis| axis.at_tick(c.at + start - c.offset),
                    );
                    let len = self.ruler.map_or(width * (end - start) as f32, |axis| {
                        axis.at_tick(c.at + end - c.offset) - x
                    });
                    if x > visible.right() || x + len < visible.left() {
                        continue;
                    }
                    painter.rect_filled(
                        Rect::from_min_size(pos2(x, y), vec2((len - 1.).max(1.), 2.5)),
                        0.5,
                        col,
                    );
                }
            }
            Kind::Group { tracks } => {
                // Show what the group contains. Keep the strips aligned to this
                // occurrence and stop expanding once individual marks no longer fit.
                let h = rect.height() / tracks.len().clamp(1, 15) as f32;
                let width =
                    rect.width() / (p.visible_ticks(c).1.saturating_sub(c.at).max(1)) as f32;
                for (i, t) in tracks.iter().enumerate().take(15) {
                    for child in &t.clips {
                        let resolved = c.child(child);
                        let (a, end) = p.visible_ticks(&resolved);
                        let x = self.ruler.map_or_else(
                            || rect.left() + (a as f64 - c.at as f64) as f32 * width,
                            |axis| axis.at_tick(a),
                        );
                        let len = self
                            .ruler
                            .map_or((end - a) as f32 * width, |axis| axis.at_tick(end) - x);
                        let child_rect = Rect::from_min_size(
                            pos2(x, rect.top() + h * i as f32),
                            vec2(len.max(1.), (h - 1.).max(1.)),
                        );
                        if !child_rect.intersects(visible) {
                            continue;
                        }
                        let block = &p.blocks[&child.block];
                        let color = if child.mute || t.mix.mute || col == MUTED {
                            MUTED
                        } else {
                            tint(block)
                        };
                        if h < 6. || child_rect.width() < 9. {
                            painter.rect_filled(child_rect, 1., color);
                        } else {
                            painter.rect_filled(child_rect, 1., color.gamma_multiply(0.14));
                            self.paint(&painter, child_rect, block, &resolved, color);
                        }
                    }
                }
            }
        }
    }
}
// egui can receive all the events for a quick drag before it has
// reported drag_started. Use the button coordinates for both ends.
fn primary_position(ui: &Ui, down: bool) -> Option<Pos2> {
    ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed,
                pos,
                ..
            } if *pressed == down => Some(*pos),
            _ => None,
        })
    })
}

fn drag_cancelled(ui: &Ui) -> bool {
    !ui.is_enabled()
        || ui.input(|i| {
            !i.focused
                || i.key_pressed(egui::Key::Escape)
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::PointerGone | egui::Event::WindowFocused(false)
                    )
                })
        })
}

fn drag_press(ui: &Ui) -> Option<Pos2> {
    primary_position(ui, true).filter(|p| {
        !drag_cancelled(ui)
            && !ui.ctx().memory(|m| m.any_popup_open())
            && ui
                .ctx()
                .layer_id_at(*p)
                .is_some_and(|layer| layer == ui.layer_id() || layer.order == egui::Order::Tooltip)
    })
}

#[derive(Clone, Copy)]
struct Lane {
    id: Id,
    region: Rect,
}
impl Studio {
    pub(super) fn bin(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Blocks").size(19.).strong());
            ui.label(RichText::new(self.session.p.blocks.len().to_string()).color(MUTED));
        });
        ui.add_space(5.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().button_padding.x = 7.;
            let compact = ui.available_width() < 186.;
            let new = primary(ui, if compact { "Pattern" } else { "+ Pattern" }, MINT);
            self.mark("new-pattern", new.rect);
            if new.clicked() {
                self.new_pattern()
            }
            let beat = primary(ui, if compact { "Beat" } else { "+ Beat" }, LILAC);
            self.mark("new-beat", beat.rect);
            if beat
                .on_hover_text("Draw a beat on a blank drum grid")
                .clicked()
            {
                self.new_beat()
            }
            if ui
                .button("Import")
                .on_hover_text("Import audio without changing the timeline")
                .clicked()
            {
                self.pick_audio()
            }
        });
        self.drafts_button(ui);
        if !self.session.p.blocks.is_empty() {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Find a block")
                    .desired_width(f32::INFINITY),
            );
            self.mark("block-search", search.rect);
        }
        ui.separator();
        let mut ids = self
            .session
            .p
            .blocks
            .values()
            .filter(|b| b.name.to_lowercase().contains(&self.search.to_lowercase()))
            .map(|b| b.id)
            .rev()
            .collect::<Vec<_>>();
        // Keep the last beat above the individual patterns created while drawing.
        if let Some(pin) = self.beat.pin(self.session.p.id) {
            if let Some(index) = ids.iter().position(|&id| id == pin) {
                ids[..=index].rotate_right(1);
            }
        }
        if ids.is_empty() {
            ui.add_space(11.);
            overline(ui, "YOUR SOUNDS");
            hint(
                ui,
                if self.session.p.blocks.is_empty() {
                    "Record a line, draw some notes or import audio."
                } else {
                    "No matching blocks."
                },
            );
            ui.add_space(6.);
            hint(
                ui,
                "Drag a block onto the timeline to reuse it. Double-click to edit.",
            );
            return;
        }
        // Reserve the action row before selection. A first click must never
        // move a Place or Hear button under a pending second click.
        {
            ui.horizontal(|ui| {
                if self.focus == 0 {
                    ui.disable()
                }
                if ui.button("Edit").clicked() {
                    self.edit(self.focus)
                }
                if ui
                    .button("Place")
                    .on_hover_text("Place at the cursor on the selected track")
                    .clicked()
                {
                    self.add_at_cursor()
                }
                if ui.button("Hear").clicked() {
                    if let Some(b) = self.session.p.blocks.get(&self.focus).cloned() {
                        self.preview(b, None)
                    }
                }
            });
        }
        let counts = self.session.p.usage();
        // Only the Arrange viewport owns timeline drops. Remember the
        // visible row at press time, even if the pointer has already left it.
        let press = drag_press(ui).filter(|_| self.page == Page::Arrange);
        egui::ScrollArea::vertical().id_salt("library").show_rows(
            ui,
            56.,
            ids.len(),
            |ui, range| {
                for i in range {
                    let id = ids[i];
                    let Some(b) = self.session.p.blocks.get(&id) else {
                        continue;
                    };
                    let (r, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 56.),
                        Sense::click_and_drag(),
                    );
                    let painter = ui.painter_at(r);
                    let color = tint(b);
                    let is_selected = self.focus == id;
                    painter.rect_filled(
                        r,
                        6.,
                        if is_selected {
                            color.gamma_multiply(0.17)
                        } else if response.hovered() {
                            TILE
                        } else {
                            ROW
                        },
                    );
                    if is_selected {
                        painter.rect_stroke(r, 6., Line::new(1.0_f32, color), StrokeKind::Inside);
                    }
                    painter.rect_filled(
                        Rect::from_min_size(r.min + vec2(6., 8.), vec2(3., 40.)),
                        2.,
                        color,
                    );
                    let origin = r.min + vec2(16., 9.);
                    painter.text(
                        origin,
                        Align2::LEFT_TOP,
                        short(&b.name, ((r.width() - 23.) / 7.6) as usize),
                        FontId::proportional(14.5),
                        TEXT,
                    );
                    let kind = match &b.kind {
                        Kind::Notes { notes, .. } => plural(notes.len(), "note"),
                        Kind::Audio { source, .. }
                            if matches!(self.session.p.media[source].data, Content::Offline)
                                || matches!(
                                    self.session.p.media[b.input_source().unwrap_or(source)].data,
                                    Content::Offline
                                ) =>
                        {
                            "Offline audio".into()
                        }
                        Kind::Audio {
                            source, channels, ..
                        } => {
                            let kind = if self.session.p.media[source].channels == 1 {
                                "Mono"
                            } else {
                                channels.layout.label()
                            };
                            format!(
                                "{} · {:.1}s",
                                kind,
                                b.audio_frames(&self.session.p).unwrap_or(0) as f32 / RATE as f32
                            )
                        }
                        Kind::Group { tracks } => {
                            format!("Group · {}", plural(tracks.len(), "track"))
                        }
                    };
                    painter.text(
                        origin + vec2(0., 22.),
                        Align2::LEFT_TOP,
                        kind,
                        FontId::proportional(12.),
                        color,
                    );
                    let count = counts.get(&id).copied().unwrap_or_default();
                    if count > 0 {
                        painter.text(
                            r.right_bottom() - vec2(9., 10.),
                            Align2::RIGHT_BOTTOM,
                            format!("×{count}"),
                            FontId::monospace(11.),
                            MUTED,
                        );
                    }
                    self.mark(format!("bin-{id}"), r);
                    if press.is_some_and(|p| response.interact_rect.contains(p)) {
                        self.drag = Some(Drag::Block(id));
                    }
                    if response.drag_started_by(egui::PointerButton::Primary)
                        && matches!(self.drag, Some(Drag::Block(found)) if found == id)
                    {
                        self.select_block(id);
                    }
                    if response.clicked() {
                        if self.same_target(id, ui.input(|i| i.time)) {
                            self.edit(id)
                        } else {
                            self.select_block(id)
                        }
                    }
                    response.on_hover_cursor(egui::CursorIcon::Grab);
                }
            },
        );
    }
    fn visible_extent(&self) -> u64 {
        let duration = self.view.length(&self.session.p);
        if !self.view.volume {
            return duration;
        }
        self.lane_end().map_or(duration, |at| duration.max(at))
    }
    fn breadcrumb(&mut self, ui: &mut Ui) {
        let scope = self.scope();
        // Use the lane below the toolbar, independent of breadcrumb width.
        let lane_width = (ui.available_width().max(340.) - HEADER - 12.).max(1.);
        ui.horizontal(|ui| {
            if scope == 0 {
                ui.label(RichText::new("Arrangement").strong().size(19.));
            } else {
                let compact = ui.available_width() < 850.;
                let back = ui
                    .button("Back")
                    .on_hover_text("Go up one level (Alt+Left)");
                self.mark("back", back.rect);
                if back.clicked() {
                    self.back();
                    return;
                }
                let song = ui
                    .link("Song")
                    .on_hover_text("Return to the main arrangement");
                self.mark("breadcrumb-song", song.rect);
                if song.clicked() && !self.recording() {
                    while !self.parents.is_empty() {
                        self.back();
                    }
                    return;
                }
                let names: Vec<_> = self
                    .parents
                    .iter()
                    .filter_map(|v| self.session.p.blocks.get(&v.scope).map(|b| b.name.clone()))
                    .collect();
                if let Some(parent) = names.last() {
                    hint(ui, if names.len() > 1 { "/ … /" } else { "/" });
                    let b = ui
                        .link(short(parent, if compact { 11 } else { 19 }))
                        .on_hover_text(names.join(" / "));
                    self.mark("breadcrumb-parent", b.rect);
                    if b.clicked() {
                        self.back();
                        return;
                    }
                }
                hint(ui, "/");
                let name = &self.session.p.blocks[&scope].name;
                let b = ui
                    .colored_label(LILAC, short(name, if compact { 12 } else { 22 }))
                    .on_hover_text(name);
                self.mark("breadcrumb-current", b.rect);
                if crate::beats::Grid::read(&self.session.p, scope).is_ok() {
                    let button = pill(ui, "Beat grid", false, LILAC);
                    self.mark("beat-grid", button.rect);
                    if button
                        .on_hover_text("Edit this group as drum steps")
                        .clicked()
                    {
                        self.open_beat(scope);
                    }
                }
                if ui.available_width() > 420. {
                    hint(ui, usage_label(self.session.p.uses(scope)));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let new = ui.button("+ Track");
                self.mark("new-track", new.rect);
                if new.clicked() {
                    self.new_track();
                }
                let fit = ui.button("Fit");
                self.mark("fit", fit.rect);
                if fit.on_hover_text("Show the whole arrangement").clicked() {
                    self.zoom = (lane_width * PPQ as f32 / self.visible_extent().max(BAR) as f32)
                        .clamp(0.05, 220.);
                    self.view.first = 0;
                }
                let available = self
                    .session
                    .p
                    .tracks_in(self.scope())
                    .is_some_and(|rows| !rows.is_empty());
                if available {
                    let b = pill(ui, "Automation", self.view.volume, LILAC);
                    self.mark("track-volume", b.rect);
                    if b.on_hover_text("Draw volume, pan or delay send on the selected track (A)")
                        .clicked()
                    {
                        self.toggle_volume()
                    }
                }
                if available || self.view.cycle.span.is_some() || (scope == 0 && !self.session.p.regions().is_empty()) {
                    let b=pill(ui,"Ranges",self.view.cycle.open,LILAC);
                    self.mark("cycle-panel",b.rect);
                    if b.on_hover_text("Loop a passage or recall a saved range. Drag the ruler or use Ctrl+L on clips.").clicked(){
                        if self.view.cycle.open { self.view.cycle.open=false; }else{self.open_ranges();}
                    }
                }
                if ui.available_width() > 256. {
                    hint(
                        ui,
                        if self.view.volume {
                            "Select a different track to switch lanes"
                        } else if self.selected().len() == 1 {
                            "Drag edges to trim  ·  Triangles fade"
                        } else {
                            "Drag to place  ·  Double-click to edit"
                        },
                    )
                }
            });
        });
    }
    fn punch_button(&mut self, ui: &mut Ui, id: Id) -> bool {
        let punch = ui
            .button("Punch in")
            .on_hover_text("Record another version of part of this clip. Keep the original.");
        self.mark("punch-open", punch.rect);
        if punch.clicked() {
            self.start_punch(Some(id));
        }
        punch.clicked()
    }
    fn inspector(&mut self, ui: &mut Ui) {
        let Some(id) = self.selected().first().copied() else {
            return;
        };
        let count = self.selected().len();
        let Some(mut c) = self.session.p.clip(id).cloned() else {
            return;
        };
        let b = &self.session.p.blocks[&c.block];
        let name = short(&b.name, 22);
        let natural = b.audio_frames(&self.session.p).unwrap_or(b.length);
        let group = matches!(&b.kind, Kind::Group { .. });
        let audio = b.is_audio();
        let uses = self.session.p.uses(c.block);
        let orig = c.clone();
        let title = if count == 1 {
            format!("{name}   /   {}", usage_label(uses))
        } else {
            format!("{count} selected")
        };
        let compact = audio && self.scope() == 0 && count == 1 && ui.available_width() < 855.;
        let summary = if compact {
            format!(
                "{}{}",
                short(&name, 12),
                if uses > 1 { " link" } else { "" }
            )
        } else {
            title.clone()
        };
        let mut action = false;
        ui.horizontal_wrapped(|ui| {
            if compact{ui.spacing_mut().item_spacing.x=4.;}
            ui.label(RichText::new(summary).strong().color(MINT)).on_hover_text(&title);
            if count == 1 {
                if ui.button("Edit").clicked() {
                    self.edit(c.block);
                    action = true
                }
                for (label, deep) in [("Linked Copy", false), ("Deep Copy", true)] {
                    let button = ui.button(label);
                    self.mark(label, button.rect);
                    if button.clicked() {
                        if deep && ui.input(|i|i.modifiers.shift){self.replace_with_fork()}else{self.copy_selected(deep);}
                        action = true
                    }
                    if deep{button.on_hover_text("Create independent editable content on a new track. Shift-click to replace this placement in the same undo step.");}
                    else{button.on_hover_text("Another placement sharing this editable block.");}
                }
            }
            if self.scope()==0 && audio {
                let edit=ui.button("Comp takes").on_hover_text("Keep the best phrases from overlapping audio clips. Shift-click to select alternatives first.");
                self.mark("comp-open",edit.rect);
                if edit.clicked(){ self.open_comp(); action=true; }
                if count==1 && !compact && self.punch_button(ui,id){action=true;}
            }
            let btn = ui.button("Group");
            self.mark("group", btn.rect);
            if btn.clicked() {
                self.group_selected();
                action = true
            }
            if count == 1 {
                if ui
                    .button("Bounce")
                    .on_hover_text("Render to a new audio block without replacing this placement")
                    .clicked()
                {
                    self.bounce();
                    action = true
                }
                if !group && ui.button("Split").clicked() {
                    self.split();
                    action = true
                }
            }
            let label=if count==1{"Remove".to_owned()}else{format!("Remove {count}")};
            let remove=ui.button(label).on_hover_text("Remove all selected placements, including any outside the view. Keep the source blocks.");
            self.mark("clip-remove",remove.rect);
            if remove.clicked(){
                self.remove_selected();
                action = true
            }
        });
        if action {
            return;
        }
        if count > 1 {
            ui.horizontal(|ui| {
                hint(ui, "Group name");
                ui.text_edit_singleline(&mut self.group_name);
            });
            return;
        }
        let mut precise = None;
        ui.horizontal_wrapped(|ui| {
            if audio && self.scope() == 0 {
                let now = self.session.p.start(&c);
                let mut frame = now;
                let max = self.session.p.frame(END);
                hint(ui, "Start frame");
                let at = ui.add(
                    DragValue::new(&mut frame)
                        .range(0..=max)
                        .speed(1.)
                        .update_while_editing(false),
                );
                self.mark("audio-start", at.rect);
                at.on_hover_text(format!(
                    "{} at 48 kHz. Type a frame number or drag to adjust without snapping.",
                    editor::source_time(now, RATE)
                ));
                let step = if ui.input(|i| i.modifiers.shift) {
                    48
                } else {
                    1
                };
                let left = ui.small_button("−");
                self.mark("audio-earlier", left.rect);
                if left
                    .on_hover_text("One frame earlier. Hold Shift for 1 ms.")
                    .clicked()
                {
                    frame = frame.saturating_sub(step)
                }
                let right = ui.small_button("+");
                self.mark("audio-later", right.rect);
                if right
                    .on_hover_text("One frame later. Hold Shift for 1 ms.")
                    .clicked()
                {
                    frame = (frame + step).min(max)
                }
                if frame != now {
                    precise = Some(frame)
                }
                if compact {
                    self.punch_button(ui, id);
                }
            } else {
                hint(ui, if audio { "Time lock" } else { "Beat lock" });
                ui.add(
                    DragValue::new(&mut c.at)
                        .range(0..=END)
                        .speed(12.)
                        .prefix("Tick "),
                );
            }
            ui.add(
                DragValue::new(&mut c.gain)
                    .range(-90.0..=24.)
                    .speed(0.2)
                    .suffix(" dB"),
            );
            ui.add(
                DragValue::new(&mut c.pan)
                    .range(-1.0..=1.)
                    .speed(0.01)
                    .max_decimals(2)
                    .prefix("Pan "),
            );
            ui.checkbox(&mut c.mute, "Mute");
            let mut fi = c.fade_in as f32 / 48.;
            let mut fo = c.fade_out as f32 / 48.;
            if ui
                .add(
                    DragValue::new(&mut fi)
                        .range(0.0..=30000.)
                        .prefix("In ")
                        .suffix(" ms"),
                )
                .changed()
            {
                c.fade_in = (fi * 48.).round() as u32
            }
            if ui
                .add(
                    DragValue::new(&mut fo)
                        .range(0.0..=30000.)
                        .prefix("Out ")
                        .suffix(" ms"),
                )
                .changed()
            {
                c.fade_out = (fo * 48.).round() as u32
            }
        });
        ui.horizontal_wrapped(|ui| {
            if !group {
                hint(ui, if audio { "Frames" } else { "Ticks" });
                if ui
                    .add(
                        DragValue::new(&mut c.offset)
                            .range(0..=natural - 1)
                            .speed(if audio { 48. } else { 10. })
                            .prefix("Offset "),
                    )
                    .on_hover_text("Change which part of the source starts here. To keep the end in place, drag the left clip edge or press [ at the playhead.")
                    .changed()
                {
                    c.span = c.span.map(|s| s.min(natural - c.offset));
                }
                let mut span = c.span.unwrap_or(natural - c.offset);
                if ui
                    .add(
                        DragValue::new(&mut span)
                            .range(1..=natural - c.offset)
                            .speed(if audio { 48. } else { 10. })
                            .prefix("Length "),
                    )
                    .changed()
                {
                    c.span = Some(span)
                }
                if ui.button("Full").clicked() {
                    c.offset = 0;
                    c.span = None
                }
                if !audio {self.performance_button(ui,playing_ui::Target::Clip(id),!c.playing.empty());}
            }
            if self.focus != 0
                && self.focus != c.block
                && ui.button("Replace with selected block").clicked()
            {
                self.apply(Command::Replace {
                    clip: id,
                    block: self.focus,
                });
                action = true;
            }
            if audio {
                let actual = self.view.ticks(&self.session.p, &c).0;
                if self.scope() == 0 {
                    hint(
                        ui,
                        format!(
                            "Time lock   {}   /   {}",
                            editor::source_time(self.session.p.start(&orig), RATE),
                            bars(actual)
                        ),
                    )
                } else if actual != orig.at {
                    hint(ui, format!("Locked at {}", bars(actual)))
                }
            }
        });
        if !action {
            if let Some(frame) = precise {
                self.apply(Command::AudioStart { clip: id, frame });
            } else if c != orig {
                self.apply(Command::Adjust(c));
            }
        }
    }

    pub(super) fn arrange(&mut self, ui: &mut Ui) {
        self.breadcrumb(ui);
        let scope = self.scope();
        let occupied = !self.selected().is_empty();
        // Keep the clicked row in place between the two clicks of a double-click.
        let populated = self
            .session
            .p
            .tracks_in(scope)
            .is_some_and(|tracks| tracks.iter().any(|t| !t.clips.is_empty()));
        let reserved = if self.view.cycle.open {
            (ui.available_height() * 0.40).clamp(155., 190.)
        } else if self.view.volume {
            (ui.available_height() * 0.37).clamp(163., 231.)
        } else if populated {
            (ui.available_height() * 0.32).clamp(115., 164.)
        } else {
            0.
        };
        let width = ui.available_width().max(340.);
        let height = (ui.available_height() - reserved - 47.).max(145.);
        let rows = ((height - RULER) / HEIGHT).floor().max(1.) as usize;
        let (all, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        self.mark("arrange-canvas", all);
        let x = all.left() + HEADER;
        let scroll = self.zoom;
        let span = ((width - HEADER) * PPQ as f32 / scroll).ceil() as u64;
        let context = (span / 4).min(BAR);
        if std::mem::take(&mut self.view.reveal_cursor)
            && !(self.view.first..self.view.first + span).contains(&self.view.cursor)
        {
            self.view.first = self.view.cursor.saturating_sub(context);
        }
        let left = self.view.first;
        let clock = crate::automation::Clock::new(&self.session.p);
        let axis = Ruler::new(&clock, x, self.view.at + left, scroll);
        let pixel = |t: u64| x + (t as f64 - left as f64) as f32 * scroll / PPQ as f32;
        let snap = self.snap.max(1);
        let to_tick = |pos: f32| {
            let raw = left + (((pos - x).max(0.) * PPQ as f32 / scroll).round() as u64);
            ((raw + snap / 2) / snap * snap).min(END)
        };
        let end = left + span;
        if let Some(track) = self.view.reveal.take() {
            if let Some(i) = self
                .session
                .p
                .tracks_in(scope)
                .and_then(|v| v.iter().position(|t| t.id == track))
            {
                self.view.row = self.view.row.clamp((i + 1).saturating_sub(rows), i);
            }
        }
        let first = self.view.row;
        let canvas = ui.painter_at(all);
        canvas.rect_filled(all, 6., ROW);
        let rect = Rect::from_min_max(pos2(x, all.top()), all.max);
        let painter = canvas.with_clip_rect(rect);
        let tracks = self.session.p.tracks_in(scope).unwrap_or_default();
        let count = tracks.len();
        let mut lanes = vec![];
        let mut clips = vec![];
        let mut hits = vec![];
        let mut markers = vec![];
        let mut handles = Vec::<edge_ui::Grip>::new();
        let live_drag = self.edge.is_some();
        let can_edit =
            ui.is_enabled() && !self.view.volume && !self.recording() && self.selected().len() == 1;
        let use_counts = self.session.p.usage();
        canvas.text(
            all.min + vec2(11., 8.),
            Align2::LEFT_TOP,
            "TRACKS",
            FontId::proportional(11.),
            MUTED,
        );
        canvas.text(
            all.min + vec2(11., 25.),
            Align2::LEFT_TOP,
            if scope == 0 {
                "Song tempo"
            } else if use_counts.get(&scope).copied().unwrap_or_default() > 1 {
                "Linked group"
            } else {
                "Group tracks"
            },
            FontId::proportional(12.),
            if scope == 0 { GOLD } else { LILAC },
        );
        for row in 0..rows {
            let y = all.top() + RULER + row as f32 * HEIGHT;
            let lane = Rect::from_min_size(pos2(x, y), vec2(width - HEADER, HEIGHT));
            let header = Rect::from_min_size(pos2(all.left(), y), vec2(HEADER, HEIGHT));
            let track = tracks.get(first + row);
            let id = track.map_or(0, |t| t.id);
            lanes.push(Lane { id, region: lane });
            hits.push((format!("drop-{id}"), lane));
            painter.rect_filled(
                lane,
                0.,
                if row % 2 == 0 {
                    Color32::from_rgb(22, 27, 34)
                } else {
                    Color32::from_rgb(26, 32, 40)
                },
            );
            canvas.rect_filled(
                header,
                0.,
                if id == self.view.track && id != 0 {
                    TILE
                } else {
                    PANEL
                },
            );
            canvas.hline(all.x_range(), y, Line::new(1.0_f32, EDGE));
            if let Some(t) = track {
                let mix = t.mix;
                if !t.volume.empty() || !t.motion.empty() {
                    let ready = t.volume.active() || t.motion.active();
                    canvas.circle_filled(
                        header.min + vec2(134., 51.),
                        3.,
                        if ready { LILAC } else { MUTED },
                    );
                }
                let accent = t
                    .clips
                    .first()
                    .map_or(MUTED, |c| tint(&self.session.p.blocks[&c.block]));
                canvas.rect_filled(
                    Rect::from_min_size(header.min + vec2(1., 6.), vec2(3., HEIGHT - 12.)),
                    1.,
                    accent,
                );
                one_line(
                    &canvas,
                    header.min + vec2(11., 10.),
                    header.width() - 18.,
                    format!("{:02}   {}", first + row + 1, t.name),
                    14.,
                    TEXT,
                );
                for (i, (button, on, color)) in [("M", mix.mute, CORAL), ("S", mix.solo, GOLD)]
                    .into_iter()
                    .enumerate()
                {
                    let r = Rect::from_min_size(
                        header.min + vec2(11. + i as f32 * 32., 38.),
                        vec2(27., 25.),
                    );
                    canvas.rect_filled(r, 4., if on { color } else { TILE });
                    canvas.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        button,
                        FontId::proportional(13.),
                        if on { BASE } else { MUTED },
                    );
                }
                canvas.text(
                    header.min + vec2(80., 51.),
                    Align2::LEFT_CENTER,
                    format!("{:.1} dB", t.mix.db),
                    FontId::monospace(10.5),
                    MUTED,
                );
            } else {
                canvas.text(
                    header.min + vec2(10., HEIGHT / 2.),
                    Align2::LEFT_CENTER,
                    if row + first == count {
                        "+ New track"
                    } else {
                        "·"
                    },
                    FontId::proportional(13.),
                    MUTED,
                );
            }
        }
        let stride = if scroll >= 24. {
            PPQ
        } else if scroll >= 6. {
            BAR
        } else {
            BAR * (28. / (scroll * 4.)).ceil() as u64
        };
        for tick in (left / stride * stride..=end).step_by(stride as usize) {
            let pos = pixel(tick);
            let bar = tick % BAR == 0;
            painter.vline(
                pos,
                rect.top()..=rect.bottom(),
                Line::new(
                    1.0_f32,
                    if bar {
                        EDGE
                    } else {
                        Color32::from_rgb(36, 43, 52)
                    },
                ),
            );
            if bar {
                painter.text(
                    pos2(pos + 5., rect.top() + 5.),
                    Align2::LEFT_TOP,
                    format!("{}", tick / BAR + 1),
                    FontId::monospace(12.),
                    TEXT,
                );
            }
        }
        if scope == 0 {
            for point in &self.session.p.tempos {
                if point.at < left || point.at > end {
                    continue;
                }
                let px = pixel(point.at);
                let tag = Rect::from_min_size(pos2(px, all.top() + 23.), vec2(60., 21.));
                markers.push((point.at, tag));
                painter.text(
                    tag.left_center() + vec2(5., 0.),
                    Align2::LEFT_CENTER,
                    format!("{:.1}", point.bpm as f32 / 1000.),
                    FontId::proportional(12.),
                    GOLD,
                );
                painter.vline(
                    px,
                    tag.top()..=rect.bottom(),
                    Line::new(1.0_f32, GOLD.gamma_multiply(0.38)),
                );
            }
        }
        for (lane, t) in lanes.iter().zip(tracks.iter().skip(first)) {
            for c in &t.clips {
                let (a, b) = self.view.ticks(&self.session.p, c);
                if b <= left || a >= end {
                    continue;
                }
                let block = &self.session.p.blocks[&c.block];
                let picked = self.selected().contains(&c.id);
                let col = if c.mute || t.mix.mute {
                    MUTED
                } else {
                    tint(block)
                };
                let r = Rect::from_min_max(
                    pos2(pixel(a) + 1., lane.region.top() + 5.),
                    pos2(
                        (pixel(b) - 1.).max(pixel(a) + 5.),
                        lane.region.bottom() - 5.,
                    ),
                );
                let visible = r.intersect(rect);
                let art = painter.with_clip_rect(visible);
                art.rect_filled(r, 5., ROW);
                art.rect_filled(r, 5., col.gamma_multiply(if picked { 0.31 } else { 0.15 }));
                art.rect_stroke(
                    r,
                    5.,
                    Line::new(
                        if picked { 2.0_f32 } else { 1.0_f32 },
                        if picked {
                            TEXT
                        } else {
                            col.gamma_multiply(0.6)
                        },
                    ),
                    StrokeKind::Inside,
                );
                let status = if c.mute {
                    "Muted  ·  "
                } else if t.mix.mute {
                    "Track muted  ·  "
                } else {
                    ""
                };
                let linked = if use_counts.get(&block.id).copied().unwrap_or(0) > 1 {
                    "   linked"
                } else {
                    ""
                };
                let caption = format!("{status}{}{linked}", block.name);
                let marked = !c.playing.empty();
                if marked {
                    let center = visible.left_top() + vec2(8., 13.);
                    art.circle_filled(center, 3.4, LILAC);
                    hits.push((format!("clip-touch-{}", c.id), visible));
                }
                one_line(
                    &art,
                    visible.min + vec2(if marked { 16. } else { 7. }, 6.),
                    visible.width() - if marked { 21. } else { 12. },
                    caption,
                    13.,
                    col,
                );
                if c.mute && visible.width() > 62. {
                    hits.push((format!("clip-muted-{}", c.id), visible));
                }
                let occurrence = self.view.resolve(&self.session.p, c);
                ClipArt {
                    p: &self.session.p,
                    peaks: &mut self.peaks,
                    ruler: Some(axis),
                }
                .paint(
                    &art,
                    Rect::from_min_max(
                        pos2(pixel(a), r.top() + 25.),
                        pos2(pixel(b), r.bottom() - 7.),
                    ),
                    block,
                    &occurrence,
                    col,
                );
                let chosen = can_edit && picked;
                if (chosen && !live_drag)
                    || ((c.fade_in != 0 || c.fade_out != 0) && !(live_drag && picked))
                {
                    let bounds = edge_ui::Bounds::of(&self.session.p, &occurrence);
                    edge_ui::decorate(&art, r, axis, bounds, &occurrence, chosen, &mut handles);
                }
                clips.push((c.id, visible, a));
                hits.push((format!("clip-{}", c.id), visible));
            }
        }
        if count == 0 {
            // Overlay widgets must not move the parent layout cursor.
            let mut actions = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("first-actions")
                    .max_rect(rect),
            );
            let point = rect.center() + vec2(0., 5.);
            painter.text(
                point - vec2(0., 35.),
                Align2::CENTER_CENTER,
                if self.session.p.blocks.is_empty() {
                    "Start with a sound"
                } else {
                    "Drag a block here to start a track"
                },
                FontId::proportional(if width > 720. { 23. } else { 19. }),
                TEXT,
            );
            let gap = 8.;
            let size = vec2(((rect.width() - 42.) / 4.).clamp(92., 146.), 36.);
            for (i, (key, label, accent)) in [
                ("blank-record", "Record a line", CORAL),
                ("blank-pattern", "Draw a pattern", MINT),
                ("blank-beat", "Draw a beat", LILAC),
                ("blank-import", "Import audio", BLUE),
            ]
            .into_iter()
            .enumerate()
            {
                let center = point + vec2((i as f32 - 1.5) * (size.x + gap), 9.);
                let button = actions.put(
                    Rect::from_center_size(center, size),
                    egui::Button::new(RichText::new(label).strong().color(accent))
                        .fill(TILE)
                        .stroke(Line::new(1_f32, accent.gamma_multiply(0.62)))
                        .corner_radius(6.),
                );
                self.mark(key, button.rect);
                if i == 0
                    && !self.had_keyboard_focus
                    && self.session.p.blocks.is_empty()
                    && ui.input(|state| state.key_pressed(egui::Key::Tab) && !state.modifiers.shift)
                {
                    button.request_focus();
                }
                if button.has_focus() {
                    self.mark(format!("focus-{key}"), button.rect);
                    painter.rect_stroke(
                        button.rect.expand(3.),
                        8.,
                        Line::new(2_f32, TEXT),
                        StrokeKind::Outside,
                    );
                }
                if button.clicked() {
                    match key {
                        "blank-record" => {
                            self.prepare_vocal();
                        }
                        "blank-pattern" => self.new_pattern(),
                        "blank-beat" => self.new_beat(),
                        _ => self.pick_audio(),
                    }
                }
            }
            painter.text(
                point + vec2(0., 53.),
                Align2::CENTER_CENTER,
                "Create a reusable block, then drag it onto a track.",
                FontId::proportional(13.),
                MUTED,
            );
        }
        let ruler = Rect::from_min_size(rect.min, vec2(rect.width(), RULER));
        self.mark("timeline-ruler", ruler);
        self.cycle_layer(ui, &response, &painter, ruler, axis);
        let head = pixel(self.view.cursor);
        painter.vline(head, rect.y_range(), Line::new(1.5_f32, MINT));
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(head - 5., rect.top()),
                pos2(head + 5., rect.top()),
                pos2(head, rect.top() + 8.),
            ],
            MINT,
            Line::NONE,
        ));
        for (key, r) in hits {
            if self.silent {
                self.hits.entry(key).or_insert(r);
            }
        }
        if self.silent {
            for grip in &handles {
                self.mark(grip.key(), grip.area);
            }
        }
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let clip_at = |pos: Pos2| {
            clips
                .iter()
                .rev()
                .find(|(_, r, _)| r.contains(pos))
                .copied()
        };
        let grip_at = |pos: Pos2| {
            let owner = clip_at(pos)?.0;
            handles
                .iter()
                .find(|g| g.id == owner && g.area.contains(pos))
                .copied()
        };
        if response.hovered() && !response.dragged() {
            if let Some(grip) = pointer.and_then(grip_at) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                response.clone().on_hover_text(grip.hint());
            } else if let Some((id, _, _)) = pointer.and_then(clip_at) {
                if let Some(c) = self.session.p.clip(id) {
                    let b = &self.session.p.blocks[&c.block];
                    let note = if c.mute { "Muted clip  /  " } else { "" };
                    let uses = usage_label(use_counts.get(&c.block).copied().unwrap_or(0));
                    let performance = playing_ui::clip_description(b, c);
                    response.clone().on_hover_text(format!(
                        "{note}{}  /  {uses}\nDouble-click to edit. Shift-click to add to the selection.{performance}",
                        b.name
                    ));
                }
            }
        }
        // Only the release event fixes the drop point. Later moves only change hover.
        let release = primary_position(ui, false);
        if drag_cancelled(ui) || self.recording() {
            self.timeline_press = None;
            self.edge = None;
            self.drag = None;
        } else if self.drag.is_none() && self.edge.is_none() {
            // Save the origin until movement exceeds click slop. A quick press
            // and release may arrive together without a drag_started response.
            if let Some(origin) = drag_press(ui) {
                self.timeline_press = (response.interact_rect.contains(origin)
                    && clip_at(origin).is_some())
                .then_some(origin);
            }
            if let (Some(origin), Some(pos)) = (self.timeline_press, release.or(pointer)) {
                let threshold = ui.ctx().options(|o| o.input_options.max_click_dist);
                if origin.distance(pos) > threshold {
                    self.timeline_press = None;
                    if let Some(grip) = grip_at(origin) {
                        self.edge = Some(edge_ui::Draft::begin(self, grip, origin.x));
                    } else if let Some((id, _, a)) = clip_at(origin) {
                        self.drag = Some(Drag::Clip(id, to_tick(origin.x).saturating_sub(a)));
                        self.select_clip(id, false);
                    }
                }
            }
        }
        if let Some(pos) = release.or(pointer) {
            if self.edge.is_some() {
                self.edge_drag(ui, &painter, axis, pos);
            } else if let Some(drag) = self.drag {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                if let Some(lane) = lanes.iter().find(|l| l.region.contains(pos)) {
                    let (block, shift) = match drag {
                        Drag::Block(id) => (id, 0),
                        Drag::Clip(id, offset) => {
                            (self.session.p.clip(id).map_or(0, |c| c.block), offset)
                        }
                    };
                    let at = to_tick(pos.x).saturating_sub(shift);
                    if let Some(b) = self.session.p.blocks.get(&block) {
                        let mut preview = match drag {
                            Drag::Clip(id, _) => self.session.p.clip(id).unwrap().clone(),
                            _ => Placement::new(0, block, at),
                        };
                        preview.at = at + self.view.at;
                        preview.locks.clear();
                        let (_, end) = self.session.p.visible_ticks(&preview);
                        let z = Rect::from_min_size(
                            pos2(pixel(at), lane.region.top() + 5.),
                            vec2(
                                (pixel(end.saturating_sub(self.view.at)) - pixel(at)).max(16.),
                                HEIGHT - 10.,
                            ),
                        );
                        painter.rect_filled(z, 5., tint(b).gamma_multiply(0.4));
                        painter.rect_stroke(z, 5., Line::new(2.0_f32, TEXT), StrokeKind::Inside);
                        painter.text(
                            z.left_top() + vec2(6., 6.),
                            Align2::LEFT_TOP,
                            format!("{} · {}", b.name, bars(at)),
                            FontId::proportional(13.),
                            TEXT,
                        );
                    }
                    if release.is_some() {
                        self.put(drag, lane.id, at);
                        self.drag = None
                    }
                }
            } else if response.secondary_clicked()
                && ui.is_enabled()
                && !self.view.volume
                && !self.recording()
            {
                if let Some((id, _, _)) = clip_at(pos) {
                    if self.session.p.clip(id).is_some_and(|c| {
                        matches!(self.session.p.blocks[&c.block].kind, Kind::Notes { .. })
                    }) {
                        self.select_clip(id, false);
                        self.open_performance(ui, playing_ui::Target::Clip(id));
                    }
                }
            } else if response.clicked() || response.double_clicked() {
                if let Some((id, _, _)) = clip_at(pos) {
                    let multi = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                    self.select_clip(id, multi);
                    if !multi && self.same_target(id, ui.input(|i| i.time)) {
                        if let Some(c) = self.session.p.clip(id) {
                            self.edit(c.block)
                        }
                    }
                } else if pos.x < x {
                    if let Some(lane) = lanes.iter().find(|l| l.region.y_range().contains(pos.y)) {
                        self.view.automation_bus = None;
                        self.view.track = lane.id;
                        let dx = pos.x - all.left();
                        let dy = pos.y - lane.region.top();
                        if lane.id != 0 && (38.0..=63.).contains(&dy) && (10.0..=71.).contains(&dx)
                        {
                            if let Some(t) = self.session.p.track(lane.id) {
                                let mut mix = t.mix;
                                if dx < 41. {
                                    mix.mute = !mix.mute
                                } else {
                                    mix.solo = !mix.solo
                                }
                                self.apply(Command::Mix {
                                    track: lane.id,
                                    value: mix,
                                });
                            }
                        } else if lane.id == 0 {
                            if let Some(t) = self.apply(Command::Track {
                                scope,
                                name: format!("Track {}", count + 1),
                            }) {
                                self.view.track = t
                            }
                        }
                    }
                } else {
                    let target = markers
                        .iter()
                        .find(|m| m.1.contains(pos))
                        .map_or_else(|| to_tick(pos.x), |m| m.0);
                    self.seek_to(target);
                    if pos.y > all.top() + RULER {
                        self.view.selected.clear();
                        self.view.automation_bus = None;
                        self.view.track = lanes
                            .iter()
                            .find(|l| l.region.contains(pos))
                            .map_or(0, |l| l.id)
                    }
                }
            }
        }

        let max_row = (count + 1).saturating_sub(rows);
        if response.hovered() && self.edge.is_none() && self.cycle_drag.is_none() {
            let (wheel, shift, ctrl) =
                ui.input(|i| (i.raw_scroll_delta, i.modifiers.shift, i.modifiers.command));
            if ctrl && wheel.y != 0. {
                self.zoom = (self.zoom * (1. + wheel.y.signum() * 0.12)).clamp(0.05, 240.)
            } else if wheel.x != 0. || (shift && wheel.y != 0.) {
                // Positive zero has a positive sign. Shift alone must never
                // pan a scrolled timeline during a fine trim or a range drag.
                let d = if wheel.x != 0. { wheel.x } else { wheel.y }.signum() as i64;
                self.view.first =
                    (self.view.first as i64 - d * PPQ as i64).clamp(0, END as i64) as u64;
            } else if wheel.y != 0. {
                self.view.row =
                    (first as i64 - wheel.y.signum() as i64).clamp(0, max_row as i64) as usize;
            }
        }
        // The transport counts the effects tail, but there's no next page
        // of clips once the end of the arrangement is already on screen.
        if self.active()
            && self.transport != Transport::Preview
            && self.view.cursor >= end
            && (self.transport != Transport::Song || end < self.view.length(&self.session.p))
        {
            self.view.first = self.view.cursor.saturating_sub(context)
        }
        self.view.row = self.view.row.min(max_row);
        ui.horizontal(|ui| {
            if ui.small_button("<").clicked() {
                self.view.first = left.saturating_sub(BAR)
            }
            if ui.small_button(">").clicked() {
                self.view.first = (left + BAR).min(END)
            }
            let max = self
                .visible_extent()
                .max(32 * BAR)
                .max(left)
                .max(self.view.cursor);
            ui.spacing_mut().slider_width = (width - 304.).max(80.);
            let bar = ui.add(egui::Slider::new(&mut self.view.first, 0..=max).show_value(false));
            self.mark("arrange-scroll", bar.rect);
            if ui.small_button("Up").clicked() {
                self.view.row = first.saturating_sub(1)
            }
            if ui.small_button("Down").clicked() {
                self.view.row = (first + 1).min(max_row)
            }
            hint(ui, format!("Bar {}", self.view.first / BAR + 1));
        });
        if self.view.cycle.open {
            egui::ScrollArea::vertical()
                .id_salt("range-controls")
                .show(ui, |ui| {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.cycle_panel(ui);
                    });
                });
        } else if self.view.volume {
            self.volume_panel(ui, HEADER);
        } else if populated && !occupied {
            card().show(ui,|ui|{
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Clip controls").strong());
                hint(ui,"Select a clip for trim, fades, gain and copies. Double-click to edit its contents.");
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Select all clips").clicked(){
                        self.view.selected=self.session.p.tracks_in(scope).unwrap_or_default().iter().flat_map(|t|t.clips.iter().map(|c|c.id)).collect();
                    }
                    hint(ui,"Shift-click to group clips or comp overlapping takes.");
                });
            });
        } else if occupied {
            egui::ScrollArea::vertical()
                .id_salt("clip-settings")
                .show(ui, |ui| {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.inspector(ui);
                    });
                });
        }
    }
}
