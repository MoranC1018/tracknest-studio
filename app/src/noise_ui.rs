//! Sample noise from the raw input and compare the same listening
//! interval in three ways. Only Apply or Reset commits a project edit.
use super::*;
use crate::noise::{Plan, Profile, Signal};

#[derive(Default)]
pub(super) struct Draft {
    previous: Option<(Option<usize>, [Option<Profile>; 2])>,
    pub(super) selected: Option<Profile>,
}
impl Draft {
    fn sync(&mut self, b: &Block, side: Option<usize>) -> [Option<Profile>; 2] {
        let profiles = b.noise().map(|n| n.profiles).unwrap_or_default();
        if self.previous != Some((side, profiles)) {
            self.previous = Some((side, profiles));
            self.selected = match side {
                Some(i) => profiles[i],
                None if profiles[0] == profiles[1] => profiles[0],
                None => None,
            };
        }
        profiles
    }
}
fn status(selected: Option<usize>, saved: [Option<Profile>; 2]) -> bool {
    selected.map_or_else(|| saved.iter().any(Option::is_some), |i| saved[i].is_some())
}
fn side_name(count: u16, side: Option<usize>) -> &'static str {
    match (count, side) {
        (1, _) => "mono",
        (_, Some(0)) => "left",
        (_, Some(_)) => "right",
        _ => "both inputs",
    }
}
pub(super) fn input_label(ui: &mut Ui, saved: Option<Profile>) {
    let text = match saved {
        None => "Original input".into(),
        Some(p) => format!("Depth  {} dB", p.db),
    };
    ui.label(
        RichText::new(text)
            .size(12.5)
            .color(if saved.is_some() { MINT } else { MUTED }),
    );
}
impl Studio {
    fn compare_selection(
        &mut self,
        b: &Block,
        v: &WaveView,
        info: &SourceView,
        p: Profile,
        signal: Signal,
    ) {
        let [a, z] = v.bounds();
        let end = z.min(a + u64::from(info.rate) * 10);
        if let Some(plan) = self.checked(Plan::new(&self.session, b.id, v.selected, Some(p))) {
            self.noise_compare(plan, a..end, signal)
        }
    }
    pub(super) fn noise_controls(
        &mut self,
        ui: &mut Ui,
        b: &Block,
        v: &mut WaveView,
        info: &SourceView,
    ) {
        let Kind::Audio { from, to, .. } = &b.kind else {
            return;
        };
        let side = v.selected;
        let saved = v.noise.sync(b, side);
        let name = side_name(info.count, side);
        let prior = status(side, saved);
        let [a, z] = v.bounds();
        let rate = u64::from(info.rate);
        let valid = (rate.div_ceil(10)..=rate * 10).contains(&(z - a));
        let missing = b.noise().is_some_and(|layer| {
            matches!(self.session.p.media[&layer.output].data, Content::Offline)
        });
        if missing {
            ui.horizontal_wrapped(|ui| {
                let rebuild = ui.button("Rebuild from original");
                self.mark("noise-rebuild", rebuild.rect);
                if rebuild.clicked() {
                    if let Some(plan) = self.checked(Plan::rebuild(&self.session, b.id)) {
                        self.noise_apply(
                            plan,
                            "Cleaned audio recovered and verified. Save As to keep a new file.",
                        );
                    }
                }
                hint(ui, "Restore the cleaned sound and verify its saved hash.");
            });
        }
        ui.horizontal_wrapped(|ui|{
            ui.spacing_mut().button_padding.x=6.;
            ui.spacing_mut().item_spacing.x=5.;
            let sample=ui.add_enabled(valid,egui::Button::new("Use as noise sample"));
            self.mark("noise-sample",sample.rect);
            if sample.on_hover_text("Use a passage of the original with only background noise. This makes no edit.")
                .on_disabled_hover_text("Select 0.1 to 10 seconds of background alone.").clicked(){
                let db=v.noise.selected.map_or(12,|s|s.db);
                v.noise.selected=Some(Profile{from:a,to:z,db});
                v.set([*from,*to]);
                v.window=Window::all(info.total);
                self.tell("Noise sample set. Select a phrase to compare, or listen from the start of the trim.");
            }
            if let Some(p)=v.noise.selected.as_mut() {
                let position=ui.button(format!("Show sample   {:.3}–{:.3} s",p.from as f64/rate as f64,p.to as f64/rate as f64));
                self.mark("noise-range",position.rect);
                let go=position.on_hover_text("Return to the noise sample without changing the block.").clicked();
                let depth=ui.add(DragValue::new(&mut p.db).range(1..=24).speed(0.15).prefix("Depth ").suffix(" dB"));
                self.mark("noise-level",depth.rect);
                depth.on_hover_text("Limit attenuation in each frequency band. Start gently to protect a voice.");
                let bounds=[p.from,p.to];
                if go {v.set(bounds);v.window=Window::all(info.total);}
            }else{
                let hear=ui.add_enabled(valid,egui::Button::new("Hear selection"));
                self.mark("noise-selection",hear.rect);
                if hear.clicked(){self.compare_selection(b,v,info,Profile{from:a,to:z,db:12},Signal::Original);}
                hint(ui,"Highlight 0.1–10 s of background noise alone.");
            }
            if prior{
                let reset=ui.button(format!("Reset {name}"));
                self.mark("noise-reset",reset.rect);
                if reset.on_hover_text("Remove noise reduction only. Keep all other edits.").clicked(){
                    if let Some(plan)=self.checked(Plan::new(&self.session,b.id,side,None)){
                        self.noise_apply(plan,"Noise reduction reset. Other edits kept.");
                    }
                }
            }
        });
        if let Some(p) = v.noise.selected {
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().button_padding.x=6.;
                ui.spacing_mut().item_spacing.x=5.;
                ui.label("Hear");
                for (title,key,signal,tip) in [
                    ("Original","noise-dry",Signal::Original,"Unprocessed input."),
                    ("Reduced","noise-reduced",Signal::Reduced,"Proposed change before other edits."),
                    ("Removed","noise-removed",Signal::Removed,"Only the material that would be removed. Listen for wanted sounds."),
                ]{
                    let action=ui.button(title);
                    self.mark(key,action.rect);
                    if action.on_hover_text(tip).clicked(){self.compare_selection(b,v,info,p,signal);}
                }
                ui.separator();
                let current=side.map_or_else(||saved==[Some(p);2],|i|saved[i]==Some(p));
                if current && missing{
                    hint(ui,"Rebuild to restore this sound.");
                }else if current{
                    ui.label(RichText::new(format!("Applied to {name}")).color(MINT));
                }else{
                    let apply=primary(ui,&format!("Apply to {name}"),MINT);
                    self.mark("noise-apply",apply.rect);
                    if apply.has_focus(){self.mark("noise-apply-focus",apply.rect);}
                    if apply.on_hover_text("Process the full input from its dry recording, including linked uses. The project will store both versions.").clicked(){
                        if let Some(plan)=self.checked(Plan::new(&self.session,b.id,side,Some(p))){
                            self.noise_apply(plan,"Reduced noise from the original input. Undo restores the previous version.");
                        }
                    }
                }
                if v.bounds()[1]-v.bounds()[0]>rate*10{hint(ui,"Hear first 10 s of selection");}
            });
        }
        hint(ui,"Original waveform and previews before other edits. Apply affects the full input and linked uses.");
    }
}
