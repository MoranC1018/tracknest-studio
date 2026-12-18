//! Stereo source editor in Create. Dragging a range changes only the view.
//! A gain, silence or routing action commits through the normal edit command.
use super::arrange::draw_peaks;
use super::editor::{source_time, trim_field};
use super::ui::*;
use super::wave::{self, Window};
use super::*;
use crate::channels::{Action, Layout, Route, Span, DIRECT};
use egui::{pos2, vec2, DragValue, RichText, Sense, Stroke, Ui};

#[path = "click_ui.rs"]
mod clicks;
#[path = "curve_ui.rs"]
mod curve;
#[path = "correction_ui.rs"]
mod local;
#[path = "noise_ui.rs"]
mod room;
#[path = "time_ui.rs"]
mod timing;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    #[default]
    Trim,
    Range,
    Repair,
    Noise,
    Curve,
    Mix,
    Timing,
    Correct,
}
#[derive(Default)]
pub(super) struct WaveView {
    block: Id,
    source: String,
    key: String,
    tool: Tool,
    requested: Option<(Id, Tool)>,
    ranges: [[u64; 2]; 2],
    selected: Option<usize>,
    db: f32,
    target_db: f32,
    join: Id,
    point: Option<(usize, u64)>,
    timing: timing::Draft,
    correction: local::Draft,
    search: Option<clicks::Search>,
    noise: room::Draft,
    window: Window,
    pub(super) detail: wave::Detail,
    jump: Option<(usize, u64)>,
}
impl WaveView {
    fn select(&mut self, side: Option<usize>) {
        if side.is_none() {
            let bounds = self.ranges[self.selected.unwrap_or(0)];
            self.ranges = [bounds; 2];
        }
        if self.selected != side {
            self.point = None;
        }
        self.selected = side;
    }
    fn set(&mut self, bounds: [u64; 2]) {
        if let Some(i) = self.selected {
            self.ranges[i] = bounds
        } else {
            self.ranges = [bounds; 2]
        }
    }
    fn bounds(&self) -> [u64; 2] {
        self.ranges[self.selected.unwrap_or(0)]
    }
}

