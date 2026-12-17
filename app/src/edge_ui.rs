//! Direct manipulation of a selected placement. Keep all pointer movement
//! outside the project until a valid release commits one transaction.
use super::{ruler::Ruler, ui::*, *};
use crate::edges::{Change as Cut, Edit, MAX_FADE};
use egui::{pos2, vec2, Align2, Color32, FontId, Key, Painter, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Left,
    Right,
    In,
    Out,
}
impl Part {
    fn key(self) -> &'static str {
        match self {
            Self::Left => "trim-in",
            Self::Right => "trim-out",
            Self::In => "fade-in",
            Self::Out => "fade-out",
        }
    }
    fn fade(self) -> bool {
        matches!(self, Self::In | Self::Out)
    }
    fn leading(self) -> bool {
        matches!(self, Self::Left | Self::In)
    }
    fn title(self) -> &'static str {
        match self {
            Self::Left => "Trim start",
            Self::Right => "Trim end",
            Self::In => "Fade in",
            Self::Out => "Fade out",
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Grip {
    pub id: Id,
    part: Part,
    pub area: Rect,
    anchor: f32,
    clip: Rect,
}
impl Grip {
    pub fn key(self) -> String {
        format!("{}-{}", self.part.key(), self.id)
    }
    pub fn hint(self) -> String {
        let help = if self.part.fade() {
            "Drag to change the fade. Shift+[ or Shift+] fades to the playhead."
        } else {
            "Drag the edge. Hold Shift for free timing. [ or ] trims at the playhead."
        };
        format!("{}\n{help}", self.part.title())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    grip: Grip,
    start: f32,
    session: Id,
    revision: u64,
    scope: Id,
    first: u64,
    zoom: f32,
}
impl Draft {
    pub fn help(self) -> &'static str {
        if self.grip.part.fade() {
            "Drag to change the fade. Release to apply or press Esc to cancel."
        } else {
            "Hold Shift to trim freely. Release to apply or press Esc to cancel."
        }
    }
    pub fn begin(app: &Studio, grip: Grip, start: f32) -> Self {
        Self {
            grip,
            start,
            session: app.session.p.id,
            revision: app.session.rev,
            scope: app.scope(),
            first: app.view.first,
            zoom: app.zoom,
        }
    }
    fn valid(&self, app: &Studio) -> bool {
        app.session.rev == self.revision
            && app.session.p.id == self.session
            && app.scope() == self.scope
            && app.selected() == [self.grip.id]
            && !app.view.volume
            && app.view.first == self.first
            && app.zoom == self.zoom
            && !app.recording()
            && !app.busy()
            && app.finder.is_none()
            && app.intent.is_none()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    start: u64,
    end: u64,
    tick: u64,
    in_point: u64,
    out_point: u64,
    limit: u64,
    audio: bool,
    group: bool,
}
impl Bounds {
    pub fn of(p: &Project, c: &Placement) -> Self {
        let b = &p.blocks[&c.block];
        let limit = b.audio_frames(p).unwrap_or(b.length);
        Self {
            start: p.start(c),
            end: p.end_frame(c, c.at, &c.locks, ""),
            tick: c.at,
            in_point: c.offset,
            out_point: c.span.map_or(limit, |n| n + c.offset),
            limit,
            audio: b.is_audio(),
            group: matches!(b.kind, Kind::Group { .. }),
        }
    }
    fn anchor(self, part: Part, c: &Placement, axis: Ruler<'_>) -> f32 {
        match part {
            Part::Left => axis.x(self.start),
            Part::Right => axis.x(self.end),
            Part::In => axis.x(self.start + u64::from(c.fade_in)),
            Part::Out => axis.x(self.end.saturating_sub(u64::from(c.fade_out))),
        }
    }
    fn cut(self, part: Part, tick: u64, frame: u64, dragged: bool) -> Result<Cut> {
        let length = self.end.saturating_sub(self.start);
        if part.fade() {
            if !dragged && !(self.start..=self.end).contains(&frame) {
                return Err("Put the playhead inside the selected clip to set a fade.".into());
            }
            let amount = if part.leading() {
                frame.saturating_sub(self.start)
            } else {
                self.end.saturating_sub(frame)
            };
            if !dragged && amount > u64::from(MAX_FADE) {
                return Err("Choose a fade up to 30 seconds.".into());
            }
            let len = amount.min(length).min(u64::from(MAX_FADE)) as u32;
            return Ok(if part.leading() {
                Cut::FadeIn(len)
            } else {
                Cut::FadeOut(len)
            });
        }
        if self.group {
            return Err("Open the group to trim its parts.".into());
        }
        let (origin, now) = if self.audio {
            (self.start, frame)
        } else {
            (self.tick, tick)
        };
        let (min, max) = if part.leading() {
            (self.in_point.saturating_sub(origin), self.out_point - 1)
        } else {
            (self.in_point + 1, self.limit)
        };
        let raw = i128::from(now) - i128::from(origin) + i128::from(self.in_point);
        if !dragged && !(i128::from(min)..=i128::from(max)).contains(&raw) {
            return Err(
                "Put the playhead inside the available source and keep part of the clip.".into(),
            );
        }
        let value = raw.clamp(i128::from(min), i128::from(max)) as u64;
        Ok(match (self.audio, part.leading()) {
            (true, true) => Cut::AudioIn(value),
            (true, false) => Cut::AudioOut(value),
            (false, true) => Cut::PatternIn(value),
            (false, false) => Cut::PatternOut(value),
        })
    }

    fn changed(self, c: &Placement, p: &Project) -> Self {
        let from = c.offset;
        let to = c.span.map_or(self.limit, |n| n + from);
        let start = self.start + from - self.in_point;
        if self.group {
            self
        } else if self.audio {
            Self {
                start,
                end: start + to - from,
                in_point: from,
                out_point: to,
                ..self
            }
        } else {
            let tick = self.tick + from - self.in_point;
            Self {
                start: p.frame(tick),
                end: p.frame(tick + to - from),
                tick,
                in_point: from,
                out_point: to,
                ..self
            }
        }
    }
    fn text(self, part: Part, c: &Placement) -> String {
        let name = part.title();
        if part.fade() {
            let n = if part.leading() {
                c.fade_in
            } else {
                c.fade_out
            };
            return format!("{name}   {:.2} ms   ·   {n} frames", n as f64 / 48.);
        }
        let point = if part.leading() { self.start } else { self.end };
        let len = self.out_point - self.in_point;
        if self.audio {
            format!(
                "{name}   {}   ·   {len} frames",
                super::editor::source_time(point, RATE)
            )
        } else {
            format!(
                "{name}   {}   ·   {len} ticks",
                bars(if part.leading() {
                    self.tick
                } else {
                    self.tick + len
                })
            )
        }
    }
}

// Draw the actual linear amplitude, including two overlapping fades and a
// bend at any tempo boundary. Never iterate across an offscreen song.
fn curve(painter: &Painter, rect: Rect, axis: Ruler<'_>, b: Bounds, c: &Placement, ink: Color32) {
    if c.fade_in == 0 && c.fade_out == 0 {
        return;
    }
    let top = rect.top() + 23.;
    let bottom = rect.bottom() - 4.;
    let visible = rect.intersect(painter.clip_rect());
    if !visible.is_positive() || top >= bottom {
        return;
    }
    let at = |x: f32| {
        let frame = axis
            .frame(x)
            .clamp(b.start, b.end.saturating_sub(1).max(b.start));
        let gain = crate::render::fade(1., frame, b.start, b.end, c.fade_in, c.fade_out);
        pos2(x, bottom - (bottom - top) * gain)
    };
    let mut points = Vec::new();
    let mut last = at(visible.left());
    let mut x = visible.left();
    while x < visible.right() {
        x = (x + 2.).min(visible.right());
        let next = at(x);
        if next.y > top + 0.01 || last.y > top + 0.01 {
            if points.is_empty() {
                points.push(last)
            }
            let y = (next.y + last.y) * 0.5;
            painter.rect_filled(
                Rect::from_min_max(pos2(last.x, top), pos2(next.x, y)),
                0.,
                Color32::from_black_alpha(95),
            );
            points.push(next);
        } else if !points.is_empty() {
            painter.add(Shape::line(
                std::mem::take(&mut points),
                Stroke::new(1.6_f32, ink),
            ));
        }
        last = next;
    }
    if !points.is_empty() {
        painter.add(Shape::line(points, Stroke::new(1.6_f32, ink)));
    }
}

pub(super) fn decorate(
    painter: &Painter,
    rect: Rect,
    axis: Ruler<'_>,
    b: Bounds,
    c: &Placement,
    selected: bool,
    handles: &mut Vec<Grip>,
) {
    curve(
        painter,
        rect,
        axis,
        b,
        c,
        if selected {
            GOLD
        } else {
            TEXT.gamma_multiply(0.68)
        },
    );
    if !selected || rect.width() < 35. {
        return;
    }
    let visible = painter.clip_rect();
    let grip = |part: Part| {
        let anchor = b.anchor(part, c, axis);
        let inset = if part.fade() { 9. } else { 6. };
        let edge = if part.leading() {
            rect.left() + inset
        } else {
            rect.right() - inset
        };
        let x = if part.fade() {
            if part.leading() {
                anchor.clamp(edge, rect.center().x - 8.)
            } else {
                anchor.clamp(rect.center().x + 8., edge)
            }
        } else {
            edge
        };
        let y = if part.fade() {
            rect.top() + 22.
        } else {
            rect.bottom() - 17.
        };
        let size = if part.fade() {
            vec2(15., 15.)
        } else {
            vec2(12., 27.)
        };
        Grip {
            id: c.id,
            part,
            area: Rect::from_center_size(pos2(x, y), size),
            anchor,
            clip: rect,
        }
    };
    for part in [Part::Left, Part::Right, Part::In, Part::Out] {
        if b.group && !part.fade() {
            continue;
        }
        let target = grip(part);
        if !visible.contains(target.area.center()) {
            continue;
        }
        let center = target.area.center();
        if part.fade() {
            let sign = if part.leading() { 1. } else { -1. };
            painter.add(Shape::convex_polygon(
                vec![
                    center + vec2(-sign * 5., 5.),
                    center + vec2(sign * 5., -5.),
                    center + vec2(sign * 5., 5.),
                ],
                GOLD,
                Stroke::new(1.0_f32, BASE),
            ));
        } else {
            let face = Rect::from_center_size(center, vec2(4., 19.));
            painter.rect_filled(face.expand(1.), 2., BASE);
            painter.rect_filled(face, 2., TEXT);
        }
        handles.push(target);
    }
}
impl Studio {
    fn edge_command(&self, id: Id, change: Cut) -> Edit {
        Edit {
            clip: id,
            path: self.view.trail.clone(),
            change,
        }
    }
    pub(super) fn edge_at_playhead(&self, part: Part) -> std::result::Result<Edit, &'static str> {
        if self.page != Page::Arrange || self.selected().len() != 1 {
            return Err("Select one placement in Arrange.");
        }
        if self.view.volume || self.edge.is_some() {
            return Err("Finish editing the curve or clip edge first.");
        }
        let id = self.selected()[0];
        let p = &self.session.p;
        let c = p.clip(id).ok_or("Select one placement in Arrange.")?;
        if !part.fade() && matches!(p.blocks[&c.block].kind, Kind::Group { .. }) {
            return Err("Open the group to trim a part.");
        }
        let clip = self.view.resolve(p, c);
        let tick = self.view.at + self.view.cursor;
        let change = Bounds::of(p, &clip)
            .cut(part, tick, p.frame(tick), false)
            .map_err(|_| {
                if part.fade() {
                    "Choose a point inside the clip within 30 seconds of that edge."
                } else {
                    "Move the playhead inside the available source."
                }
            })?;
        let cmd = self.edge_command(id, change);
        cmd.preview(p)
            .map_err(|_| "Move the playhead to a different point inside the clip.")?;
        Ok(cmd)
    }
    pub(super) fn edge_key(&mut self, key: Key, shift: bool) {
        self.commit_edge(match (key == Key::OpenBracket, shift) {
            (true, false) => Part::Left,
            (false, false) => Part::Right,
            (true, true) => Part::In,
            (false, true) => Part::Out,
        })
    }
    pub(super) fn commit_edge(&mut self, part: Part) {
        match self.edge_at_playhead(part) {
            Ok(op) => {
                if self.apply(Command::ClipEdge(op)).is_some() {
                    self.tell(format!(
                        "{} at the playhead. Undo to restore the previous edge.",
                        part.title()
                    ))
                }
            }
            Err(e) => self.warn(e),
        }
    }
    pub(super) fn edge_drag(&mut self, ui: &Ui, painter: &Painter, axis: Ruler<'_>, pos: Pos2) {
        let Some(d) = self.edge else { return };
        if !d.valid(self) {
            self.edge = None;
            return;
        }
        let released = ui.input(|i| i.pointer.primary_released());
        let area = painter.clip_rect();
        if !area.expand(14.).contains(pos) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
            if released {
                self.edge = None;
                self.tell("Drag cancelled outside the timeline.")
            }
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let id = d.grip.id;
        let part = d.grip.part;
        let p = &self.session.p;
        let Some(clip) = p.clip(id) else {
            self.edge = None;
            return;
        };
        let clip = self.view.resolve(p, clip);
        let b = Bounds::of(p, &clip);
        let x = d.grip.anchor + pos.x - d.start;
        let mut tick = axis.tick(x).round() as u64;
        let mut frame = axis.frame(x);
        if !part.fade() && !ui.input(|i| i.modifiers.shift) {
            let grid = self.snap.max(1);
            let relative = tick.saturating_sub(self.view.at);
            tick = self.view.at + (relative + grid / 2) / grid * grid;
            frame = p.frame(tick);
        }
        let trial = b.cut(part, tick, frame, true).and_then(|change| {
            let op = self.edge_command(id, change);
            let c = op.preview(p)?;
            Ok((op, c))
        });
        let (op, edited) = match trial {
            Ok(val) => val,
            Err(e) => {
                if released {
                    self.edge = None;
                    self.tell(e)
                }
                return;
            }
        };
        let next = b.changed(&edited, p);
        let mut preview = d.grip.clip;
        preview.min.x = axis.x(next.start);
        preview.max.x = axis.x(next.end).max(preview.left() + 1.);
        let color = if part.fade() { GOLD } else { MINT };
        if !part.fade() {
            let removed = if part.leading() {
                preview.left().min(d.grip.clip.right())
            } else {
                preview.right().max(d.grip.clip.left())
            };
            let other = if part.leading() {
                d.grip.clip.left()
            } else {
                d.grip.clip.right()
            };
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(removed.min(other), preview.top()),
                    pos2(removed.max(other), preview.bottom()),
                ),
                2.,
                if next.out_point - next.in_point < b.out_point - b.in_point {
                    Color32::from_black_alpha(170)
                } else {
                    MINT.gamma_multiply(0.24)
                },
            );
        }
        curve(painter, preview, axis, next, &edited, color);
        painter.rect_stroke(preview, 4., Stroke::new(2.0_f32, color), StrokeKind::Inside);
        let x = next.anchor(part, &edited, axis);
        painter.vline(x, area.y_range(), Stroke::new(1.0_f32, color));
        let text = next.text(part, &edited);
        let size = vec2(292f32.min(area.width()), 24.);
        let left = (x - 0.5 * size.x).clamp(area.left(), (area.right() - size.x).max(area.left()));
        let label = Rect::from_min_size(pos2(left, (preview.top() - 27.).max(area.top())), size);
        painter.rect_filled(label, 4., BASE);
        painter.rect_stroke(label, 4., Stroke::new(1.0_f32, color), StrokeKind::Inside);
        painter.text(
            label.center(),
            Align2::CENTER_CENTER,
            &text,
            FontId::proportional(12.),
            color,
        );
        self.mark("edge-preview", label);
        if released {
            self.edge = None;
            if self.apply(Command::ClipEdge(op)).is_some() {
                self.tell(text)
            }
        }
    }
}
