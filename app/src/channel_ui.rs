//! Stereo source editor in Create. Dragging a range changes only the view.
//! A gain, silence or routing action commits through the normal edit command.
use super::arrange::waveform_channel;
use super::editor::{source_time, trim_field};
use super::ui::*;
use super::*;
use crate::channels::{Action, Layout, Route, Span, DIRECT};
use egui::{pos2, vec2, DragValue, RichText, Sense, Stroke, Ui};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tool {
    #[default]
    Trim,
    Range,
    Mix,
}
#[derive(Default)]
pub(super) struct WaveView {
    block: Id,
    source: String,
    tool: Tool,
    ranges: [[u64; 2]; 2],
    selected: Option<usize>,
    db: f32,
    join: Id,
}
impl WaveView {
    fn select(&mut self, side: Option<usize>) {
        if side.is_none() {
            let bounds = self.ranges[self.selected.unwrap_or(0)];
            self.ranges = [bounds; 2];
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
    peaks: Option<[f32; 2]>,
    compact: bool,
}
fn spot(area: Rect, frame: u64, total: u64) -> f32 {
    area.left() + area.width() * (frame as f64 / total as f64) as f32
}
fn tick(area: Rect, point: Pos2, total: u64) -> u64 {
    ((f64::from(point.x - area.left()) / f64::from(area.width())).clamp(0., 1.) * total as f64)
        .round() as u64
}

impl Studio {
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
        let a = &self.session.p.media[source];
        let peaks = self
            .peaks
            .values
            .get(source)
            .filter(|v| !v.is_empty())
            .map(|bins| {
                let mut levels = [0f32; 2];
                for b in bins {
                    levels[0] = levels[0].max(b[0].abs()).max(b[1].abs());
                    levels[1] = levels[1].max(b[2].abs()).max(b[3].abs());
                }
                levels
            });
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
                ranges: [[*from, *to]; 2],
                selected: one,
                ..Default::default()
            };
        }
        if let Some(i) = one {
            view.selected = Some(i)
        }
        if view.tool == Tool::Mix && one.is_some() {
            view.tool = Tool::Trim
        }
        let peak = peaks.map(|v| v[0].max(v[1]));
        let offline = matches!(a.data, Content::Offline);
        ui.horizontal_wrapped(|ui| {
            ui.heading(if one.is_some() && !stereo {
                "Original take"
            } else {
                layout.label()
            });
            hint(
                ui,
                format!(
                    "{} Hz  /  {}  /  {:.2} s",
                    info.rate,
                    if stereo { "stereo source" } else { "mono" },
                    info.total as f64 / info.rate as f64
                ),
            );
            ui.separator();
            let label = if offline {
                "Source offline".into()
            } else if let Some(v) = peak {
                format!("Source peak   {}", super::recording::dbfs(v))
            } else {
                "Source peak   …".into()
            };
            let level = ui
                .label(RichText::new(label).size(12.5).color(
                    if offline || peak.is_some_and(|v| v >= 1.) {
                        CORAL
                    } else {
                        MUTED
                    },
                ))
                .on_hover_text(
                    "Highest sample in the original recording before editing and mixing.",
                );
            self.mark("source-peak", level.rect);
        });
        let mut derive = None;
        ui.horizontal_wrapped(|ui|{
            for (name,key,mode) in [("Trim","channel-trim",Tool::Trim),("Edit range","channel-range",Tool::Range),("Channel mix","channel-mix",Tool::Mix)]{
                if mode==Tool::Mix && one.is_some(){continue}
                let b=pill(ui,name,view.tool==mode,MINT);self.mark(key,b.rect);
                if b.clicked(){view.tool=mode}
            }
            if view.tool==Tool::Range && one.is_none(){
                ui.separator();
                for (label,side) in [("Both",None),("L",Some(0)),("R",Some(1))]{
                    let b=pill(ui,label,view.selected==side,BLUE);
                    self.mark(format!("range-{label}"),b.rect);
                    if b.on_hover_text("Both selects a linked range. Choose one side to keep the other channel unchanged.").clicked(){view.select(side)}
                }
            }else if stereo && layout==Layout::Stereo{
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
            }else if layout.part(){
                ui.separator();
                self.join_parts(ui,block,&mut view,&mut derive);
            }
        });
        let mut changed = false;
        let first = one.unwrap_or(0);
        let last = one.unwrap_or(1);
        for i in first..=last {
            changed |= self.channel_row(ui, block, &info, &mut view, i);
        }
        match view.tool {
            Tool::Trim => changed |= self.source_trim(ui, block, &info),
            Tool::Range => changed |= self.range_tools(ui, block, &info, &mut view),
            Tool::Mix => changed |= self.source_mix(ui, block),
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
                "Join needs the opposite side with matching trim and speed.",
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
        let Kind::Audio {
            from, to, channels, ..
        } = &mut b.kind
        else {
            return false;
        };
        let two = info.count == 2 && channels.layout.input().is_none();
        let color = if i == 0 { CORAL } else { BLUE };
        let muted =
            channels.inputs[i].mute || (channels.inputs[1 - i].solo && !channels.inputs[i].solo);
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
                        let text = super::recording::dbfs(reading[i]);
                        ui.label(
                            RichText::new(text)
                                .size(11.5)
                                .monospace()
                                .color(if reading[i] >= 1. { CORAL } else { MUTED }),
                        )
                        .on_hover_text("Source peak before editing");
                    }
                });
                ui.horizontal(|ui| {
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
        let range = view.tool == Tool::Range;
        let bounds = if range { view.ranges[i] } else { [*from, *to] };
        let selected = !range || view.selected.is_none_or(|s| s == i);
        let (left, right) = (
            spot(canvas, bounds[0], info.total),
            spot(canvas, bounds[1], info.total),
        );
        let selection = Rect::from_min_max(pos2(left, canvas.top()), pos2(right, canvas.bottom()));
        if selected {
            painter.rect_filled(
                selection,
                0.,
                color.gamma_multiply(if range { 0.23 } else { 0.11 }),
            );
        }
        let wave = canvas.shrink2(vec2(0., 4.));
        waveform_channel(
            &painter,
            wave,
            &mut self.peaks,
            &view.source,
            0.0..1.,
            Some(i),
            MUTED.gamma_multiply(0.65),
        );
        if !muted {
            let region = if selected { selection } else { canvas };
            waveform_channel(
                &painter.with_clip_rect(region),
                wave,
                &mut self.peaks,
                &view.source,
                0.0..1.,
                Some(i),
                color,
            );
        }
        let mid = canvas.center().y;
        painter.hline(
            canvas.x_range(),
            mid,
            Stroke::new(1.0_f32, TEXT.gamma_multiply(0.22)),
        );
        for span in &channels.inputs[i].envelope {
            let a = spot(canvas, span.from, info.total);
            let z = spot(canvas, span.to, info.total);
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
                [pos2(a, y(span.gain[0])), pos2(z, y(span.gain[1]))],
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
            for x in [left, right] {
                painter.vline(
                    x,
                    canvas.y_range(),
                    Stroke::new(2.0_f32, if range { TEXT } else { color }),
                );
            }
        }
        if view.tool != Tool::Mix {
            if let Some(pointer) = response
                .interact_pointer_pos()
                .filter(|_| response.dragged() || response.clicked())
            {
                let origin = ui
                    .input(|state| state.pointer.press_origin())
                    .unwrap_or(pointer);
                let k = tick(canvas, pointer, info.total);
                let first = tick(canvas, origin, info.total);
                if range {
                    if view.selected.is_some() {
                        view.selected = Some(i)
                    }
                    let start = first.min(k).min(info.total - 1);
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
        hint(ui,"Drag an edge or type a time. Trim applies to the whole block. Speed changes pitch and duration.");
        changed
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
        let mut play = false;
        ui.horizontal_wrapped(|ui| {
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
            play = ui
                .button("Hear range")
                .on_hover_text(
                    "Preview only the chosen input or both channels with the block routing.",
                )
                .clicked();
            hint(
                ui,
                format!("{} frames  /  {}", z - a, source_time(z - a, info.rate)),
            );
        });
        view.set([a, z]);
        let mut operation = None;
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
        hint(ui,"Drag a range first. An action replaces the gain shape inside that range only. Clear gain restores its original level.");
        if play {
            let mut cut = b.clone();
            if let Kind::Audio {
                from, to, channels, ..
            } = &mut cut.kind
            {
                *from = a;
                *to = z;
                if let Some(i) = view
                    .selected
                    .filter(|_| info.count == 2 && channels.layout.input().is_none())
                {
                    let v = Arc::make_mut(channels);
                    v.inputs[1 - i].mute = true;
                    v.inputs[1 - i].solo = false;
                }
            }
            self.preview(cut, None);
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
            self.tell(format!("Updated {which} from {} to {}. Source audio kept. Undo restores the previous gain.",source_time(a,info.rate),source_time(z,info.rate)));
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