struct SourceView {
    total: u64,
    rate: u32,
    count: u16,
    peaks: Option<[wave::Peak; 2]>,
    compact: bool,
}
impl Studio {
    fn zoom_controls(
        &mut self,
        ui: &mut Ui,
        view: &mut WaveView,
        info: &SourceView,
        trim: [u64; 2],
    ) {
        let total = info.total;
        let range = matches!(
            view.tool,
            Tool::Range | Tool::Repair | Tool::Noise | Tool::Correct
        );
        let [from, to] = if range { view.bounds() } else { trim };
        let center = view
            .point
            .filter(|_| view.tool == Tool::Curve)
            .map_or(from + (to - from) / 2, |(_, f)| f);
        let fit = Window::all(total);
        let w = view.window;
        let anchor = if w == fit { center } else { w.center() };
        ui.separator();
        hint(ui, "Zoom");
        let controls = [
            (
                "−",
                "out",
                "Zoom out around the middle of the view",
                Window::at(total, anchor, w.width() * 2),
            ),
            (
                "+",
                "in",
                "Zoom in around the middle of the view",
                Window::at(total, anchor, w.width().div_ceil(2).max(8)),
            ),
            ("Fit", "fit", "Show the full input before trim", fit),
            (
                if range { "To range" } else { "To trim" },
                "range",
                "Show the selected region without changing its sound",
                Window::at(total, from + (to - from) / 2, (to - from).max(8)),
            ),
            (
                "Samples",
                "samples",
                "Inspect 64 source frames around the selection",
                Window::at(total, center, 64),
            ),
        ];
        for (label, key, tip, next) in controls {
            let b = ui.add_enabled(w != next, egui::Button::new(label));
            self.mark(
                if key == "fit" || key == "samples" {
                    format!("wave-{key}")
                } else {
                    format!("wave-zoom-{key}")
                },
                b.rect,
            );
            if b.on_hover_text(tip).clicked() {
                view.window = next
            }
        }
    }
    fn wave_navigator(&mut self, ui: &mut Ui, view: &mut WaveView, info: &SourceView) {
        let current = view.window;
        if current == Window::all(info.total) {
            return;
        }
        ui.horizontal_wrapped(|ui|{
            let n=current.width();
            let max=info.total-n;
            let mut start=current.start;
            let step=n.div_ceil(2);
            let back=ui.add_enabled(start>0,egui::Button::new("‹"));
            self.mark("wave-pan-left",back.rect);
            if back.on_hover_text("Pan left by half a view").clicked(){start=start.saturating_sub(step)}
            let fwd=ui.add_enabled(start<max,egui::Button::new("›"));
            self.mark("wave-pan-right",fwd.rect);
            if fwd.on_hover_text("Pan right by half a view").clicked(){start=(start+step).min(max)}
            let first=ui.add(DragValue::new(&mut start).range(0..=max).prefix("First frame ").speed(1.));
            self.mark("wave-page",first.rect);
            first.on_hover_text("Drag one frame at a time or type the first visible frame. This moves the view only.");
            let slide=ui.add(egui::Slider::new(&mut start,0..=max).show_value(false).smart_aim(false));
            self.mark("wave-scroll",slide.rect);
            if start!=current.start{
                view.window=current.pan(info.total,start);
            }
            hint(ui,format!("{n} frames   /   {} – {}",source_time(start,info.rate),source_time(start+n,info.rate)));
        });
    }
    pub(super) fn select_wave_tool(&mut self, mode: Tool) {
        self.wave.requested = Some((self.focus, mode));
    }
    pub(super) fn edit_wave(&mut self, ui: &mut Ui, block: &mut Block) -> bool {
        let Kind::Audio {
            source,
            from,
            to,
            channels,
            ..
        } = &block.kind
        else {
            return false;
        };
        let requested = self
            .wave
            .requested
            .take()
            .filter(|(id, _)| *id == block.id)
            .map(|(_, tool)| tool);
        let raw = requested.map_or(
            self.wave.block == block.id && self.wave.tool == Tool::Noise,
            |mode| mode == Tool::Noise,
        );
        let input = if raw {
            source.as_str()
        } else {
            block.input_source().unwrap_or(source)
        };
        let a = &self.session.p.media[input];
        let raw_route;
        let hearing = if raw {
            raw_route = Arc::new(Route::default());
            &raw_route
        } else {
            channels
        };
        let waveform_key = self.peaks.request(input, hearing);
        let peaks = self
            .peaks
            .values
            .get(&waveform_key)
            .filter(|v| !v.bins.is_empty())
            .map(|v| v.peaks);
        let info = SourceView {
            total: a.frames,
            rate: a.rate,
            count: a.channels,
            peaks,
            compact: ui.ctx().screen_rect().height() < 710.,
        };
        let stereo = a.channels == 2;
        let layout = channels.layout;
        let one = if stereo { layout.input() } else { Some(0) };
        let mut view = std::mem::take(&mut self.wave);
        if view.block != block.id || view.source != *source {
            view = WaveView {
                block: block.id,
                source: source.clone(),
                window: Window::all(info.total),
                ranges: [[*from, *to]; 2],
                selected: one,
                target_db: -1.,
                ..Default::default()
            };
        }
        if let Some(tool) = requested {
            view.tool = tool
        }
        if view.key != waveform_key {
            view.key = waveform_key;
            view.detail = Default::default();
        }
        if let Some(i) = one {
            view.selected = Some(i)
        }
        if view.tool == Tool::Mix && one.is_some() {
            view.tool = Tool::Trim
        }
        let peak = peaks.map(|p| {
            let i = one.unwrap_or(usize::from(p[1].magnitude > p[0].magnitude));
            (i, p[i])
        });
        let offline = matches!(a.data, Content::Offline);
        let narrow = ui.available_width() < 930.;
        ui.horizontal_wrapped(|ui| {
            if narrow {
                ui.spacing_mut().button_padding.x = 6.;
                ui.spacing_mut().item_spacing.x = 5.;
            }
            ui.heading(if one.is_some() && !stereo {
                if narrow {
                    "Mono take"
                } else {
                    "Original take"
                }
            } else {
                layout.label()
            });
            hint(
                ui,
                if narrow {
                    format!(
                        "{} Hz   {:.2} s",
                        info.rate,
                        info.total as f64 / info.rate as f64
                    )
                } else {
                    format!(
                        "{} Hz  /  {}  /  {:.2} s",
                        info.rate,
                        if stereo { "stereo source" } else { "mono" },
                        info.total as f64 / info.rate as f64
                    )
                },
            );
            ui.separator();
            let label = if offline {
                "Source offline".to_owned()
            } else {
                let value = peak.map_or_else(
                    || "…".to_owned(),
                    |(_, p)| super::recording::dbfs(p.magnitude),
                );
                format!(
                    "{}  {value}",
                    if narrow {
                        "Peak"
                    } else if raw {
                        "Original peak"
                    } else if channels.corrected() {
                        "Edited peak"
                    } else if block.noise().is_some() && !channels.repaired() {
                        "Cleaned peak"
                    } else if channels.repaired() {
                        "Repaired peak"
                    } else {
                        "Source peak"
                    }
                )
            };
            let hue = if offline || peak.is_some_and(|(_, p)| p.magnitude >= 1.) {
                CORAL
            } else {
                MINT
            };
            let level = ui
                .add_enabled(
                    peak.is_some() && !offline,
                    egui::Button::new(RichText::new(label).size(12.5).color(hue)).frame(false),
                )
                .on_hover_text(if raw {
                    "Go to the highest sample of the original input."
                } else {
                    "Go to the highest input sample after repairs, before fades, gain and mixing."
                });
            self.mark("source-peak", level.rect);
            if level.clicked() {
                if let Some((side, reading)) = peak {
                    view.jump = Some((side, reading.frame));
                }
            }
            self.zoom_controls(ui, &mut view, &info, [*from, *to]);
        });
        let mut derive = None;
        ui.horizontal_wrapped(|ui|{
            if narrow{ui.spacing_mut().button_padding.x=4.;ui.spacing_mut().item_spacing.x=4.;}
            for (name,key,mode) in [("Trim","channel-trim",Tool::Trim),("Time & pitch","channel-time",Tool::Timing),("Correct a note","channel-correct",Tool::Correct),("Edit range","channel-range",Tool::Range),("Repair","channel-repair",Tool::Repair),("Noise","channel-noise",Tool::Noise),("Gain curve","channel-curve",Tool::Curve),("Channel mix","channel-mix",Tool::Mix)]{
                if mode==Tool::Mix && one.is_some(){continue}
                let b=pill(ui,name,view.tool==mode,MINT);self.mark(key,b.rect);
                if b.clicked() && view.tool!=mode{
                    view.tool=mode;
                    self.tell(match mode{
                        Tool::Trim=>"Trim keeps the original recording. Drag either boundary to adjust the part.",
                        Tool::Timing=>"Adjust the whole block, including linked uses. Hear a change before applying it.",
                        Tool::Correct=>"Drag over one recorded note. For timing, include quiet space to move the phrase.",
                        Tool::Range=>"Select an input and range to set gain, fade or silence it.",
                        Tool::Repair=>"Repairs change this block and its linked copies. Deep Copy first to change one occurrence.",
                        Tool::Noise=>"Select 0.1 to 10 seconds of background alone. Sample and compare before applying.",
                        Tool::Curve=>"Click to add a gain point. Drag to shape the phrase, or type the frame and level.",
                        Tool::Mix=>"Each row controls one output. Each column is an input."
                    });
                }
            }
            if matches!(view.tool,Tool::Range|Tool::Curve|Tool::Repair|Tool::Noise|Tool::Correct) && one.is_none(){
                ui.separator();
                for (label,side) in [("Both",None),("L",Some(0)),("R",Some(1))]{
                    let b=pill(ui,label,view.selected==side,BLUE);
                    self.mark(format!("range-{label}"),b.rect);
                    if b.on_hover_text("Both edits the two inputs together. Choose one side to keep the other unchanged.").clicked(){view.select(side)}
                }
            }else if view.tool!=Tool::Timing && stereo && layout==Layout::Stereo{
                ui.separator();
                for (label,key,action,tip) in [
                    ("Split L/R","channel-split",Action::Split,"Two editable blocks. Each retains its contribution to the stereo mix."),
                    ("Extract L","channel-left",Action::ExtractLeft,"New mono block from the left input before the routing matrix."),
                    ("Extract R","channel-right",Action::ExtractRight,"New mono block from the right input before the routing matrix."),
                    ("Make mono","channel-mono",Action::Downmix,"New mono block from the average of the two outputs. Opposite polarities can cancel.")
                ]{
                    let button=ui.button(label);self.mark(key,button.rect);
                    if button.on_hover_text(tip).clicked(){derive=Some(action)}
                }
            }else if view.tool!=Tool::Timing && layout.part(){
                ui.separator();
                self.join_parts(ui,block,&mut view,&mut derive);
            }
        });
        if view.tool == Tool::Correct {
            local::first_edit(&mut view, channels, [*from, *to]);
        }
        let mut changed = false;
        view.detail
            .request_input(&self.session.p.media[input], hearing, view.window);
        let first = one.unwrap_or(0);
        let last = one.unwrap_or(1);
        for i in first..=last {
            changed |= self.channel_row(ui, block, &info, &mut view, i);
        }
        self.wave_navigator(ui, &mut view, &info);
        match view.tool {
            Tool::Trim => changed |= self.source_trim(ui, block, &info),
            Tool::Range | Tool::Repair | Tool::Noise | Tool::Correct => {
                changed |= self.range_tools(ui, block, &info, &mut view)
            }
            Tool::Curve => changed |= self.curve_tools(ui, block, &info, &mut view),
            Tool::Mix => changed |= self.source_mix(ui, block),
            Tool::Timing => self.time_pitch_controls(ui, block, &mut view.timing),
        }
        if let Some((side, frame)) = view.jump.take() {
            if view.tool != Tool::Noise {
                view.tool = Tool::Range;
            }
            view.selected = Some(side);
            view.set([frame, frame + 1]);
            view.window = Window::at(info.total, frame, 64);
            let which = if !stereo {
                "Mono"
            } else if side == 0 {
                "Left"
            } else {
                "Right"
            };
            self.tell(format!("{which} input peak at frame {frame}. One sample selected. The recording is unchanged."));
        }
        self.wave = view;
        if let Some(action) = derive {
            if let Some(id) = self.apply(Command::Channels {
                block: block.id,
                action,
            }) {
                self.search.clear();
                self.edit(id);
                self.tell(match action {
                    Action::Split=>"Two independent parts added to Blocks. Place both together to hear the complete mix.",
                    Action::Join(_)=>"Joined into a new editable stereo block. The two parts are still in Blocks.",
                    Action::Downmix=>"Mono mix added to Blocks. The stereo original is unchanged.",
                    _=>"A separate mono input is in Blocks. The stereo original is unchanged.",
                });
            }
        }
        changed
    }

