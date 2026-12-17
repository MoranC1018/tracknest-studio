//! Point envelopes in native source frames. Drawing and selection are view
//! state. Only explicit edits change the route shared by linked placements.
use super::*;
use crate::channels::Point;
use egui::{Color32, Pos2, Response};

#[derive(Clone, Copy)]
struct Plot {
    rect: Rect,
    window: Window,
}

impl Plot {
    fn pos(self, point: Point) -> Pos2 {
        let x = |frame| self.window.x(self.rect, frame);
        let area = self.rect.shrink2(vec2(0., 6.));
        pos2(
            (x(point.frame) + x(point.frame + 1)) * 0.5,
            area.bottom() - point.gain.sqrt() * 0.5 * area.height(),
        )
    }
    fn point(self, pos: Pos2) -> Point {
        let area = self.rect.shrink2(vec2(0., 6.));
        let amplitude = (2. * (area.bottom() - pos.y) / area.height()).clamp(0., 2.);
        Point {
            frame: self.window.frame(self.rect, pos, true),
            gain: amplitude * amplitude,
        }
    }
}

fn target(side: Option<usize>, i: usize) -> bool {
    side.is_none_or(|s| s == i)
}

fn limits(route: &Route, side: Option<usize>, frame: u64, total: u64) -> (u64, u64) {
    let (mut lo, mut hi) = (0, total - 1);
    for (_, input) in route
        .inputs
        .iter()
        .enumerate()
        .filter(|(i, _)| target(side, *i))
    {
        let c = &input.curve;
        let index = c.partition_point(|p| p.frame < frame);
        if index > 0 {
            lo = lo.max(c[index - 1].frame + 1)
        }
        if let Some(next) =
            c.get(index + usize::from(c.get(index).is_some_and(|p| p.frame == frame)))
        {
            hi = hi.min(next.frame - 1)
        }
    }
    (lo, hi)
}

fn neighbour(channels: &Route, view: &WaveView, forward: bool) -> Option<(usize, u64)> {
    let mut chosen = None;
    for i in (0..2).filter(|&i| target(view.selected, i)) {
        let list = &channels.inputs[i].curve;
        let point = if forward {
            let k = view
                .point
                .map_or(0, |(_, frame)| list.partition_point(|p| p.frame <= frame));
            list.get(k)
        } else {
            let k = view.point.map_or(list.len(), |(_, frame)| {
                list.partition_point(|p| p.frame < frame)
            });
            k.checked_sub(1).and_then(|at| list.get(at))
        };
        if let Some(p) = point {
            if chosen.is_none_or(|(_, f)| if forward { p.frame < f } else { p.frame > f }) {
                chosen = Some((i, p.frame))
            }
        }
    }
    chosen
}

impl Studio {
    /// Move a handle without crossing its neighbours. A Both edit adds a
    /// missing counterpart only on a deliberate change, never on selection.
    fn put_point(
        &mut self,
        channels: &mut Arc<Route>,
        view: &mut WaveView,
        lane: usize,
        old: Option<u64>,
        mut point: Point,
        total: u64,
    ) -> bool {
        let anchor = old.unwrap_or(point.frame);
        let (lo, hi) = limits(channels, view.selected, anchor, total);
        point.frame = point.frame.clamp(lo, hi);
        let targets = || (0..2).filter(|&i| target(view.selected, i));
        let index = |c: &[Point]| c.binary_search_by_key(&anchor, |v| v.frame);
        for i in targets() {
            let c = &channels.inputs[i].curve;
            if index(c).is_err() && c.len() >= 4096 {
                self.tell("This channel has 4,096 points. Remove a point before adding another.");
                return false;
            }
        }
        view.point = Some((lane, point.frame));
        let mut changed = false;
        for i in targets() {
            let c = &channels.inputs[i].curve;
            let location = index(c);
            if location.is_ok_and(|k| c[k] == point) {
                continue;
            }
            let list = &mut Arc::make_mut(channels).inputs[i].curve;
            match location {
                Ok(k) => list[k] = point,
                Err(k) => list.insert(k, point),
            }
            changed = true;
        }
        changed
    }

