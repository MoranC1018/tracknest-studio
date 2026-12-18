//! Drafts are local to the waveform. The linked definition changes only
//! after an explicit Apply or Reset and a successful worker result.
use super::*;
use crate::elastic::Settings;

pub(super) struct Draft {
    bound: Option<(Settings, f64)>,
    next: Settings,
    frames: bool,
    beats: u64,
    cursor: bool,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            bound: None,
            next: Settings::default(),
            frames: false,
            beats: 4,
            cursor: false,
        }
    }
}
impl Studio {
    fn fit_tick(&self, id: Id) -> Option<u64> {
        let p = &self.session.p;
        self.view
            .selected
            .iter()
            .find_map(|c| p.clip(*c).filter(|c| c.block == id))
            .map(|c| p.tick(p.start(&self.view.resolve(p, c))))
    }
    pub(super) fn time_pitch_controls(&mut self, ui: &mut Ui, b: &Block, d: &mut Draft) {
        let Ok(base) = Settings::base_frames(&self.session.p, b.id) else {
            hint(ui, "Choose a recording to edit time and pitch.");
            return;
        };
        let saved = b.time_pitch();
        if d.bound != Some((saved, base)) {
            d.bound = Some((saved, base));
            d.next = saved;
        }
        let narrow = ui.available_width() < 935.;
        if !narrow {
            hint(ui,"Adjust duration and pitch separately. The waveform shows the original input. Changes apply to the full trimmed block.");
        }
        ui.scope(|ui| {
            if narrow {
                ui.spacing_mut().button_padding.x = 6.;
                ui.spacing_mut().item_spacing.x = 6.;
            }
            ui.horizontal_wrapped(|ui| self.duration_controls(ui, b, d, base));
            ui.horizontal_wrapped(|ui| self.fit_controls(ui, b, d, base));
            ui.horizontal_wrapped(|ui| self.pitch_actions(ui, b, d));
        });
    }

    fn duration_controls(&mut self, ui: &mut Ui, b: &Block, d: &mut Draft, base: f64) {
        let before = d.next;
        let mut pitch = f64::from(d.next.cents) / 100.;
        let p = ui.add(
            DragValue::new(&mut pitch)
                .speed(0.01)
                .fixed_decimals(2)
                .range(-12.0..=12.0)
                .update_while_editing(false)
                .prefix("Pitch ")
                .suffix(" semitones"),
        );
        self.mark("timing-pitch", p.rect);
        if p.on_hover_text(
            "Semitones, from −12 to +12. Type 0.01 for a single cent. Duration stays fixed.",
        )
        .changed()
        {
            d.next.cents = (pitch * 100.).round() as i16;
        }
        let mut length = d.next.length * 100.;
        let l = ui.add(
            DragValue::new(&mut length)
                .speed(0.1)
                .fixed_decimals(2)
                .range(50.0..=200.0)
                .update_while_editing(false)
                .prefix("Length ")
                .suffix("%"),
        );
        self.mark("timing-length", l.rect);
        if l.on_hover_text(
            "50% to 200% of the trimmed duration at the current speed. Pitch stays fixed.",
        )
        .changed()
        {
            d.next.length = length / 100.;
        }
        let mut count = (base * d.next.length).round().max(1.) as u64;
        let input = DragValue::new(&mut count)
            .range(0..=u64::from(RATE) * 86400)
            .prefix("Target ")
            .update_while_editing(false);
        let t = if d.frames {
            ui.add(input.speed(1.))
                .on_hover_text("Type the exact number of output frames at 48,000 Hz.")
        } else {
            ui.add(
                input
                    .speed(96.)
                    .custom_formatter(|v, _| source_time(v.round().max(0.) as u64, RATE))
                    .custom_parser(|s| editor::parse_time(s, RATE)),
            )
            .on_hover_text("Output duration in minutes and seconds. Type 0:02.375 or 2.375.")
        };
        self.mark("timing-target", t.rect);
        if t.changed() {
            match Settings::fit_frames(&self.session.p, b.id, count, d.next.cents) {
                Ok(s) => d.next = s,
                Err(e) => self.warn(e),
            }
        }
        let units = pill(ui, "Frames", d.frames, BLUE);
        self.mark("timing-units", units.rect);
        if units
            .on_hover_text("Switch between time and exact output frames.")
            .clicked()
        {
            d.frames = !d.frames;
        }
        if before != d.next {
            self.tell("Preview the change or apply it to this block. The song is unchanged.");
        }
    }

