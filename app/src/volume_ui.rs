//! Optional Arrange inspector for the selected track. It shares horizontal
//! coordinates with the clip lanes and leaves all source edits untouched.
use super::{ui::*, *};
use crate::{
    automation::{Point, Volume},
    render::{amp, db},
};
use egui::{
    pos2, vec2, Align2, Button, Color32, DragValue, FontId, Key, Modifiers, Sense, Stroke, Ui,
};

fn parse_position(text: &str) -> Option<f64> {
    let mut parts = text.trim().split('.');
    let bar = parts.next()?.parse::<u64>().ok()?.checked_sub(1)?;
    let beat = parts
        .next()
        .unwrap_or("1")
        .parse::<u64>()
        .ok()?
        .checked_sub(1)?;
    let offset = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() || bar > END / BAR || beat >= 4 || offset >= PPQ {
        return None;
    }
    let t = bar * BAR + beat * PPQ + offset;
    (t <= END).then_some(t as f64)
}
fn gain_name(g: f32) -> String {
    if g == 0. {
        "Silent".into()
    } else {
        format!("{:+.1} dB", db(g))
    }
}
fn limits(v: &Volume, index: usize) -> (u64, u64) {
    let left = if index == 0 {
        0
    } else {
        v.points[index - 1].at + 1
    };
    let right = v.points.get(index + 1).map_or(END, |p| p.at - 1);
    (left, right)
}
#[derive(Clone, Copy)]
struct Plot {
    rect: Rect,
    left: u64,
    scale: f32,
}
impl Plot {
    fn x(self, at: u64) -> f32 {
        self.rect.left() + (at as f64 - self.left as f64) as f32 * self.scale / PPQ as f32
    }
    fn at(self, x: f32) -> u64 {
        (self.left + (((x - self.rect.left()).max(0.) * PPQ as f32 / self.scale).round() as u64))
            .min(END)
    }
    fn y(self, g: f32) -> f32 {
        self.rect.bottom() - self.rect.height() * g.sqrt() * 0.5
    }
    fn xy(self, p: Point) -> Pos2 {
        pos2(self.x(p.at), self.y(p.gain))
    }
    fn point(self, p: Pos2, snap: u64) -> Point {
        let at = ((self.at(p.x) + snap / 2) / snap * snap).min(END);
        let f = ((self.rect.bottom() - p.y) / self.rect.height()).clamp(0., 1.) * 2.;
        let gain = if (f - 1.).abs() * self.rect.height() < 4. {
            1.
        } else {
            f * f
        };
        Point { at, gain }
    }
}

