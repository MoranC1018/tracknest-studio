//! One temporary rehearsal belongs to the visible arrangement. It is
//! independent of clip selection, project history and recording state.
use super::{ruler::Ruler, ui::*, *};
use crate::{regions::Span, render::Excerpt};
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Response, Stroke, Ui};

#[derive(Clone, Default)]
pub(super) struct Cycle {
    pub span: Option<Span>,
    pub repeat: bool,
    pub open: bool,
    pub label: String,
    pub saved: Option<crate::regions::Region>,
    pub frames: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Draft {
    project: Id,
    scope: Id,
    revision: u64,
    first: u64,
    zoom: f32,
    origin: f32,
    fixed: Option<(u64, u64, bool)>,
    limit: u64,
}
impl Draft {
    fn span(self, s: &Studio, axis: Ruler<'_>, x: f32, free: bool) -> Option<Span> {
        let p = &s.session.p;
        let at = s.view.at;
        let point = |x| {
            let grid = s.snap.max(1);
            let tick = (axis.tick(x).round() as u64).saturating_sub(at);
            let snapped = at + ((tick + grid / 2) / grid) * grid;
            if free {
                (p.tick(axis.frame(x)), axis.frame(x), true)
            } else {
                (snapped, p.frame(snapped), false)
            }
        };
        let (a, fa, time_a) = self.fixed.unwrap_or_else(|| point(self.origin));
        let (b, fb, time_b) = point(x);
        let left = fa.min(fb);
        let right = fa.max(fb).min(self.limit);
        if left >= right {
            return None;
        }
        Some(if time_a || time_b || fa.max(fb) > self.limit {
            Span::Time {
                start: left,
                end: right,
            }
        } else {
            Span::Beats {
                start: a.min(b),
                end: a.max(b),
            }
        })
    }
}
impl Studio {
    pub(super) fn change_loop(&mut self) {
        if self.recording() {
            return;
        }
        let enable = !self.view.cycle.repeat;
        if let Some(span) = self.view.cycle.span.filter(|_| enable) {
            if let Err(e) = self.monitor_score().and_then(|p| span.playable(&p)) {
                self.warn(e);
                return;
            }
            let currently_playing = self.active() && self.transport == Transport::Song;
            self.stop(false);
            self.view.cycle.repeat = true;
            if currently_playing {
                self.play();
            }
        } else {
            self.view.cycle.repeat = enable;
            if let Some(d) = self
                .device
                .as_ref()
                .filter(|_| self.transport == Transport::Song)
            {
                d.set_looping(enable);
            }
        }
    }
    pub(super) fn set_cycle(&mut self, span: Span) -> Result<()> {
        if self.recording() || self.busy() {
            return Err("Finish the current operation first.".into());
        }
        let w = self
            .monitor_score()
            .and_then(|score| span.playable(&score))?;
        self.stop(false);
        self.open_ranges();
        self.view.cycle.span = Some(span);
        self.view.cycle.repeat = true;
        self.view.cursor = self.session.p.tick(w.start).saturating_sub(self.view.at);
        self.tell(format!(
            "Loop from {} to {}. Press Space to listen or L to turn off repeat.",
            time(w.start),
            time(w.end)
        ));
        Ok(())
    }
    fn cycle_begin(&self, origin: Pos2, area: Rect, axis: Ruler<'_>) -> Option<Draft> {
        let p = &self.session.p;
        let score = self.monitor_score().ok()?;
        let limit = score.song_frames();
        if limit == 0 {
            return None;
        }
        let fixed = self.view.cycle.span.and_then(|span| {
            let w = span.frames(p).ok()?;
            let a = (axis.x(w.start) - origin.x).abs();
            let b = (axis.x(w.end) - origin.x).abs();
            if a.min(b) > 7. || origin.y > area.top() + 23. {
                return None;
            }
            let frame = if a <= b { w.end } else { w.start };
            Some((p.tick(frame), frame, matches!(span, Span::Time { .. })))
        });
        Some(Draft {
            project: p.id,
            scope: self.scope(),
            revision: self.session.rev,
            first: self.view.first,
            zoom: self.zoom,
            origin: origin.x,
            fixed,
            limit,
        })
    }
    pub(super) fn cycle_layer(
        &mut self,
        ui: &Ui,
        response: &Response,
        painter: &Painter,
        area: Rect,
        axis: Ruler<'_>,
    ) {
        let pos = ui.input(|i| i.pointer.latest_pos());
        let can = ui.is_enabled() && !self.recording() && !self.busy();
        if can && response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = ui
                .input(|i| i.pointer.press_origin())
                .filter(|p| area.contains(*p))
            {
                self.cycle_drag = self.cycle_begin(origin, area, axis)
            }
        }
        let valid = can
            && ui.input(|i| {
                i.focused
                    && !i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::PointerGone | egui::Event::WindowFocused(false)
                        )
                    })
            });
        if !valid
            || self.cycle_drag.is_some_and(|d| {
                d.revision != self.session.rev
                    || d.scope != self.scope()
                    || d.project != self.session.p.id
                    || d.zoom != self.zoom
                    || d.first != self.view.first
            })
        {
            self.cycle_drag = None;
        }
        let mut preview = None;
        if let Some(d) = self.cycle_drag {
            let released = ui.input(|i| i.pointer.primary_released());
            if let Some(hit) = pos.filter(|p| area.expand2(vec2(14., 34.)).contains(*p)) {
                preview = d.span(
                    self,
                    axis,
                    hit.x.clamp(area.left(), area.right()),
                    ui.input(|i| i.modifiers.shift),
                );
            }
            ui.ctx().set_cursor_icon(if preview.is_some() {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::NotAllowed
            });
            if released {
                self.cycle_drag = None;
                if let Some(mark) = preview.take() {
                    if let Err(e) = self.set_cycle(mark) {
                        self.warn(e)
                    }
                } else {
                    self.tell("Range unchanged. Drag across the ruler to mark a passage.")
                }
            }
        }
        let bounds = preview
            .or(self.view.cycle.span)
            .and_then(|v| v.frames(&self.session.p).ok());
        if can && response.hovered() && self.cycle_drag.is_none() && !response.dragged() {
            if let Some(pt) = pos.filter(|p| area.contains(*p)) {
                let edge = bounds.is_some_and(|q| {
                    (axis.x(q.start) - pt.x)
                        .abs()
                        .min((axis.x(q.end) - pt.x).abs())
                        <= 7.
                        && pt.y <= area.top() + 23.
                });
                ui.ctx().set_cursor_icon(if edge {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::Crosshair
                });
                response.clone().on_hover_text(
                    "Click to seek. Drag to loop a range. Hold Shift for free timing.",
                );
            }
        }
        if let Some(w) = bounds {
            self.paint_cycle(painter, area, axis, w, preview.is_some());
        }
    }
    fn paint_cycle(
        &mut self,
        painter: &Painter,
        area: Rect,
        axis: Ruler<'_>,
        w: Excerpt,
        preview: bool,
    ) {
        let (a, b) = (axis.x(w.start), axis.x(w.end));
        if b <= area.left() || a >= area.right() {
            return;
        }
        let active = self.view.cycle.repeat || preview;
        let line = if active { BLUE } else { MUTED };
        let left = a.max(area.left());
        let right = b.min(area.right()).max(left + 1.);
        let strip = Rect::from_min_max(pos2(left, area.top()), pos2(right, area.top() + 22.));
        let bottom = painter.clip_rect().bottom();
        painter.rect_filled(
            Rect::from_min_max(strip.left_top(), pos2(right, bottom)),
            0.,
            Color32::from_rgba_unmultiplied(89, 163, 255, if active { 13 } else { 5 }),
        );
        painter.rect_filled(
            strip,
            2.,
            line.gamma_multiply(if active { 0.24 } else { 0.10 }),
        );
        painter.hline(strip.x_range(), strip.bottom(), Stroke::new(2_f32, line));
        self.mark("cycle-strip", strip);
        for (tag, x) in [("cycle-in-grip", a), ("cycle-out-grip", b)] {
            if !area.x_range().contains(x) {
                continue;
            }
            let grip = Rect::from_center_size(pos2(x, strip.center().y), vec2(12., 20.));
            painter.vline(
                x,
                strip.bottom()..=bottom,
                Stroke::new(1_f32, line.gamma_multiply(0.7)),
            );
            painter.rect_filled(
                Rect::from_center_size(grip.center(), vec2(3., 18.)),
                1.5,
                line,
            );
            self.mark(tag, grip);
        }
        if preview {
            let label = format!(
                "{}  to  {}    ·    {} frames",
                time(w.start),
                time(w.end),
                w.end - w.start
            );
            let width = (area.width() - 8.).clamp(1., 307.);
            let x = strip.center().x.clamp(
                area.left() + width / 2. + 2.,
                area.right() - width / 2. - 2.,
            );
            let badge = Rect::from_center_size(pos2(x, area.bottom() + 15.), vec2(width, 24.));
            painter.rect_filled(badge, 4., BASE);
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.),
                BLUE,
            );
            self.mark("cycle-preview", badge)
        }
    }
}
