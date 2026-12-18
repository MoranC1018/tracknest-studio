//! Optional Arrange inspector for the selected track. It shares horizontal
//! coordinates with the clip lanes and leaves all source edits untouched.
use super::{ui::*, *};
use crate::{
    automation::{Motion, Parameter, Point, Volume},
    render::{amp, db},
};
use egui::{
    pos2, vec2, Align2, Button, Color32, DragValue, FontId, Key, Modifiers, Sense, Stroke, Ui,
};

pub(super) fn parse_position(text: &str) -> Option<f64> {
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
pub(super) struct Strip<'a> {
    pub(super) name: &'a str,
    pub(super) mix: Mix,
    volume: &'a Volume,
    motion: &'a Motion,
}
impl<'a> Strip<'a> {
    pub(super) fn get(p: &'a Project, scope: Id, id: Id) -> Option<Self> {
        if scope == 0 {
            if let Some(b) = p.bus(id) {
                return Some(Self {
                    name: &b.name,
                    mix: b.mix,
                    volume: &b.volume,
                    motion: &b.motion,
                });
            }
        }
        let t = p.tracks_in(scope)?.iter().find(|t| t.id == id)?;
        Some(Self {
            name: &t.name,
            mix: t.mix,
            volume: &t.volume,
            motion: &t.motion,
        })
    }
    fn curve(&self, parameter: Parameter) -> &Volume {
        parameter.lane(self.volume, self.motion)
    }
}
fn control_name(parameter: Parameter) -> &'static str {
    match parameter {
        Parameter::Volume => "Volume",
        Parameter::Pan => "Pan",
        Parameter::Delay => "Delay send",
    }
}
fn control_value(parameter: Parameter, value: f32) -> String {
    match parameter {
        Parameter::Volume => gain_name(value),
        Parameter::Delay => format!("{:.1}%", value * 100.),
        Parameter::Pan => pan_name(value as f64 * 100.),
    }
}
fn pan_name(percent: f64) -> String {
    if percent.abs() < 0.05 {
        "Center".into()
    } else {
        format!(
            "{} {:.1}",
            if percent < 0. { "L" } else { "R" },
            percent.abs()
        )
    }
}
fn percent(text: &str, pan: bool) -> Option<f64> {
    let text = text
        .trim()
        .trim_end_matches('%')
        .trim()
        .to_ascii_lowercase();
    let parse = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite());
    if pan {
        if matches!(text.as_str(), "center" | "centre" | "c") {
            return Some(0.);
        }
        for (side, sign) in [("left", -1.), ("right", 1.), ("l", -1.), ("r", 1.)] {
            if let Some(n) = text.strip_prefix(side).or_else(|| text.strip_suffix(side)) {
                return parse(n).filter(|v| *v >= 0.).map(|v| v * sign);
            }
        }
    }
    parse(&text)
}
fn control_field(
    ui: &mut Ui,
    parameter: Parameter,
    chosen: bool,
    point: &mut Point,
) -> egui::Response {
    let mut value = match parameter {
        Parameter::Volume => db(point.gain).max(-90.),
        _ => point.gain * 100.,
    };
    let field = DragValue::new(&mut value)
        .speed(0.1)
        .fixed_decimals(1)
        .update_while_editing(false);
    let (widget,help)=match parameter{
        Parameter::Volume=>(field.range(-90.0..=db(4.))
            .custom_formatter(|n,_|if n<=-90.{"Silent".to_owned()}else{format!("{n:+.1} dB")})
            .custom_parser(|s|s.trim().trim_end_matches("dB").trim().parse().ok()),
            "Relative to the mixer fader. 0 dB leaves its level unchanged. −90 dB sets silence."),
        Parameter::Pan=>(field.range(-100.0..=100.)
            .custom_formatter(|n,_|pan_name(n))
            .custom_parser(|s|percent(s,true)),
            "Type L 40, Center, R 65 or a signed percentage. Bypass returns to the fixed mixer pan."),
        Parameter::Delay=>(field.range(0.0..=100.)
            .custom_formatter(|n,_|format!("{n:.1}%"))
            .custom_parser(|s|percent(s,false)),
            "Amount sent after the fader. 0% stops new echoes. Bypass returns to the fixed mixer send."),
    };
    let r = ui.add_enabled(chosen, widget).on_hover_text(help);
    if r.changed() {
        point.gain = match parameter {
            Parameter::Volume => amp(value).min(4.),
            _ => value / 100.,
        };
    }
    r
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
    parameter: Parameter,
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
        let portion = match self.parameter {
            Parameter::Volume => g.sqrt() * 0.5,
            Parameter::Pan => (g + 1.) * 0.5,
            Parameter::Delay => g,
        };
        self.rect.bottom() - self.rect.height() * portion
    }
    fn xy(self, p: Point) -> Pos2 {
        pos2(self.x(p.at), self.y(p.gain))
    }
    fn point(self, p: Pos2, snap: u64) -> Point {
        let at = ((self.at(p.x) + snap / 2) / snap * snap).min(END);
        let f = ((self.rect.bottom() - p.y) / self.rect.height()).clamp(0., 1.);
        let center = (f - 0.5).abs() * self.rect.height() < 2.;
        let gain = match self.parameter {
            Parameter::Volume => {
                if center {
                    1.
                } else {
                    4. * f * f
                }
            }
            Parameter::Pan => {
                if center {
                    0.
                } else {
                    2. * f - 1.
                }
            }
            Parameter::Delay => f,
        };
        Point { at, gain }
    }
}