    fn fit_controls(&mut self, ui: &mut Ui, b: &Block, d: &mut Draft, base: f64) {
        let saved = b.time_pitch();
        let beats = ui.add(
            DragValue::new(&mut d.beats)
                .range(1..=1024)
                .speed(0.1)
                .update_while_editing(false)
                .suffix(" beats"),
        );
        self.mark("timing-beats", beats.rect);
        let selected = self.fit_tick(b.id);
        let at = selected
            .filter(|_| !d.cursor)
            .unwrap_or(self.view.at + self.view.cursor);
        let label = if selected.is_some() && !d.cursor {
            "From clip"
        } else {
            "From cursor"
        };
        let origin = ui.add_enabled(
            selected.is_some(),
            egui::Button::new(format!("{label}  {}", bars(at))),
        );
        self.mark("timing-origin", origin.rect);
        if origin.on_hover_text("Use the selected clip’s start or the song cursor as the tempo reference. The start stays in place.").clicked(){
                d.cursor = !d.cursor;
            }
        let f = ui.button("Fit to beats");
        self.mark("timing-fit", f.rect);
        if f.on_hover_text("Set the full block’s duration from the current tempo map. Later tempo edits leave the fitted duration alone.").clicked(){
                match Settings::fit_beats(&self.session.p,b.id,at,d.beats,d.next.cents){
                    Ok(v)=>{d.next=v;self.tell("Duration fitted to the current tempo map. Hear the change or apply it to the block.");},
                    Err(e)=>self.warn(e)
                }
            }
        let time = source_time((base * saved.length).round().max(1.) as u64, RATE);
        hint(
            ui,
            format!(
                "Current   {time}   {:+.2} st",
                f64::from(saved.cents) / 100.
            ),
        );
    }

    fn pitch_actions(&mut self, ui: &mut Ui, b: &Block, d: &mut Draft) {
        let saved = b.time_pitch();
        let orig = ui.button("Hear original");
        self.mark("timing-original", orig.rect);
        if orig.on_hover_text("Hear the trimmed block without this tool. Speed, gain and channel edits stay active.").clicked(){
                self.time_pitch_action(b.id,Settings::default(),true)
            }
        let next = ui.button("Hear change");
        self.mark("timing-hear", next.rect);
        if next
            .on_hover_text("Audition these settings without changing your song.")
            .clicked()
        {
            self.time_pitch_action(b.id, d.next, true)
        }
        ui.separator();
        let apply = ui
            .add_enabled_ui(saved != d.next, |ui| primary(ui, "Apply", MINT))
            .inner;
        self.mark("timing-apply", apply.rect);
        if apply.has_focus() {
            self.mark("timing-apply-focus", apply.rect);
        }
        if apply
            .on_hover_text("Change this block and every linked placement in one undo step.")
            .clicked()
        {
            self.time_pitch_action(b.id, d.next, false);
        }
        let reset = ui.add_enabled(
            saved != Settings::default() || saved != d.next,
            egui::Button::new("Reset"),
        );
        self.mark("timing-reset", reset.rect);
        if reset
            .on_hover_text(
                "Remove time and pitch edits from this linked block. Other edits stay in place.",
            )
            .clicked()
        {
            d.next = Settings::default();
            if saved != d.next {
                self.time_pitch_action(b.id, d.next, false)
            }
        }
        let uses = self.session.p.uses(b.id);
        if uses > 1 {
            ui.colored_label(GOLD, format!("Updates {uses} linked clips"))
                .on_hover_text("To change only one clip, Deep Copy it first.");
        } else {
            hint(
                ui,
                if d.next != saved {
                    "Preview only until applied"
                } else {
                    "Recording preserved"
                },
            );
        }
    }
}