impl Studio {
    pub(super) fn open_volume(&mut self, id: Id) {
        if self.recording() {
            return;
        }
        let tracks = self.session.p.tracks_in(self.scope()).unwrap_or_default();
        let Some(t) = tracks
            .iter()
            .find(|t| t.id == id)
            .or_else(|| tracks.first())
        else {
            self.tell("Create a track to draw a volume change.");
            return;
        };
        self.page = Page::Arrange;
        self.view.track = t.id;
        self.view.reveal = Some(t.id);
        self.view.level = t.volume.points.first().map(|p| (t.id, p.at));
        self.view.volume = true;
        self.tell(if self.scope() == 0 {
            "Click to add volume points. Drag to move them. Shift ignores snap. A closes the lane."
        } else {
            "Volume follows beats inside this group. Linked copies share these points."
        })
    }
    pub(super) fn toggle_volume(&mut self) {
        if self.view.volume {
            self.view.volume = false;
            self.view.level = None
        } else {
            self.open_volume(self.view.track)
        }
    }
    fn selected_level(&self, v: &Volume) -> Option<usize> {
        let (id, at) = self.view.level?;
        if id != self.view.track {
            return None;
        }
        v.points.binary_search_by_key(&at, |p| p.at).ok()
    }
    fn save_levels(&mut self, mut value: Volume, at: Option<u64>) {
        let track = self.view.track;
        if value.points.is_empty() {
            value.bypass = false
        }
        let Some(row) = self.session.p.track(track) else {
            return;
        };
        if value == row.volume || self.apply(Command::Volume { track, value }).is_some() {
            self.view.level = at.map(|pos| (track, pos));
        }
    }
    fn put_level(&mut self, mut v: Volume, index: Option<usize>, mut point: Point) {
        if let Some(i) = index {
            let (lo, hi) = limits(&v, i);
            point.at = point.at.clamp(lo, hi);
            Arc::make_mut(&mut v.points)[i] = point;
        } else {
            match v.points.binary_search_by_key(&point.at, |p| p.at) {
                Ok(i) => Arc::make_mut(&mut v.points)[i] = point,
                Err(i) => Arc::make_mut(&mut v.points).insert(i, point),
            }
        }
        self.save_levels(v, Some(point.at));
    }
    fn insert_level(&mut self, v: Volume) {
        let at = self.view.cursor;
        let gain = v.gain_at(at);
        self.put_level(v, None, Point { at, gain })
    }
    fn remove_level(&mut self, mut v: Volume) {
        if let Some(i) = self.selected_level(&v) {
            let points = Arc::make_mut(&mut v.points);
            points.remove(i);
            let next = points.get(i).or_else(|| points.last()).map(|p| p.at);
            self.save_levels(v, next);
        }
    }
    pub(super) fn level_key(&mut self, key: Key, m: Modifiers) -> bool {
        if key == Key::A {
            self.toggle_volume();
            return true;
        }
        if !self.view.volume {
            return false;
        }
        let Some(t) = self.session.p.track(self.view.track) else {
            return true;
        };
        let v = t.volume.clone();
        match key {
            Key::Delete => self.remove_level(v),
            Key::Enter | Key::Insert => self.insert_level(v),
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
                let Some(i) = self.selected_level(&v) else {
                    return false;
                };
                let mut p = v.points[i];
                let n = if m.shift { 1 } else { self.snap.max(1) };
                let by = if m.shift { 0.1 } else { 1. };
                match key {
                    Key::ArrowLeft => p.at = p.at.saturating_sub(n),
                    Key::ArrowRight => p.at = p.at.saturating_add(n),
                    Key::ArrowUp => p.gain = amp(db(p.gain).max(-90.) + by).min(4.),
                    _ => p.gain = amp(db(p.gain) - by),
                }
                self.put_level(v, Some(i), p)
            }
            _ => return false,
        }
        true
    }
    fn reveal_level(&mut self, at: u64, width: f32) {
        let visible = (width * PPQ as f32 / self.zoom).floor() as u64;
        if at < self.view.first || at >= self.view.first + visible {
            self.view.first = at.saturating_sub(visible / 2)
        }
        self.view.level = Some((self.view.track, at))
    }
    pub(super) fn volume_panel(&mut self, ui: &mut Ui, header: f32) {
        let id = self.view.track;
        let Some(track) = self
            .session
            .p
            .tracks_in(self.scope())
            .and_then(|a| a.iter().find(|t| t.id == id))
        else {
            self.view.volume = false;
            self.view.level = None;
            return;
        };
        let name = track.name.clone();
        let v = track.volume.clone();
        let chosen = self.selected_level(&v);
        let mut active = chosen.map(|i| v.points[i]).unwrap_or_else(|| Point {
            at: self.view.cursor,
            gain: v.gain_at(self.view.cursor),
        });
        let (lo, hi) = chosen.map_or((0, END), |i| limits(&v, i));
        let width = ui.available_width();
        let mut prev = false;
        let mut next = false;
        let mut set = false;
        let mut add = false;
        let mut clear = false;
        let mut remove = false;
        let mut bypass = false;
        let mut done = false;
        ui.horizontal_wrapped(|ui|{
            ui.spacing_mut().item_spacing.x=5.;
            ui.spacing_mut().button_padding.x=6.;
            let back=ui.add_enabled(!v.points.is_empty(),Button::new("Prev"));
            self.mark("volume-prev",back.rect);
            prev=back.on_hover_text("Select the previous volume point").clicked();
            let forward=ui.add_enabled(!v.points.is_empty(),Button::new("Next"));
            self.mark("volume-next",forward.rect);
            next=forward.on_hover_text("Select the next volume point").clicked();
            let time=ui.add_enabled(chosen.is_some(),DragValue::new(&mut active.at)
                .range(lo..=hi).speed(1.).custom_formatter(|n,_|bars(n.round() as u64))
                .custom_parser(parse_position).update_while_editing(false));
            self.mark("volume-position",time.rect);
            set|=time.changed();
            time.on_hover_text("Bar.beat.tick in this arrangement. Type 2.3 for bar two, beat three. Shift and arrows move by one tick.");
            let mut level=db(active.gain).max(-90.);
            let field=ui.add_enabled(chosen.is_some(),DragValue::new(&mut level)
                .range(-90.0..=db(4.)).speed(0.1).fixed_decimals(1)
                .custom_formatter(|n,_|if n<=-90.{"Silent".to_owned()}else{format!("{n:+.1} dB")})
                .custom_parser(|s|s.trim().trim_end_matches("dB").trim().parse().ok())
                .update_while_editing(false));
            self.mark("volume-db",field.rect);
            if field.changed(){active.gain=amp(level).min(4.);set=true}
            field.on_hover_text("Relative to the mixer fader. 0 dB leaves its level unchanged. −90 dB sets silence.");
            let insert=ui.button("+ Point");
            self.mark("volume-add",insert.rect);
            add=insert.on_hover_text("Add a point at the playhead without changing the current level. Enter also adds one.").clicked();
            let del=ui.add_enabled(chosen.is_some(),Button::new("Remove"));
            self.mark("volume-remove",del.rect);
            remove=del.on_hover_text("Remove the selected point (Delete)").clicked();
            let bypass_button=ui.add_enabled_ui(!v.points.is_empty(),|ui|pill(ui,"Bypass",v.bypass,GOLD)).inner;
            self.mark("volume-bypass",bypass_button.rect);
            bypass=bypass_button.on_hover_text("Ignore these points during playback and export. Preserve all points.").clicked();
            let reset=ui.add_enabled(!v.points.is_empty(),Button::new("Clear"));
            self.mark("volume-clear",reset.rect);
            clear=reset.on_hover_text("Clear all volume points on this track. Undo restores them.").clicked();
            let exit=pill(ui,"Done",true,MINT);
            self.mark("volume-done",exit.rect);
            done=exit.on_hover_text("Return to clip controls (A)").clicked();
            if ui.available_width()>133.{
                hint(ui,if v.bypass{"Bypassed"}else if v.points.is_empty(){"No automation"}else if self.view.scope==0{"Follows song beats"}else{"Follows group beats"});
            }
        });
        if done {
            self.toggle_volume();
            return;
        }
        if prev || next {
            let n = v.points.len();
            let i = chosen.map_or(if prev { n - 1 } else { 0 }, |i| {
                if prev {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                }
            });
            self.reveal_level(v.points[i].at, width - header);
        } else if set {
            self.put_level(v.clone(), chosen, active);
            self.reveal_level(active.at, width - header);
        } else if add {
            self.insert_level(v.clone());
            self.reveal_level(self.view.cursor, width - header)
        } else if remove {
            self.remove_level(v.clone())
        } else if clear {
            self.save_levels(Volume::default(), None)
        } else if bypass {
            let mut value = v.clone();
            value.bypass = !value.bypass;
            self.save_levels(value, chosen.map(|i| v.points[i].at))
        }
        self.draw_volume(ui, header, &name, &v);
    }

    fn draw_volume(&mut self, ui: &mut Ui, header: f32, name: &str, v: &Volume) {
        let h = (ui.available_height() - 3.).clamp(86., 220.);
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let area = Rect::from_min_max(all.min + vec2(header, 0.), all.max);
        let rect = area.shrink2(vec2(0., 10.));
        let plot = Plot {
            rect,
            left: self.view.first,
            scale: self.zoom,
        };
        let end = plot.at(rect.right());
        let color = if v.bypass { MUTED } else { LILAC };
        let p = ui.painter_at(all);
        p.rect_filled(all, 5., PANEL);
        p.rect_filled(area, 4., ROW);
        p.text(
            all.min + vec2(10., 9.),
            Align2::LEFT_TOP,
            "TRACK VOLUME",
            FontId::proportional(11.),
            color,
        );
        p.with_clip_rect(Rect::from_min_max(
            all.min,
            pos2(area.left() - 8., all.bottom()),
        ))
        .text(
            all.min + vec2(10., 29.),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(14.),
            TEXT,
        );
        let now = if v.bypass {
            "Bypassed".to_string()
        } else {
            format!("Now  {}", gain_name(v.gain_at(self.view.cursor)))
        };
        p.text(
            all.min + vec2(10., 51.),
            Align2::LEFT_TOP,
            now,
            FontId::monospace(12.),
            color,
        );
        if all.height() >= 112. {
            p.text(
                all.left_bottom() + vec2(10., -11.),
                Align2::LEFT_BOTTOM,
                plural(v.points.len(), "point"),
                FontId::proportional(12.),
                MUTED,
            );
        }
        let graph = ui.painter_at(area.expand2(vec2(6., 0.)));
        let every = if self.zoom >= 21. {
            PPQ
        } else {
            BAR * ((14. / (self.zoom * 4.)).ceil() as u64).max(1)
        };
        for t in (plot.left / every * every..=end).step_by(every as usize) {
            let x = plot.x(t);
            let is_bar = t % BAR == 0;
            graph.vline(
                x,
                area.y_range(),
                Stroke::new(
                    1.0_f32,
                    if is_bar {
                        EDGE
                    } else {
                        Color32::from_rgb(37, 45, 55)
                    },
                ),
            );
        }
        for t in &self.session.p.tempos {
            if t.at < self.view.at {
                continue;
            }
            let at = t.at - self.view.at;
            if at >= plot.left && at <= end {
                graph.vline(
                    plot.x(at),
                    area.y_range(),
                    Stroke::new(1.0_f32, GOLD.gamma_multiply(0.5)),
                );
            }
        }
        graph.hline(
            area.x_range(),
            plot.y(1.),
            Stroke::new(1.0_f32, MUTED.gamma_multiply(0.45)),
        );
        let a = v.points.partition_point(|p| p.at < plot.left);
        let b = v.points.partition_point(|p| p.at <= end);
        let visible = &v.points[a..b];
        let selected = self.selected_level(v);
        // A linear-amplitude trajectory bends on this square-root display.
        // Subdivide only visible segments, always including exact breakpoints.
        let mut path = vec![pos2(rect.left(), plot.y(v.gain_at(plot.left)))];
        let mut prev = plot.left;
        for t in visible.iter().map(|p| p.at).chain([end]) {
            let first = plot.x(prev);
            let last = plot.x(t);
            let x = v.gain_at(prev);
            let y = v.gain_at(t);
            let steps = if x == y {
                1
            } else {
                ((last - first) / 3.).ceil().max(1.) as usize
            };
            for j in 1..=steps {
                let u = j as f32 / steps as f32;
                path.push(pos2(
                    first + (last - first) * u,
                    plot.y(x * (1. - u) + y * u),
                ));
            }
            prev = t
        }
        if end == END && plot.x(end) < rect.right() {
            path.push(pos2(rect.right(), plot.y(v.gain_at(end))))
        }
        let mut fill = egui::Mesh::default();
        for (i, &top) in path.iter().enumerate() {
            fill.colored_vertex(top, color.linear_multiply(0.19));
            fill.colored_vertex(pos2(top.x, rect.bottom()), color.linear_multiply(0.025));
            if i > 0 {
                let k = 2 * i as u32;
                fill.add_triangle(k - 2, k - 1, k);
                fill.add_triangle(k, k - 1, k + 1);
            }
        }
        graph.add(egui::Shape::mesh(fill));
        graph.add(egui::Shape::line(path, Stroke::new(2.0_f32, color)));
        graph.vline(
            plot.x(self.view.cursor),
            area.y_range(),
            Stroke::new(1.5_f32, MINT),
        );
        if v.points.is_empty() {
            graph.text(
                pos2(area.center().x, rect.top() + rect.height() * 0.22),
                Align2::CENTER_CENTER,
                "Click to add points  ·  Drag to shape the volume",
                FontId::proportional(13.),
                TEXT,
            );
        }
        for (label, gain) in [("+12", 4.), ("0 dB", 1.), ("Silent", 0.)] {
            let y = plot.y(gain);
            let mark = if gain == 4. { y + 8. } else { y - 9. };
            let at = pos2(rect.right() - 7., mark);
            let font = FontId::monospace(10.5);
            let shape = graph.layout_no_wrap(label.to_owned(), font.clone(), MUTED);
            let box_rect = Align2::RIGHT_CENTER.anchor_size(at, shape.size());
            graph.rect_filled(box_rect.expand2(vec2(3., 0.)), 2., ROW);
            graph.text(at, Align2::RIGHT_CENTER, label, font, MUTED);
        }
        for (j, point) in visible.iter().enumerate() {
            let current = selected == Some(a + j);
            let center = plot.xy(*point);
            let (rad, c) = if current { (5.5, GOLD) } else { (4., color) };
            graph.circle(center, rad, c, Stroke::new(1.5_f32, BASE));
            if self.silent {
                self.mark(
                    format!("volume-point-{}", point.at),
                    Rect::from_center_size(center, vec2(8., 8.)),
                );
            }
        }
        self.mark("volume-plot", rect);
        let response = ui
            .interact(
                area.expand2(vec2(3., 0.)),
                ui.id().with(("track-volume", self.view.track)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        let snap = if ui.input(|i| i.modifiers.shift) {
            1
        } else {
            self.snap.max(1)
        };
        let Some(pos) = response.interact_pointer_pos() else {
            return;
        };
        if !(response.clicked() || response.dragged() || response.drag_stopped()) {
            return;
        }
        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
        let anchor = if response.clicked() || response.drag_started() {
            let near = visible
                .iter()
                .enumerate()
                .map(|(i, p)| (i + a, plot.xy(*p).distance(start)))
                .filter(|(_, d)| *d <= 8.)
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .map(|v| v.0);
            if let Some(i) = near {
                self.view.level = Some((self.view.track, v.points[i].at));
                if response.clicked() {
                    return;
                }
            }
            near
        } else if let Some(i) = selected {
            Some(i)
        } else {
            return;
        };
        let mut value = plot.point(pos, snap);
        if let Some(i) = anchor {
            let current = v.points[i];
            if (plot.x(current.at) - pos.x).abs() <= 0.25 {
                value.at = current.at
            }
        }
        self.put_level(v.clone(), anchor, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_positions_use_bars_beats_and_ticks_in_the_current_group() {
        for (text, at) in [
            ("1", 0),
            ("1.4.959", BAR - 1),
            ("2.3", 6 * PPQ),
            ("60001.1.000", END),
        ] {
            assert_eq!(parse_position(text), Some(at as f64));
            assert_eq!(parse_position(&bars(at)), Some(at as f64));
        }
        for text in [
            "1.0",
            "0",
            "1.1.1.1",
            "1.5",
            "60001.1.001",
            "1.1.960",
            "2.-1",
            "18446744073709551615",
        ] {
            assert_eq!(parse_position(text), None);
        }
    }
}
