//! Select one passage. Input always needs a separate, visible Start action.
use super::{ui::*, *};
use crate::punch::{Lead, Prepared, Punch, MAX_PASSES};
use egui::{pos2, vec2, Align2, Button, FontId, RichText, Sense, Stroke, Ui};

#[derive(Clone, Copy)]
pub(super) struct Setup {
    pub(super) range: Punch,
    pub(super) frames: bool,
    bounds: (u64, u64),
    project: Id,
    rev: u64,
    drag: Option<u64>,
    snap: bool,
    invalid_reset: bool,
}

impl Setup {
    fn new(app: &Studio, main: Option<Id>) -> Result<Self> {
        let p = &app.session.p;
        let range = if let Some(id) = main {
            Punch::over(p, id)?
        } else {
            let mut request = Punch::at(p, app.view.cursor, app.bars)?;
            request.passes = 2;
            request
        };
        Ok(Self {
            range,
            frames: false,
            bounds: (range.from, range.to),
            project: p.id,
            rev: app.session.rev,
            drag: None,
            snap: false,
            invalid_reset: false,
        })
    }
    fn with_mark(self, app: &Studio, span: formats::Excerpt) -> Result<Self> {
        let mut next = self;
        next.range.from = span.start;
        next.range.to = span.end;
        next.drag = None;
        next.invalid_reset = false;
        // Validate the entire request first. A target take bounds a punch.
        // A new take can instead extend beyond the original bar preset.
        next.validate(app)?;
        if next.range.main.is_none() {
            next.bounds = (span.start, span.end);
        }
        Ok(next)
    }
    pub(super) fn validate(&self, app: &Studio) -> Result<Prepared> {
        if self.invalid_reset {
            return Err(
                "Cannot reset to that range. Choose fewer bars or move earlier in the song.".into(),
            );
        }
        if self.rev != app.session.rev || self.project != app.session.p.id || app.scope() != 0 {
            return Err("The arrangement changed. Reset the passage before recording.".into());
        }
        self.range.prepare(&app.session)
    }
}

impl Studio {
    pub(super) fn start_punch(&mut self, main: Option<Id>) {
        if self.scope() != 0 || self.recording() || self.busy() {
            return;
        }
        self.stop(false);
        match Setup::new(self, main) {
            Ok(setup) => {
                self.punch = Some(setup);
                self.page = Page::Create;
                self.focus = 0;
                self.grid.gesture = None;
                self.tell("Drag across the passage or type In and Out. The microphone is off.");
            }
            Err(e) => self.warn(e),
        }
    }