    fn join_parts(
        &mut self,
        ui: &mut Ui,
        b: &Block,
        view: &mut WaveView,
        action: &mut Option<Action>,
    ) {
        let matches: Vec<_> = self
            .session
            .p
            .blocks
            .values()
            .filter(|q| b.can_join(q))
            .map(|q| (q.id, q.name.as_str()))
            .collect();
        if matches.is_empty() {
            hint(
                ui,
                "Join needs the opposite side with matching trim, speed, time and pitch.",
            );
            return;
        }
        if !matches.iter().any(|v| v.0 == view.join) {
            view.join = if matches.len() == 1 { matches[0].0 } else { 0 }
        }
        let title = matches.iter().find(|v| v.0 == view.join).map_or_else(
            || "Choose a part".to_string(),
            |(id, s)| format!("{s}  ·  #{id}"),
        );
        egui::ComboBox::from_id_salt("other-side")
            .width(156.)
            .selected_text(title)
            .show_ui(ui, |ui| {
                for (id, name) in matches {
                    ui.selectable_value(&mut view.join, id, format!("{name}  ·  #{id}"));
                }
            });
        let join = ui.add_enabled(view.join != 0, egui::Button::new("Join stereo"));
        self.mark("channel-join", join.rect);
        if join
            .on_hover_text("Preserve both edits in a new stereo block. Neither part is replaced.")
            .clicked()
        {
            *action = Some(Action::Join(view.join))
        }
    }