    pub(super) fn curve_row(
        &mut self,
        channels: &mut Arc<Route>,
        view: &mut WaveView,
        lane: usize,
        total: u64,
        response: Response,
    ) -> bool {
        let plot = Plot {
            rect: response.rect,
            window: view.window,
        };
        let input = &channels.inputs[lane];
        let active = target(view.selected, lane);
        let canvas = plot.rect;
        let ink = if active { MINT } else { MUTED };
        let painter = egui::Painter::new(
            response.ctx.clone(),
            response.layer_id,
            response.interact_rect,
        );
        let w = view.window;
        let visible = &input.curve[input.curve.partition_point(|p| p.frame < w.start)
            ..input.curve.partition_point(|p| p.frame < w.end)];
        // Include narrow peaks between pixel columns and every actual point
        // in the visible segment, even on a long take.
        let n = w.width().min(canvas.width().ceil().max(1.) as u64);
        let mut line = Vec::with_capacity(n as usize + visible.len() + 3);
        let mut iter = visible.iter().peekable();
        for k in 0..=n {
            let frame = w.start + (w.width() - 1) * k / n;
            while let Some(p) = iter.next_if(|p| p.frame < frame) {
                line.push(plot.pos(*p))
            }
            let pt = Point {
                frame,
                gain: input.curve_gain(frame, total),
            };
            if k == 0 {
                line.push(pos2(canvas.left(), plot.pos(pt).y))
            }
            if iter.peek().is_some_and(|p| p.frame == frame) {
                iter.next();
            }
            line.push(plot.pos(pt));
            if k == n {
                line.push(pos2(canvas.right(), plot.pos(pt).y))
            }
        }
        painter.add(egui::Shape::line(
            line.clone(),
            Stroke::new(4.0_f32, Color32::from_black_alpha(173)),
        ));
        painter.add(egui::Shape::line(line, Stroke::new(1.8_f32, ink)));
        for p in visible {
            let selected = active && view.point.is_some_and(|(_, f)| f == p.frame);
            let (r, c) = if selected { (5., GOLD) } else { (3.8, ink) };
            painter.circle(plot.pos(*p), r, c, Stroke::new(1.5_f32, BASE));
        }
        if !active {
            response.on_hover_text("Select this input or Both to edit its gain curve.");
            return false;
        }
        let Some(pos) = response.interact_pointer_pos() else {
            return false;
        };
        if !(response.clicked() || response.dragged() || response.drag_stopped()) {
            return false;
        }
        let anchor;
        if response.clicked() || response.drag_started() {
            let start = response
                .ctx
                .input(|s| s.pointer.press_origin())
                .unwrap_or(pos);
            anchor = visible
                .iter()
                .map(|p| (p.frame, plot.pos(*p).distance(start)))
                .filter(|p| p.1 <= 7.)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|p| p.0);
            if let Some(frame) = anchor {
                view.point = Some((lane, frame));
                if response.clicked() {
                    return false;
                }
            }
        } else if let Some((_, frame)) = view.point.filter(|(s, _)| *s == lane) {
            anchor = Some(frame);
        } else {
            return false;
        }
        self.put_point(channels, view, lane, anchor, plot.point(pos), total)
    }

    pub(super) fn curve_tools(
        &mut self,
        ui: &mut Ui,
        b: &mut Block,
        info: &SourceView,
        view: &mut WaveView,
    ) -> bool {
        let Kind::Audio { channels, .. } = &mut b.kind else {
            return false;
        };
        let point = view.point.and_then(|(lane, f)| {
            if !target(view.selected, lane) {
                return None;
            }
            let c = &channels.inputs[lane].curve;
            c.binary_search_by_key(&f, |p| p.frame)
                .ok()
                .map(|j| (lane, c[j]))
        });
        if point.is_none() {
            view.point = None
        }
        let mut changed = false;
        let mut remove = false;
        let mut reset = false;
        let any = channels
            .inputs
            .iter()
            .enumerate()
            .any(|(i, v)| target(view.selected, i) && !v.curve.is_empty());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding.x = 7.;
            if let Some((lane, mut p)) = point {
                let old = p.frame;
                let (lo, hi) = limits(channels, view.selected, old, info.total);
                let frame = ui.add(
                    DragValue::new(&mut p.frame)
                        .prefix("Frame ")
                        .range(lo..=hi)
                        .speed(1.),
                );
                self.mark("curve-frame", frame.rect);
                let mut value = p.gain * 100.;
                let level = ui.add(
                    DragValue::new(&mut value)
                        .suffix(" %")
                        .range(0.0..=400.)
                        .speed(0.25)
                        .max_decimals(3),
                );
                self.mark("curve-level", level.rect);
                if level.changed() {
                    p.gain = value / 100.
                }
                let unity = ui.small_button("100%");
                self.mark("curve-unity", unity.rect);
                let set_unity = unity
                    .on_hover_text("Return this point to its original level (0 dB).")
                    .clicked();
                if set_unity {
                    p.gain = 1.;
                }
                if frame.changed() || level.changed() || set_unity {
                    changed = self.put_point(channels, view, lane, Some(old), p, info.total)
                }
                hint(
                    ui,
                    if p.gain > 0. {
                        format!("{:+.1} dB", 20. * p.gain.log10())
                    } else {
                        "Silent".into()
                    },
                );
                let drop = ui.button("Remove point");
                self.mark("curve-remove", drop.rect);
                remove = drop
                    .on_hover_text("Delete this point on the selected input or both channels.")
                    .clicked()
                    || (ui.is_enabled()
                        && ui.ctx().memory(|m| m.focused().is_none())
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                        }));
            } else {
                hint(
                    ui,
                    "Click to add a point. Drag up to boost or down to soften.",
                );
            }
            let clear = ui.add_enabled(any, egui::Button::new("Reset curve"));
            self.mark("curve-reset", clear.rect);
            reset = clear
                .on_hover_text(
                    "Remove gain points on the selected inputs. Keep range edits and trim.",
                )
                .clicked();
        });
        if remove || reset {
            for i in 0..2 {
                if !target(view.selected, i) {
                    continue;
                }
                let c = &mut Arc::make_mut(channels).inputs[i].curve;
                let n = c.len();
                c.retain(|p| !reset && view.point.is_none_or(|(_, f)| f != p.frame));
                changed |= c.len() != n;
            }
            view.point = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding.x = 6.;
            for (name, key, forward) in [
                ("Previous point", "curve-prev", false),
                ("Next point", "curve-next", true),
            ] {
                let p = neighbour(channels, view, forward);
                let button = ui.add_enabled(p.is_some(), egui::Button::new(name).small());
                self.mark(key, button.rect);
                if button.clicked() {
                    if let Some((lane, frame)) = p {
                        view.point = Some((lane, frame));
                        view.window = Window::at(info.total, frame, view.window.width());
                    }
                }
            }
            if let Some((_, f)) = view.point {
                let outside = if (view.window.start..view.window.end).contains(&f) {
                    ""
                } else {
                    "  ·  Out of view"
                };
                hint(
                    ui,
                    format!(
                        "{}   ·   Centre is 100%   ·   Range edits still apply{outside}",
                        source_time(f, info.rate)
                    ),
                );
            } else {
                hint(
                    ui,
                    "Centre is 100%. The ends default to the original level.",
                );
            }
        });
        changed
    }
}