    fn punch_ruler(&mut self, ui: &mut Ui, d: &mut Setup) {
        let p = &self.session.p;
        let (left, right) = d.bounds;
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 77.), Sense::click_and_drag());
        let track = Rect::from_min_max(r.left_top() + vec2(0., 21.), r.right_bottom());
        let span = (right - left).max(1);
        let frame = |at: f32| {
            let raw = left
                + (((at - track.left()) / track.width()).clamp(0., 1.) as f64 * span as f64).round()
                    as u64;
            if d.snap {
                let tick = p.tick(raw);
                p.frame(((tick + PPQ / 2) / PPQ) * PPQ).clamp(left, right)
            } else {
                raw
            }
        };
        let x = |n: u64| {
            track.left() + track.width() * n.saturating_sub(left).min(span) as f32 / span as f32
        };
        let response = response.on_hover_cursor(egui::CursorIcon::Crosshair);
        if response.drag_started() {
            d.drag = ui.input(|i| i.pointer.press_origin()).map(|pt| frame(pt.x));
        }
        if response.dragged() || response.drag_stopped() {
            if let (Some(start), Some(now)) = (d.drag, response.interact_pointer_pos()) {
                let end = frame(now.x);
                if start.abs_diff(end) >= 6 {
                    d.range.from = start.min(end);
                    d.range.to = start.max(end);
                }
            }
        }
        if response.drag_stopped() {
            d.drag = None;
        }
        let draw = ui.painter_at(r);
        draw.rect_filled(track, 4., BASE);
        let first = p.tick(left).div_ceil(PPQ);
        let last = p.tick(right) / PPQ;
        let every =
            (last.saturating_sub(first) + 1).div_ceil((r.width() / 92.).floor().max(1.) as u64);
        let step = if every <= 2 {
            every
        } else {
            every.next_power_of_two()
        };
        for beat in (first.div_ceil(step) * step..=last).step_by(step as usize) {
            let tick = beat * PPQ;
            let at = x(p.frame(tick));
            draw.vline(
                at,
                track.y_range(),
                Stroke::new(1.0_f32, if beat % 4 == 0 { EDGE } else { ROW }),
            );
            if at < track.right() - 48. {
                draw.text(
                    pos2(at + 4., r.top() + 9.),
                    Align2::LEFT_CENTER,
                    format!("{}.{}", tick / BAR + 1, tick % BAR / PPQ + 1),
                    FontId::monospace(12.),
                    MUTED,
                );
            }
        }
        if let Some(c) = d.range.main.and_then(|id| p.clip(id)) {
            arrange::miniature(
                &draw,
                track.shrink2(vec2(0., 5.)),
                &mut self.peaks,
                p,
                &p.blocks[&c.block],
                c,
                BLUE,
            );
        } else {
            draw.hline(
                track.x_range(),
                track.center().y,
                Stroke::new(1.0_f32, EDGE),
            );
        }
        let area = Rect::from_min_max(
            pos2(x(d.range.from), track.top()),
            pos2(x(d.range.to), track.bottom()),
        );
        if area.is_positive() {
            draw.rect_filled(area, 3., CORAL.gamma_multiply(0.16));
            for at in [area.left() + 1., area.right() - 1.] {
                draw.vline(at, track.y_range(), Stroke::new(2.0_f32, CORAL));
                draw.rect_filled(
                    Rect::from_center_size(pos2(at, track.top() + 3.), vec2(8., 6.)),
                    1.,
                    CORAL,
                );
            }
            if area.width() > 100. && d.range.main.is_none() {
                draw.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    "Record here",
                    FontId::proportional(14.),
                    CORAL,
                );
            }
        }
        if let Some(dev) = self.device.as_ref().filter(|d| d.passage.is_some()) {
            let at = dev.frame();
            if (left..=right).contains(&at) {
                draw.vline(x(at), track.y_range(), Stroke::new(2.0_f32, MINT));
            }
        }
        self.mark("punch-ruler", track);
    }

    pub(super) fn punch_setup(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.punch else { return };
        let target = d
            .range
            .main
            .and_then(|id| self.session.p.clip(id))
            .map(|c| self.session.p.blocks[&c.block].name.clone());
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading(if target.is_some() {
                "Punch in"
            } else {
                "Record passes"
            });
            if let Some(name) = target {
                ui.label(RichText::new(name.chars().take(26).collect::<String>()).color(BLUE));
            }
            ui.separator();
            let b = ui.button("Single take");
            self.mark("punch-close", b.rect);
            close = b.clicked();
            hint(ui, "Headphones recommended. Mic off until Start recording.");
        });
        if close {
            self.stop(false);
            self.punch = None;
            self.tell("Record one take from the playhead into Blocks.");
            return;
        }
        ui.add_enabled_ui(!self.active(),|ui|{
            ui.horizontal_wrapped(|ui|{
                let label=if d.range.main.is_some(){"Reset to clip"}else{"Reset from playhead"};
                let mut changed=false;
                if d.range.main.is_none(){
                    let field=editor::bars_field(ui,&mut self.bars).on_hover_text("Change the bar count to reset this range from the playhead.");
                    self.mark("punch-bars",field.rect);
                    changed=field.changed();
                }
                let reset=ui.button(label);
                self.mark("punch-reset",reset.rect);
                if reset.clicked() || changed {
                    match Setup::new(self,d.range.main){
                        Ok(mut next)=>{
                            next.frames=d.frames;
                            next.snap=d.snap;
                            next.range.passes=d.range.passes;
                            if next.range.from>0{next.range.lead=d.range.lead;}
                            d=next;
                        }
                        Err(e)=>{d.invalid_reset=true;self.warn(e)}
                    }
                }
                if let Some(span)=self.use_arrange_range(ui,"punch-arrange"){
                    match d.with_mark(self,span){
                        Ok(next)=>{
                            d=next;
                            self.tell("Copied the Arrange range. Input stays off until Start recording.");
                        }
                        Err(e)=>self.warn(e),
                    }
                }
                let b=ui.checkbox(&mut d.snap,"Snap to beats");
                self.mark("punch-snap",b.rect);
                hint(ui,"Drag across the ruler or type the times.");
            });
            self.punch_ruler(ui,&mut d);
            ui.horizontal_wrapped(|ui|{
                let (a,b)=d.bounds;
                let start=editor::trim_field(ui,&mut d.range.from,a..=b,"In  ",RATE,d.frames);
                self.mark("punch-in",start.rect);
                let end=editor::trim_field(ui,&mut d.range.to,a..=b,"Out  ",RATE,d.frames);
                self.mark("punch-out",end.rect);
                let mode=ui.selectable_label(d.frames,"Frames");
                self.mark("punch-frames",mode.rect);
                if mode.clicked(){d.frames = !d.frames;}
                ui.separator();
                ui.label("Passes");
                let minus=ui.add_enabled(d.range.passes>1,Button::new("−"));
                self.mark("punch-less",minus.rect);
                if minus.clicked(){d.range.passes-=1;}
                ui.strong(d.range.passes.to_string());
                let plus=ui.add_enabled(d.range.passes<MAX_PASSES,Button::new("+"));
                self.mark("punch-more",plus.rect);
                if plus.has_focus(){self.mark("punch-more-focus",plus.rect);}
                if plus.clicked(){d.range.passes+=1;}
            });
            ui.horizontal_wrapped(|ui|{
                ui.label("Lead-in");
                let count=ui.selectable_value(&mut d.range.lead,Lead::Count,"Four clicks");
                self.mark("punch-clicks",count.rect);
                let backing=ui.add_enabled(d.range.from>0,Button::new("Backing").selected(d.range.lead==Lead::Backing));
                self.mark("punch-backing",backing.rect);
                if backing.on_hover_text("Hear up to one preceding bar once. The input stays out of the recorded takes until In.").clicked(){d.range.lead=Lead::Backing}
                if let Ok(plan)=d.validate(self){
                    hint(ui,format!("{:.2} s lead   /   {:.2} s each   /   {:.2} s recorded",plan.lead() as f64/RATE as f64,plan.period() as f64/RATE as f64,plan.duration() as f64/RATE as f64));
                }
            });
        });
        match d.validate(self) {
            Err(e) => {
                ui.colored_label(CORAL, e);
            }
            Ok(_) => hint(
                ui,
                if d.range.main.is_some() {
                    "Original stays in place. New passes start muted on separate tracks. Pick phrases with Comp takes."
                } else if d.range.passes == 1 {
                    "The take goes on a new track at In."
                } else {
                    "Each pass gets a track. Only the first starts unmuted. Choose phrases with Comp takes."
                },
            ),
        }
        self.punch = Some(d);
    }

    pub(super) fn keep_passes(
        &mut self,
        plan: Prepared,
        audio: &Asset,
        level: capture::InputLevel,
    ) -> Result<()> {
        let partial = !plan
            .boundaries(audio.rate)?
            .contains(&(audio.frames as usize));
        let ids = plan.accept(&mut self.session, audio)?;
        self.punch = None;
        self.page = Page::Arrange;
        self.view.volume = false;
        // The mark still controls playback. Reveal the take controls after recording.
        self.view.cycle.open = false;
        self.view.cursor = self.session.p.tick(plan.range.from);
        self.view.first = self.view.cursor.saturating_sub(BAR);
        self.view.selected.clear();
        self.view
            .selected
            .extend(plan.range.main.into_iter().chain(ids.iter().copied()));
        // Open Comp with the main voice first and keep it in view.
        let first = self.view.selected[0];
        self.focus = self.session.p.clip(first).unwrap().block;
        let track = self.session.p.owner(first).unwrap().id;
        self.view.track = track;
        self.view.reveal = Some(track);
        let count = ids.len();
        let tail = if partial {
            " including the partial take"
        } else {
            ""
        };
        let result = format!(
            "Kept {count} {}{tail}.",
            if count == 1 { "pass" } else { "passes" }
        );
        let issue = if level.invalid {
            Some("The input sent invalid samples. Check the device.")
        } else if level.clipped {
            Some("The input reached full scale. Check for distortion.")
        } else if level.peak < 0.001 {
            Some("Little or no signal reached the input.")
        } else {
            None
        };
        if let Some(e) = issue {
            self.warn(format!("{result} {e}"));
        } else if self.selected().len() > 1 {
            self.tell(format!("{result} Choose Comp takes to compare phrases."));
        } else {
            self.tell(format!(
                "{result} Placed at {} on a new track.",
                editor::source_time(plan.range.from, RATE)
            ));
        }
        Ok(())
    }
}