    fn channel_row(
        &mut self,
        ui: &mut Ui,
        b: &mut Block,
        info: &SourceView,
        view: &mut WaveView,
        i: usize,
    ) -> bool {
        let raw = view.tool == Tool::Noise;
        let reduction = b.noise().and_then(|r| r.profiles[i]);
        let Kind::Audio {
            from, to, channels, ..
        } = &mut b.kind
        else {
            return false;
        };
        let two = info.count == 2 && channels.layout.input().is_none();
        let color = if i == 0 { CORAL } else { BLUE };
        let muted = !raw
            && (channels.inputs[i].mute
                || (channels.inputs[1 - i].solo && !channels.inputs[i].solo));
        let h = if two {
            if info.compact {
                68.
            } else {
                86.
            }
        } else {
            if info.compact {
                116.
            } else {
                152.
            }
        };
        let mut changed = false;
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        ui.painter().rect_filled(row, 5., ROW);
        let mut rect = row;
        rect.min.x += 167.;
        {
            let panel = Rect::from_min_max(
                row.min + vec2(6., 4.),
                pos2(rect.left() - 4., row.bottom() - 1.),
            );
            // The full waveform row already advanced the parent cursor.
            // A separate child draws controls without moving that cursor back.
            {
                let mut strip =
                    ui.new_child(egui::UiBuilder::new().id_salt(("input", i)).max_rect(panel));
                let ui = &mut strip;
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if info.count == 1 {
                            "MONO"
                        } else if i == 0 {
                            "LEFT"
                        } else {
                            "RIGHT"
                        })
                        .size(12.)
                        .strong()
                        .color(color),
                    );
                    if let Some(reading) = info.peaks {
                        let text = super::recording::dbfs(reading[i].magnitude);
                        let color = if reading[i].magnitude >= 1. {
                            CORAL
                        } else {
                            MINT
                        };
                        let label = RichText::new(text).size(11.5).monospace().color(color);
                        let level =
                            ui.add(egui::Button::new(label).frame(false))
                                .on_hover_text(if raw {
                                    "Highest original sample"
                                } else {
                                    "Go to this input’s highest sample after source repairs"
                                });
                        self.mark(format!("channel-peak-{i}"), level.rect);
                        if level.clicked() {
                            view.jump = Some((i, reading[i].frame));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if raw {
                        room::input_label(ui, reduction);
                        return;
                    }
                    ui.spacing_mut().button_padding.x = 5.;
                    let input = &channels.inputs[i];
                    let (mut db, mut mute, mut solo, mut invert) =
                        (input.db, input.mute, input.solo, input.invert);
                    let gain = ui.add(
                        DragValue::new(&mut db)
                            .range(-90.0..=24.)
                            .fixed_decimals(1)
                            .speed(0.1)
                            .suffix(" dB"),
                    );
                    self.mark(format!("channel-gain-{i}"), gain.rect);
                    let mut edited = gain.changed();
                    gain.on_hover_text(
                        "Input gain before channel routing. Click to type, drag to adjust.",
                    );
                    for (tag, key, tip, val) in [
                        ("M", "mute", "Mute this input", &mut mute),
                        ("S", "solo", "Solo this input in the block", &mut solo),
                        (
                            "Ø",
                            "invert",
                            "Invert the polarity of this input",
                            &mut invert,
                        ),
                    ] {
                        if key == "solo" && !two {
                            continue;
                        }
                        let response = pill(ui, tag, *val, if tag == "M" { CORAL } else { GOLD });
                        self.mark(format!("channel-{key}-{i}"), response.rect);
                        if response.on_hover_text(tip).clicked() {
                            *val = !*val;
                            edited = true
                        }
                    }
                    if edited {
                        let v = &mut Arc::make_mut(channels).inputs[i];
                        (v.db, v.mute, v.solo, v.invert) = (db, mute, solo, invert);
                        changed = true;
                    }
                });
            }
            ui.painter()
                .vline(rect.left() - 1., row.y_range(), Stroke::new(1.0_f32, EDGE));
        }
        let canvas = rect.shrink2(vec2(2., 3.));
        let response = ui.interact(canvas, ui.id().with(("wave", i)), Sense::click_and_drag());
        self.mark(format!("channel-wave-{i}"), canvas);
        let painter = ui.painter_at(canvas);
        let range = matches!(
            view.tool,
            Tool::Range | Tool::Repair | Tool::Noise | Tool::Correct
        );
        let bounds = if range { view.ranges[i] } else { [*from, *to] };
        let selected = !range || view.selected.is_none_or(|s| s == i);
        let window = view.window;
        let (left, right) = (window.x(canvas, bounds[0]), window.x(canvas, bounds[1]));
        let selection = Rect::from_min_max(pos2(left, canvas.top()), pos2(right, canvas.bottom()));
        if selected && selection.is_positive() {
            painter.rect_filled(
                selection,
                0.,
                color.gamma_multiply(if range { 0.23 } else { 0.11 }),
            );
        }
        let wave = canvas.shrink2(vec2(0., 4.));
        let (bins, loading) = if window == Window::all(info.total) {
            let full = self.peaks.values.get(&view.key);
            (
                full.map(|data| &data.bins).filter(|data| !data.is_empty()),
                if full.is_some() {
                    "Source unavailable"
                } else {
                    "Reading waveform…"
                },
            )
        } else {
            match view.detail.get(window) {
                Some(Ok(data)) => (Some(data), ""),
                Some(Err(why)) => (None, why.as_str()),
                None => (None, "Reading detail…"),
            }
        };
        let mut response = response;
        if let Some(data) = bins {
            let points = window.shows_points(wave) && data.len() as u64 == window.width();
            let draw = |target: &egui::Painter, ink: egui::Color32| {
                if points {
                    wave::plot_samples(target, wave, data, i, ink)
                } else {
                    draw_peaks(target, wave, data, 0.0..1.0, Some(i), ink)
                }
            };
            draw(&painter, MUTED.gamma_multiply(0.65));
            if !muted {
                let region = if selected { selection } else { canvas };
                if region.is_positive() {
                    draw(&painter.with_clip_rect(region), color)
                }
            }
            if points {
                if let Some(pos) = response.hover_pos() {
                    let sample = window.frame(canvas, pos, true);
                    let v = data[(sample - window.start) as usize][2 * i];
                    let x = (window.x(canvas, sample) + window.x(canvas, sample + 1)) * 0.5;
                    painter.vline(
                        x,
                        canvas.y_range(),
                        Stroke::new(1.0_f32, TEXT.gamma_multiply(0.45)),
                    );
                    response = response.on_hover_text_at_pointer(format!(
                        "Source frame {sample}   ·   {}\nSample {v:+.6}   ·   {}",
                        source_time(sample, info.rate),
                        super::recording::dbfs(v.abs())
                    ));
                }
            }
        } else {
            painter.text(
                wave.center(),
                egui::Align2::CENTER_CENTER,
                loading,
                egui::FontId::proportional(12.5),
                MUTED,
            );
        }
        let mid = canvas.center().y;
        painter.hline(
            canvas.x_range(),
            mid,
            Stroke::new(1.0_f32, TEXT.gamma_multiply(0.22)),
        );
        if raw && selected {
            if let Some(profile) = view.noise.selected {
                let start = window.x(canvas, profile.from);
                let end = window.x(canvas, profile.to);
                let marker = Rect::from_min_max(
                    pos2(start, canvas.bottom() - 4.),
                    pos2(end, canvas.bottom()),
                );
                painter.rect_filled(marker, 0., GOLD);
            }
        }
        if !raw {
            for change in channels.inputs[i].corrections.changes() {
                let region = change.range();
                if region.end <= window.start || region.start >= window.end {
                    continue;
                }
                let x = window.x(canvas, region.start);
                let z = window.x(canvas, region.end);
                let mark = Rect::from_min_max(
                    pos2(x, canvas.bottom() - 5.),
                    pos2(z.max(x + 1.), canvas.bottom()),
                );
                painter.rect_filled(mark, 1., MINT);
                if view.tool == Tool::Correct {
                    self.mark(format!("correction-{i}-{}", region.start), mark);
                    if response
                        .hover_pos()
                        .is_some_and(|pos| (x..z).contains(&pos.x))
                    {
                        let settings = change.settings();
                        response = response.on_hover_text_at_pointer(format!(
                            "Pitch {:+} cents, timing {:+} frames. Click to edit.",
                            settings.cents, settings.frames
                        ));
                    }
                }
            }
        }
        for span in channels.inputs[i].envelope.iter().filter(|_| !raw) {
            if span.to <= window.start || span.from >= window.end {
                continue;
            }
            let a = window.x(canvas, span.from);
            let z = window.x(canvas, span.to);
            let rect = Rect::from_min_max(pos2(a, canvas.top()), pos2(z, canvas.bottom()));
            let silenced = span.gain == [0.; 2];
            painter.rect_filled(
                rect,
                0.,
                if silenced {
                    PANEL.gamma_multiply(0.94)
                } else {
                    GOLD.gamma_multiply(0.08)
                },
            );
            let y =
                |g: f32| canvas.bottom() - 2. - (canvas.height() - 4.) * (g * 0.7).clamp(0., 1.);
            painter.line_segment(
                [
                    pos2(a, y(span.value(span.from.max(window.start)))),
                    pos2(z, y(span.value(span.to.min(window.end) - 1))),
                ],
                Stroke::new(1.8_f32, GOLD),
            );
            if silenced && rect.width() > 55. {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Silent",
                    egui::FontId::proportional(12.),
                    GOLD,
                );
            }
        }
        if selected {
            for frame in bounds {
                if !window.visible(frame) {
                    continue;
                }
                let x = window.x(canvas, frame);
                painter.vline(
                    x,
                    canvas.y_range(),
                    Stroke::new(2.0_f32, if range { TEXT } else { color }),
                );
            }
        }
        if view.tool == Tool::Curve {
            let response = response.on_hover_cursor(egui::CursorIcon::Crosshair);
            return self.curve_row(channels, view, i, info.total, response) || changed;
        }
        if !raw && (!channels.inputs[i].repairs.empty() || reduction.is_some()) {
            let badge_text = match (channels.inputs[i].repairs.empty(), reduction.is_some()) {
                (true, _) => "Reduced noise",
                (false, true) => "Reduced noise + repaired",
                _ => "Repaired",
            };
            let badge_width = if reduction.is_some() {
                if channels.inputs[i].repairs.empty() {
                    96.
                } else {
                    151.
                }
            } else {
                61.
            };
            let badge = Rect::from_min_size(
                canvas.right_top() + vec2(-badge_width - 4., 3.),
                vec2(badge_width, 16.),
            );
            painter.rect_filled(badge, 3., PANEL);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                badge_text,
                egui::FontId::proportional(11.),
                MINT,
            );
        }
        if !raw && !channels.inputs[i].curve.is_empty() {
            painter.text(
                canvas.left_top() + vec2(5., 2.),
                egui::Align2::LEFT_TOP,
                "Gain curve",
                egui::FontId::proportional(11.),
                MINT,
            );
        }
        if !matches!(view.tool, Tool::Mix | Tool::Timing) {
            if let Some(pointer) = response
                .interact_pointer_pos()
                .filter(|_| response.dragged() || response.clicked())
            {
                let origin = ui
                    .input(|state| state.pointer.press_origin())
                    .unwrap_or(pointer);
                let cell = range && response.clicked();
                let k = window.frame(canvas, pointer, cell);
                let first = window.frame(canvas, origin, cell);
                if range {
                    if cell && view.tool == Tool::Correct && local::recall(view, channels, i, k) {
                        return changed;
                    }
                    if view.selected.is_some() {
                        view.selected = Some(i)
                    }
                    let start = first.min(k).min(window.end - 1);
                    view.set([start, first.max(k).max(start + 1).min(info.total)]);
                } else {
                    let before = (*from, *to);
                    if first.abs_diff(*from) < first.abs_diff(*to) {
                        *from = k.min(*to - 1)
                    } else {
                        *to = k.clamp(*from + 1, info.total)
                    }
                    changed |= before != (*from, *to);
                }
            }
            response.on_hover_cursor(egui::CursorIcon::Crosshair);
        }
        changed
    }

    fn source_trim(&mut self, ui: &mut Ui, block: &mut Block, info: &SourceView) -> bool {
        let (rate, total) = (info.rate, info.total);
        let mut changed = false;
        if let Kind::Audio {
            from, to, speed, ..
        } = &mut block.kind
        {
            ui.horizontal_wrapped(|ui| {
                let head = trim_field(ui, from, 0..=*to - 1, "In ", rate, self.trim_frames);
                self.mark(
                    if self.trim_frames {
                        "trim-frames"
                    } else {
                        "trim-time"
                    },
                    head.rect,
                );
                changed |= head.changed();
                changed |=
                    trim_field(ui, to, *from + 1..=total, "Out ", rate, self.trim_frames).changed();
                let units = pill(ui, "Frames", self.trim_frames, BLUE);
                self.mark("trim-units", units.rect);
                if units
                    .on_hover_text("Switch between time and exact source frame numbers")
                    .clicked()
                {
                    self.trim_frames = !self.trim_frames;
                }
                ui.separator();
                changed |= ui
                    .add(
                        DragValue::new(speed)
                            .range(0.25..=4.)
                            .speed(0.01)
                            .prefix("Speed ")
                            .suffix("×"),
                    )
                    .changed();
                if ui.button("Reset trim").clicked() {
                    *from = 0;
                    *to = total;
                    *speed = 1.;
                    changed = true
                }
            });
        }
        let fx = block.time_pitch();
        if fx != crate::elastic::Settings::default() {
            hint(ui,format!("Time & pitch active   {:.2}%   {:+.2} semitones. Speed also changes pitch and duration.",fx.length*100.,f64::from(fx.cents)/100.));
        } else {
            hint(ui,"Drag an edge or type a time. Trim applies to the whole block. Speed changes pitch and duration.");
        }
        changed
    }

    fn repair_controls(&mut self, ui: &mut Ui, b: &Block, info: &SourceView, view: &mut WaveView) {
        use crate::repair::Action as Repair;
        let [a, z] = view.bounds();
        let side = match (info.count, view.selected) {
            (1, _) => "mono",
            (_, Some(0)) => "left",
            (_, Some(_)) => "right",
            _ => "stereo",
        };
        let any = b.route().is_some_and(|r| {
            r.inputs
                .iter()
                .enumerate()
                .any(|(i, v)| view.selected.is_none_or(|s| s == i) && !v.repairs.empty())
        });
        let mut choice = None;
        ui.horizontal_wrapped(|ui|{
            ui.spacing_mut().button_padding.x=7.;
            ui.spacing_mut().item_spacing.x=6.;
            for (text,key,op,help) in [
                ("Reverse","reverse",Repair::Reverse,"Read these samples in reverse. Keep fades, silence and curve points at their current times."),
                ("Remove DC offset","dc",Repair::RemoveDc,"Subtract the average of each selected input separately. This can raise the peak.")
            ]{
                let action=ui.add_enabled(z-a>1,egui::Button::new(text));
                self.mark(format!("repair-{key}"),action.rect);
                if action.on_hover_text(help).on_disabled_hover_text("Select two or more frames").clicked(){choice=Some(op)}
            }
            ui.separator();
            let level=ui.add(DragValue::new(&mut view.target_db).range(-60.0..=0.).prefix("Peak ").suffix(" dBFS").fixed_decimals(1).speed(0.1));
            self.mark("repair-peak",level.rect);
            level.on_hover_text("Sample peak before range gain, curves and mixing. A value below 0 leaves room for later changes.");
            let normalize=ui.button("Normalize");
            self.mark("repair-normalize",normalize.rect);
            if normalize.on_hover_text("Match the highest input sample to the target. Both channels share a multiplier to preserve stereo balance.").clicked(){choice=Some(Repair::Normalize(view.target_db))}
            ui.separator();
            let clear=ui.add_enabled(any,egui::Button::new(format!("Reset all {side} repairs")));
            self.mark("repair-reset",clear.rect);
            if clear.on_hover_text("Clear source repairs across the entire selected input, including outside this range. Keep trim, range gain and curves.").clicked(){
                choice=Some(Repair::ResetInput)
            }
        });
        self.click_controls(ui, b, info, view, side);
        if let Some(action) = choice {
            self.repair_input(b.id, view.selected, a..z, action)
        }
    }

    fn range_tools(
        &mut self,
        ui: &mut Ui,
        b: &mut Block,
        info: &SourceView,
        view: &mut WaveView,
    ) -> bool {
        let Kind::Audio { from, to, .. } = &b.kind else {
            return false;
        };
        let (mut a, mut z) = (view.bounds()[0], view.bounds()[1]);
        let mut preview = None;
        ui.horizontal_wrapped(|ui| {
            if info.compact{ui.spacing_mut().item_spacing.x=4.;ui.spacing_mut().button_padding.x=5.;}
            let start = trim_field(ui, &mut a, 0..=z - 1, "From ", info.rate, self.trim_frames);
            let end = trim_field(
                ui,
                &mut z,
                a + 1..=info.total,
                "To ",
                info.rate,
                self.trim_frames,
            );
            self.mark("range-in", start.rect);
            self.mark("range-out", end.rect);
            let units = pill(ui, "Frames", self.trim_frames, BLUE);
            self.mark("range-units", units.rect);
            if units.clicked() {
                self.trim_frames = !self.trim_frames
            }
            if ui.button("Select trim").clicked() {
                a = *from;
                z = *to
            }
            if view.tool==Tool::Repair{
                ui.spacing_mut().button_padding.x=6.;
                let short=z-a<=crate::repair::click_limit(info.rate);
                let original=ui.button(if short{"Hear original"}else{"Hear before"});
                self.mark("repair-before",original.rect);
                if original.on_hover_text("Play this range without source repairs. Keep the same gain, fades and routing.").clicked(){preview=Some(true)}
                let current=ui.button(if short{"Hear current"}else{"Hear after"});
                self.mark("repair-after",current.rect);
                if current.on_hover_text("Play this range including the current repairs.").clicked(){preview=Some(false)}
            } else if !matches!(view.tool,Tool::Noise | Tool::Correct) && ui.button("Hear range").on_hover_text("Play only the chosen input or both channels with the block routing.").clicked(){preview=Some(false);}
            hint(
                ui,
                format!(
                    "{}  /  {}",
                    plural((z - a) as usize, "frame"),
                    source_time(z - a, info.rate)
                ),
            );
        });
        view.set([a, z]);
        let mut operation = None;
        if view.tool == Tool::Correct {
            self.correction_controls(ui, b, info, view);
            return false;
        }
        if view.tool == Tool::Noise {
            self.noise_controls(ui, b, view, info);
            return false;
        }
        if view.tool == Tool::Repair {
            self.repair_controls(ui, b, info, view);
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    DragValue::new(&mut view.db)
                        .range(-90.0..=24.)
                        .speed(0.1)
                        .fixed_decimals(1)
                        .suffix(" dB"),
                );
                for (label, key, gain) in [
                    ("Set gain", "gain", [crate::render::amp(view.db); 2]),
                    ("Silence", "silence", [0.; 2]),
                    ("Fade in", "fade-in", [0., 1.]),
                    ("Fade out", "fade-out", [1., 0.]),
                    ("Clear gain", "clear", [1.; 2]),
                ] {
                    let button = ui.button(label);
                    self.mark(format!("range-{key}"), button.rect);
                    if button.clicked() {
                        operation = Some(gain)
                    }
                }
            });
            hint(
                ui,
                if z - a == 1 {
                    "One sample selected. Gain or silence affects just this frame. Drag to select a longer range."
                } else {
                    "Actions replace the range gain only. Clear gain keeps source repairs and the gain curve."
                },
            );
        }
        if let Some(before) = preview {
            self.preview(
                crate::repair::preview(
                    b,
                    info.count,
                    view.selected,
                    if view.tool == Tool::Repair {
                        clicks::context(a..z, info)
                    } else {
                        a..z
                    },
                    before,
                ),
                None,
            );
        }
        if let Some(gain) = operation {
            let before = b.route().unwrap().clone();
            let edit = b.route_mut().unwrap();
            for (i, input) in edit.inputs.iter_mut().enumerate() {
                if view.selected.is_none_or(|side| side == i) {
                    input.set(Span {
                        from: a,
                        to: z,
                        gain,
                    })
                }
            }
            let which = match (info.count, view.selected) {
                (1, _) => "mono",
                (_, Some(0)) => "left",
                (_, Some(_)) => "right",
                _ => "both channels",
            };
            self.tell(format!(
                "Updated {which} from {} to {}. Original kept. Undo to restore.",
                source_time(a, info.rate),
                source_time(z, info.rate)
            ));
            return *before != *edit;
        }
        false
    }

    fn source_mix(&mut self, ui: &mut Ui, block: &mut Block) -> bool {
        let route = block.route().unwrap();
        let mut mix = route.matrix;
        let mut reset = false;
        ui.horizontal_wrapped(|ui|{
            for (title,key,tip) in [("Direct","direct","Restore identity routing. Input gains and range edits stay in place."),("Swap L/R","swap","Exchange the destination rows."),("Crossfeed","cross","Send 15% of each input to the opposite output. Retain 85% on its own side.")]{
                let b=ui.button(title); self.mark(format!("channel-{key}"),b.rect);
                if b.on_hover_text(tip).clicked(){
                    match key{"swap"=>mix.swap(0,1),"cross"=>mix=Route::width(0.7),_=>mix=DIRECT}
                }
            }
            ui.separator();
            let width=(mix[0][0]-mix[0][1]).clamp(0.,2.);
            let custom=mix.iter().flatten().zip(Route::width(width).as_flattened()).any(|(a,b)|(a-b).abs()>0.00001);
            if custom{
                if ui.button("Set width 100%").on_hover_text("This replaces the custom coefficients with standard stereo width.").clicked(){mix=DIRECT}
            }else{
                let mut pct=width*100.;
                let width=ui.add(DragValue::new(&mut pct).speed(0.5).range(0.0..=200.).prefix("Width ").suffix("%").fixed_decimals(1));
                self.mark("channel-width",width.rect);
                if width.on_hover_text("0% averages both inputs. 100% is unchanged. Larger values increase side content and may clip.").changed(){mix=Route::width(pct/100.)}
            }
            let clear=ui.button("Reset inputs");
            if clear.on_hover_text("Set both inputs to 0 dB and clear mute, solo and polarity. Preserve the matrix and range edits.").clicked(){reset=true}
        });
        let hot = mix.iter().any(|row| row[0].abs() + row[1].abs() > 1.00001);
        ui.horizontal_wrapped(|ui|{
            for (o,row) in mix.iter_mut().enumerate(){
                if o>0{ui.separator();}
                ui.label(RichText::new(if o==0{"Left out"}else{"Right out"}).strong().color(if o==0{CORAL}else{BLUE}));
                for (i,coeff) in row.iter_mut().enumerate(){
                    let mut percent=*coeff*100.;
                    let response=ui.add(DragValue::new(&mut percent).speed(0.5).fixed_decimals(1).range(-200.0..=200.).prefix(if i==0{"L  "}else{"R  "}).suffix("%"));
                    self.mark(format!("matrix-{o}-{i}"),response.rect);
                    if response.on_hover_text("Amount from the named input to this output. Negative percentages invert polarity.").changed(){*coeff=percent/100.}
                }
            }
        });
        if hot {
            ui.colored_label(
                GOLD,
                "Inputs may add above full scale. Check master before export.",
            );
        } else {
            hint(ui,"Each output adds its L and R inputs after gain and polarity. Negative values invert the contribution.")
        }
        if reset || mix != route.matrix {
            let old = route.clone();
            let updated = block.route_mut().unwrap();
            updated.matrix = mix;
            if reset {
                for input in &mut updated.inputs {
                    input.db = 0.;
                    input.mute = false;
                    input.solo = false;
                    input.invert = false
                }
            }
            return *updated != *old;
        }
        false
    }
}
