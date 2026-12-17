//! Choosing a draft never plays a take or changes the arrangement.
use super::{ui::*, *};
use crate::comp_drafts::{Edit, Saved};
use egui::{vec2, Align, Button, Context, Key, Layout, Modifiers, RichText, Ui};

pub(super) struct Picker {
    song: Id,
    rev: u64,
    rows: Vec<Row>,
    remove: Option<Id>,
}
struct Row {
    item: Arc<Saved>,
    reason: Option<String>,
}

pub(super) fn summary(a: &crate::comp::Comp) -> String {
    let fade = if a.fade == 0 {
        "Hard cut".into()
    } else {
        format!("{:.2} ms fade", a.fade as f64 / 48.)
    };
    let kind = if a.deep { "Deep Copy" } else { "Linked Copy" };
    format!(
        "{}   /   {}   /   {fade}   /   {kind}",
        plural(a.takes.len(), "take"),
        plural(a.picks.len(), "phrase")
    )
}

impl Studio {
    pub(super) fn drafts_button(&mut self, ui: &mut Ui) {
        let n = self.session.p.comp_drafts().len();
        if n == 0 || self.scope() != 0 {
            return;
        }
        let button = ui.add_sized(
            [ui.available_width(), 28.],
            Button::new(RichText::new(format!("Comp drafts  ({n})")).color(LILAC)),
        );
        self.mark("comp-drafts", button.rect);
        if button
            .on_hover_text("Return to saved vocal choices and compare versions")
            .clicked()
        {
            self.open_drafts();
        }
    }
    pub(super) fn open_drafts(&mut self) {
        if self.busy()
            || self.recording()
            || self.scope() != 0
            || self.comp.is_some()
            || self.session.p.comp_drafts().is_empty()
        {
            return;
        }
        self.stop(false);
        self.last_pick = None;
        self.page = Page::Arrange;
        let p = &self.session.p;
        // Availability is fixed for this revision. Keep the validation work
        // out of the draw loop, and recheck before opening a selection.
        let rows = p
            .comp_drafts()
            .iter()
            .map(|item| Row {
                item: item.clone(),
                reason: item.available(p).err(),
            })
            .collect();
        self.drafts = Some(Picker {
            song: p.id,
            rev: self.session.rev,
            rows,
            remove: None,
        });
    }
    pub(super) fn drafts_panel(&mut self, ctx: &Context) {
        let Some(mut list) = self.drafts.take() else {
            return;
        };
        if self.busy()
            || self.recording()
            || self.closing
            || self.intent.is_some()
            || list.song != self.session.p.id
            || list.rev != self.session.rev
        {
            return;
        }
        let esc = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut close = false;
        let mut resume = None;
        let mut confirmed = None;
        let id = egui::Id::new("drafts-list");
        let panel=egui::Modal::new(id).frame(card().inner_margin(18))
            .backdrop_color(egui::Color32::from_black_alpha(148)).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-96.).clamp(310.,612.));
                if let Some(id)=list.remove{
                    let Some(item)=self.session.p.comp_draft(id) else{close=true;return;};
                    ui.heading("Remove this draft?");
                    ui.add_space(5.);
                    ui.add(egui::Label::new(RichText::new(&item.name).color(LILAC).strong()).truncate()).on_hover_text(&item.name);
                    hint(ui,"Recordings and finished tracks stay in the song. You can undo this change.");
                    ui.add_space(10.);
                    ui.horizontal(|ui|{
                        let back=ui.button("Keep draft");
                        self.mark("draft-dont-remove",back.rect);
                        if back.clicked(){list.remove=None}
                        let remove=primary(ui,"Remove draft",CORAL);
                        self.mark("draft-confirm-remove",remove.rect);
                        if remove.clicked(){confirmed=Some(id)}
                    });
                    return;
                }
                ui.horizontal(|ui|{
                    ui.heading("Comp drafts");
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        let back=ui.button("Close");
                        self.mark("drafts-close",back.rect);
                        if back.clicked(){close=true}
                    });
                });
                hint(ui,"Resume a set of phrase choices. Your takes and finished tracks stay as they are.");
                ui.add_space(9.);
                egui::ScrollArea::vertical().id_salt("draft-list-items")
                   .max_height((ctx.screen_rect().height()-216.).max(156.)).auto_shrink([false,true])
                   .show(ui,|ui|{
                       for row in &list.rows{
                           let item=&row.item;
                           ui.push_id(item.id,|ui|{
                               ui.separator();
                               ui.horizontal(|ui|{
                                   let size=vec2((ui.available_width()-184.).max(112.),31.);
                                   ui.allocate_ui_with_layout(size,Layout::left_to_right(Align::Center),|ui|{
                                       let text=RichText::new(&item.name).size(17.).strong().color(TEXT);
                                       let title=ui.add(egui::Label::new(text).truncate());
                                       self.mark(format!("draft-name-{}",item.id),title.rect);
                                       title.on_hover_text(&item.name);
                                   });
                                   ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                       let erase=ui.button("Remove");
                                       self.mark(format!("draft-remove-{}",item.id),erase.rect);
                                       if erase.clicked(){list.remove=Some(item.id);}
                                       if row.reason.is_none(){
                                           let open=primary(ui,"Resume",MINT);
                                           self.mark(format!("draft-resume-{}",item.id),open.rect);
                                           if open.clicked(){resume=Some(item.id)}
                                       }else{
                                           let unavailable=ui.colored_label(GOLD,"Unavailable");
                                           self.mark(format!("draft-stale-{}",item.id),unavailable.rect);
                                       }
                                   });
                               });
                               let detail=RichText::new(summary(&item.action)).size(12.5).color(MUTED);
                               let label=ui.label(detail);
                               self.mark(format!("draft-summary-{}",item.id),label.rect);
                               if let Some(reason)=&row.reason{ui.colored_label(GOLD,reason);}
                               ui.add_space(8.);
                           });
                       }
                   });
                ui.separator();
                hint(ui,"Use Keep draft to update a version or save different choices under a new name.");
            });
        self.mark("drafts-panel", panel.response.rect);
        if esc || panel.backdrop_response.clicked() {
            if list.remove.take().is_none() {
                return;
            }
        } else if let Some(id) = confirmed {
            if self.apply(Command::CompDraft(Edit::Remove(id))).is_some() {
                self.tell("Draft removed. Your recordings and tracks are unchanged. Undo restores the draft.");
            }
            return;
        } else if let Some(id) = resume {
            self.resume_draft(id);
            return;
        }
        if !close {
            self.drafts = Some(list);
        }
    }
}