impl Studio {
    pub(super) fn lane_id(&self) -> Id {
        self.view
            .automation_bus
            .filter(|_| self.view.volume)
            .unwrap_or(self.view.track)
    }
    fn lane_source(&self) -> Option<Strip<'_>> {
        Strip::get(&self.session.p, self.scope(), self.lane_id())
    }
    pub(super) fn lane_end(&self) -> Option<u64> {
        self.lane_source()?
            .curve(self.view.parameter)
            .points
            .last()
            .map(|p| p.at)
    }
    pub(super) fn open_lane(&mut self, id: Id, parameter: Parameter) {
        if self.recording() {
            return;
        }
        let p = &self.session.p;
        let id = if id == 0 {
            p.tracks_in(self.scope())
                .and_then(|tracks| tracks.first())
                .map_or(0, |t| t.id)
        } else {
            id
        };
        let Some(row) = Strip::get(p, self.scope(), id) else {
            self.tell("Select a track or bus to automate.");
            return;
        };
        let first = row.curve(parameter).points.first().map(|pt| (id, pt.at));
        let bus = p.bus(id).is_some();
        self.page = Page::Arrange;
        self.view.automation_bus = bus.then_some(id);
        if !bus {
            self.view.track = id;
            self.view.reveal = Some(id);
        }
        self.view.level = first;
        self.view.parameter = parameter;
        self.view.cycle.open = false;
        self.view.volume = true;
        self.tell(if self.scope() != 0 {
            "Points follow group beats. All linked copies use this curve."
        } else {
            match parameter {
                Parameter::Volume => {
                    "Click to add points. Drag to move them. Shift ignores snap. A closes the lane."
                }
                Parameter::Pan => {
                    "Drag up for right or down for left. Bypass restores the mixer pan."
                }
                Parameter::Delay => {
                    "Raise the send for a word or beat. At 0% existing echoes fade naturally."
                }
            }
        });
    }
    pub(super) fn toggle_volume(&mut self) {
        if self.view.volume {
            self.view.volume = false;
            self.view.level = None;
            self.view.automation_bus = None;
        } else {
            self.open_lane(self.view.track, Parameter::Volume)
        }
    }
    fn selected_level(&self, v: &Volume) -> Option<usize> {
        let (id, at) = self.view.level?;
        if id != self.lane_id() {
            return None;
        }
        v.points.binary_search_by_key(&at, |p| p.at).ok()
    }
    fn save_levels(&mut self, mut value: Volume, at: Option<u64>) {
        let track = self.lane_id();
        let parameter = self.view.parameter;
        if value.points.is_empty() {
            value.bypass = false
        }
        let Some(row) = self.lane_source() else {
            return;
        };
        if value == *row.curve(parameter)
            || self
                .apply(Command::Automate {
                    strip: track,
                    parameter,
                    curve: value,
                })
                .is_some()
        {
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
        let Some(strip) = self.lane_source() else {
            return;
        };
        let gain = self.view.parameter.sample(&v, at, strip.mix);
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
        let Some(t) = self.lane_source() else {
            return true;
        };
        let parameter = self.view.parameter;
        let v = t.curve(parameter).clone();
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
                    _ => {
                        let up = key == Key::ArrowUp;
                        let step = if up { by } else { -by };
                        p.gain = match parameter {
                            Parameter::Volume if up => amp(db(p.gain).max(-90.) + by).min(4.),
                            Parameter::Volume => amp(db(p.gain) - by),
                            Parameter::Pan => (p.gain + step * 0.01).clamp(-1., 1.),
                            Parameter::Delay => (p.gain + step * 0.01).clamp(0., 1.),
                        }
                    }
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
        self.view.level = Some((self.lane_id(), at))
    }
    pub(super) fn volume_panel(&mut self, ui: &mut Ui, header: f32) {
        let id = self.lane_id();
        let parameter = self.view.parameter;
        let Some(strip) = self.lane_source() else {
            self.toggle_volume();
            return;
        };
        let name = strip.name.to_owned();
        let mix = strip.mix;
        let v = strip.curve(parameter).clone();
        let controls = [
            (Parameter::Volume, "lane-volume"),
            (Parameter::Pan, "lane-pan"),
            (Parameter::Delay, "lane-delay"),
        ]
        .map(|(param, tag)| {
            (
                param,
                tag,
                !strip.curve(param).empty(),
                strip.curve(param).bypass,
            )
        });
        let mut change = None;
        let chosen = self.selected_level(&v);
        let mut active = chosen.map(|i| v.points[i]).unwrap_or_else(|| Point {
            at: self.view.cursor,
            gain: parameter.sample(&v, self.view.cursor, mix),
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
            for (param,tag,written,skipped) in controls {
                let mut label=control_name(param).to_owned();
                if written {label.push_str(if skipped {" ○"}else{" •"});}
                let b=pill(ui,&label,parameter==param,LILAC);
                self.mark(tag,b.rect);
                if b.on_hover_text(if skipped{"Points saved, bypassed"}else if written{"Reading this curve"}else{"Show this lane"}).clicked() && parameter!=param{change=Some(param);}
            }
            // A short numeric label must never pull the Done button back
            // onto the top line in the middle of a drag.
            if width<970. {
                if ui.available_width()>190. {
                    hint(ui,if v.bypass{"Bypassed"}else if v.points.is_empty(){"Click to add a point"}else if self.view.scope==0{"Follows song beats"}else{"Follows group beats"});
                }
                ui.end_row();
            }else{
                ui.separator();
            }
            let back=ui.add_enabled(!v.points.is_empty(),Button::new("Prev"));
            self.mark("volume-prev",back.rect);
            prev=back.on_hover_text("Select the previous point").clicked();
            let forward=ui.add_enabled(!v.points.is_empty(),Button::new("Next"));
            self.mark("volume-next",forward.rect);
            next=forward.on_hover_text("Select the next point").clicked();
            let time=ui.add_enabled(chosen.is_some(),DragValue::new(&mut active.at)
                .range(lo..=hi).speed(1.).custom_formatter(|n,_|bars(n.round() as u64))
                .custom_parser(parse_position).update_while_editing(false));
            self.mark("volume-position",time.rect);
            set|=time.changed();
            time.on_hover_text("Bar.beat.tick in this arrangement. Type 2.3 for bar two, beat three. Shift and arrows move by one tick.");
            let field=control_field(ui,parameter,chosen.is_some(),&mut active);
            self.mark(if parameter==Parameter::Volume{"volume-db"}else{"lane-value"},field.rect);
            set|=field.changed();
            let insert=ui.button("+ Point");
            self.mark("volume-add",insert.rect);
            add=insert.on_hover_text("Add a point at the playhead without changing the current value. Enter also adds one.").clicked();
            let del=ui.add_enabled(chosen.is_some(),Button::new("Remove"));
            self.mark("volume-remove",del.rect);
            remove=del.on_hover_text("Remove the selected point (Delete)").clicked();
            let bypass_button=ui.add_enabled_ui(!v.points.is_empty(),|ui|pill(ui,"Bypass",v.bypass,GOLD)).inner;
            self.mark("volume-bypass",bypass_button.rect);
            bypass=bypass_button.on_hover_text("Ignore these points during playback and export. Preserve all points.").clicked();
            let reset=ui.add_enabled(!v.points.is_empty(),Button::new("Clear"));
            self.mark("volume-clear",reset.rect);
            clear=reset.on_hover_text("Clear only the current curve. Undo restores the points.").clicked();
            let exit=pill(ui,"Done",true,MINT);
            self.mark("volume-done",exit.rect);
            done=exit.on_hover_text("Return to clip controls (A)").clicked();
            if width>=970. && ui.available_width()>190.{
                hint(ui,if v.bypass{"Bypassed"}else if v.points.is_empty(){"No automation"}else if self.view.scope==0{"Follows song beats"}else{"Follows group beats"});
            }
        });
        if let Some(next) = change {
            self.open_lane(id, next);
            return;
        }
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
        self.draw_volume(ui, header, &name, &v, mix);
    }

    fn draw_volume(&mut self, ui: &mut Ui, header: f32, name: &str, v: &Volume, mix: Mix) {
        let parameter = self.view.parameter;
        let sample = |tick| parameter.sample(v, tick, mix);
        let kind = if self.view.automation_bus.is_some() {
            "BUS"
        } else {
            "TRACK"
        };
        let title = match parameter {
            Parameter::Volume => "VOLUME",
            Parameter::Pan => "PAN",
            Parameter::Delay => "DELAY SEND",
        };
        let labels = match parameter {
            Parameter::Volume => [("+12", 4.), ("0 dB", 1.), ("Silent", 0.)],
            Parameter::Pan => [("Right", 1.), ("Center", 0.), ("Left", -1.)],
            Parameter::Delay => [("100%", 1.), ("50%", 0.5), ("0%", 0.)],
        };
        let h = (ui.available_height() - 3.).clamp(86., 220.);
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let area = Rect::from_min_max(all.min + vec2(header, 0.), all.max);
        let rect = area.shrink2(vec2(0., 10.));
        let plot = Plot {
            parameter,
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
            format!("{kind} {title}"),
            FontId::proportional(11.),
            color,
        );
        p.with_clip_rect(Rect::from_min_max(
            all.min,
            pos2(area.left() - 54., all.bottom()),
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
            format!("Now {}", control_value(parameter, sample(self.view.cursor)))
        };
        p.text(
            all.min + vec2(10., 51.),
            Align2::LEFT_TOP,
            now,
            FontId::monospace(11.),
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
            plot.y(labels[1].1),
            Stroke::new(1.0_f32, MUTED.gamma_multiply(0.45)),
        );
        let a = v.points.partition_point(|p| p.at < plot.left);
        let b = v.points.partition_point(|p| p.at <= end);
        let visible = &v.points[a..b];
        let selected = self.selected_level(v);
        // A linear-amplitude trajectory bends on this square-root display.
        // Subdivide only visible segments, always including exact breakpoints.
        let mut path = vec![pos2(rect.left(), plot.y(sample(plot.left)))];
        let mut prev = plot.left;
        for t in visible.iter().map(|p| p.at).chain([end]) {
            let first = plot.x(prev);
            let last = plot.x(t);
            let x = sample(prev);
            let y = sample(t);
            let steps = if x == y || parameter != Parameter::Volume {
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
            path.push(pos2(rect.right(), plot.y(sample(end))))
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
                match parameter {
                    Parameter::Volume => "Click to add points  ·  Drag to shape the volume",
                    Parameter::Pan => "Click to add points  ·  Drag up for right or down for left",
                    Parameter::Delay => "Click to add points  ·  Raise the send for an echo",
                },
                FontId::proportional(13.),
                TEXT,
            );
        }
        for (i, (label, gain)) in labels.into_iter().enumerate() {
            // Reserve the left gutter so a last point remains editable at every level.
            let box_rect = p.text(
                pos2(rect.left() - 11., plot.y(gain)),
                Align2::RIGHT_CENTER,
                label,
                FontId::monospace(10.5),
                MUTED,
            );
            if self.silent {
                self.mark(format!("lane-axis-{i}"), box_rect);
            }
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
                ui.id().with(("automation", self.lane_id(), parameter)),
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
                self.view.level = Some((self.lane_id(), v.points[i].at));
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
    fn signed_and_named_pan_positions_ignore_case_and_reject_invalid_numbers() {
        for (text, value) in [
            ("left 40", -40.),
            ("36 R", 36.),
            (" L 10.5%", -10.5),
            ("center", 0.),
            ("centre", 0.),
            ("C", 0.),
            ("RIGHT 80", 80.),
            ("-14.6", -14.6),
        ] {
            assert_eq!(percent(text, true), Some(value));
        }
        for text in ["left -2", "r -3", "center left", "L", "NaN", "inf", "1e999"] {
            assert!(percent(text, true).is_none());
        }
        assert_eq!(percent("41.3%", false), Some(41.3));
        assert_eq!(percent("R 40", false), None);
    }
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
