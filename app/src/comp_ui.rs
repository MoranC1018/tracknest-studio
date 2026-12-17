//! Compare overlapping performances and commit ordinary, editable clips.
use super::{ui::*, *};
use crate::comp::{self, Choice, Comp};
use egui::{
    pos2, vec2, Align, Align2, Button, Color32, FontId, Key, Layout, RichText, Sense, Stroke,
    StrokeKind, Ui,
};
use std::ops::Range;

const LEFT: f32 = 162.;
fn accent(i: usize) -> Color32 {
    [BLUE, MINT, LILAC, GOLD, CORAL][i % 5]
}
fn clipped(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.into()
    } else {
        format!(
            "{}…",
            name.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}
#[derive(Clone)]
struct Lane {
    id: Id,
    label: String,
    detail: String,
    span: Range<u64>,
}
impl Lane {
    fn read(p: &Project, id: Id) -> Result<Self> {
        let (t, c) = comp::song_take(p, id)?;
        let span = comp::bounds(p, c)?;
        let label = p.blocks[&c.block].name.clone();
        let detail = format!(
            "{} · {} · {}",
            t.name,
            label,
            editor::source_time(span.start, RATE)
        );
        Ok(Self {
            id,
            label,
            detail,
            span,
        })
    }
}
#[derive(Clone, Debug)]
struct Selection {
    area: Choice,
    editing: Option<Choice>,
    pending: bool,
}
#[derive(Clone)]
struct Snapshot {
    picks: Vec<Choice>,
    selected: Option<Selection>,
}
pub(super) struct Draft {
    rev: u64,
    action: Comp,
    saved: Option<Id>,
    naming: Option<Naming>,
    lanes: Vec<Lane>,
    span: Range<u64>,
    visible: Range<u64>,
    selected: Option<Selection>,
    dragging: Option<(Id, u64)>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    frames: bool,
    backing: bool,
    whole: bool,
    pub(super) confirm: bool,
    pub(super) close: bool,
}
impl Draft {
    fn new(s: &Session, ids: Vec<Id>) -> Result<Self> {
        if ids.is_empty() || ids.len() > comp::MAX_TAKES {
            return Err("Select up to 32 overlapping takes.".into());
        }
        let lanes = ids
            .iter()
            .map(|&id| Lane::read(&s.p, id))
            .collect::<Result<Vec<_>>>()?;
        let span = lanes[0].span.clone();
        if lanes
            .iter()
            .any(|l| l.span.start >= span.end || l.span.end <= span.start)
        {
            return Err("Select recordings that overlap the first take in time.".into());
        }
        Ok(Self {
            rev: s.rev,
            action: Comp::new(ids),
            saved: None,
            naming: None,
            lanes,
            visible: span.clone(),
            span,
            selected: None,
            dragging: None,
            undo: vec![],
            redo: vec![],
            frames: false,
            backing: false,
            whole: false,
            confirm: false,
            close: false,
        })
    }
    // Use a short, unique source name consistently from recording to the
    // phrase strip and precision editor. Repeated or long names get numbers.
    fn lane_tag(&self, index: usize) -> String {
        if index == 0 {
            return "Main".into();
        }
        let label = &self.lanes[index].label;
        if !label.trim().is_empty()
            && !label.eq_ignore_ascii_case("main")
            && label.chars().count() <= 12
            && !self
                .lanes
                .iter()
                .enumerate()
                .any(|(i, l)| i != index && l.label.eq_ignore_ascii_case(label))
        {
            label.clone()
        } else {
            format!("Take {}", index + 1)
        }
    }
    fn window(&self) -> Range<u64> {
        if !self.whole {
            if let Some(Selection { area, .. }) = &self.selected {
                let extra = u64::from(RATE) / 2;
                return area.from.saturating_sub(extra).max(self.span.start)
                    ..(area.to + extra).min(self.span.end);
            }
        }
        self.span.clone()
    }
    fn pending(&self) -> bool {
        self.selected.as_ref().is_some_and(|s| s.pending)
    }
    fn valid(&self, p: &Project) -> Result<()> {
        if self.pending() {
            return Err("Use the new range or reset it before continuing.".into());
        }
        self.action.check(p)
    }
    fn reset_range(&mut self) {
        if let Some(c) = self.selected.take().and_then(|s| s.editing) {
            self.select(c);
        }
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            picks: self.action.picks.clone(),
            selected: self.selected.clone().and_then(|s| {
                if s.pending {
                    s.editing.map(|area| Selection {
                        area,
                        editing: Some(area),
                        pending: false,
                    })
                } else {
                    Some(s)
                }
            }),
        }
    }
    fn restore(&mut self, redo: bool) {
        if self.pending() {
            self.reset_range();
            return;
        }
        let present = self.snapshot();
        let previous = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        if let Some(old) = previous {
            if redo {
                self.undo.push(present)
            } else {
                self.redo.push(present)
            }
            self.action.picks = old.picks;
            self.selected = old.selected;
            self.dragging = None;
        }
    }
    fn edit(&mut self, c: Choice, prior: Option<Choice>) -> Result<()> {
        let mut next = self.action.clone();
        if let Some(p) = prior {
            next.choose(next.takes[0], p.from, p.to)?;
        }
        next.choose(c.clip, c.from, c.to)?;
        if next.picks != self.action.picks {
            if self.undo.len() >= 64 {
                self.undo.remove(0);
            }
            self.undo.push(self.snapshot());
            self.redo.clear();
            self.action = next;
        }
        let chosen = self
            .action
            .picks
            .iter()
            .find(|p| p.clip == c.clip && p.from <= c.from && p.to >= c.to)
            .copied();
        self.selected = Some(Selection {
            area: chosen.unwrap_or(c),
            editing: chosen,
            pending: false,
        });
        self.dragging = None;
        Ok(())
    }
    fn select(&mut self, pick: Choice) {
        self.selected = Some(Selection {
            area: pick,
            editing: Some(pick),
            pending: false,
        });
    }
    fn active_bounds(&self, id: Id) -> Range<u64> {
        let lane = self.lanes.iter().find(|l| l.id == id).unwrap();
        lane.span.start.max(self.span.start)..lane.span.end.min(self.span.end)
    }
    fn change_zoom(&mut self, to_selection: bool) {
        self.visible = if to_selection {
            self.window()
        } else {
            self.span.clone()
        };
    }
}
#[derive(Default)]
struct Naming {
    text: String,
    first: bool,
    problem: Option<String>,
}
impl Draft {
    fn changed(&self, p: &Project) -> bool {
        self.pending()
            || match self.saved.and_then(|id| p.comp_draft(id)) {
                Some(d) => d.action != self.action,
                None => !self.action.picks.is_empty(),
            }
    }

    fn begin_name(&mut self, p: &Project) {
        let text = self
            .saved
            .and_then(|id| p.comp_draft(id))
            .map(|item| item.name.clone())
            .unwrap_or_else(|| {
                (1..=crate::comp_drafts::MAX_DRAFTS + 1)
                    .map(|i| format!("Vocal {i}"))
                    .find(|name| {
                        !p.comp_drafts()
                            .iter()
                            .any(|d| d.name.eq_ignore_ascii_case(name))
                    })
                    .unwrap_or_default()
            });
        self.naming = Some(Naming {
            text,
            first: true,
            problem: None,
        });
    }
}

enum Finish {
    Keep,
    Create,
    Cancel,
    Close,
}
impl Studio {
    pub(super) fn open_comp(&mut self) {
        if self.scope() != 0 || self.recording() || self.busy() {
            return;
        }
        match Draft::new(&self.session, self.selected().to_vec()) {
            Ok(d) => {
                self.stop(false);
                self.comp = Some(d);
                self.last_pick = None;
                self.tell("Draft only. Your original recordings stay in the song.");
            }
            Err(e) => self.warn(e),
        }
    }
    pub(super) fn resume_draft(&mut self, id: Id) {
        let p = &self.session.p;
        let result = p.resume_comp(id).and_then(|action| {
            let mut draft = Draft::new(&self.session, action.takes.clone())?;
            draft.saved = Some(id);
            draft.action = action;
            Ok(draft)
        });
        match result {
            Ok(d) => {
                self.stop(false);
                self.page = Page::Arrange;
                self.last_pick = None;
                self.comp = Some(d);
                self.tell(
                    "Keep draft updates your choices. Create track adds a separate performance.",
                );
            }
            Err(e) => self.warn(e),
        }
    }

    fn name_draft(&mut self, ctx: &egui::Context, d: &mut Draft) -> bool {
        use crate::comp_drafts::{Edit, MAX_DRAFTS};
        let Some(mut name) = d.naming.take() else {
            return false;
        };
        let mut choice = None;
        let mut back = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        let editor = egui::Id::new("comp-name-input");
        let enter = d.saved.is_none()
            && ctx.memory(|m| m.has_focus(editor))
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let modal = egui::Modal::new(egui::Id::new("keep-draft"))
            .frame(card().inner_margin(18))
            .backdrop_color(Color32::from_black_alpha(165))
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 90.).clamp(310., 522.));
                ui.heading("Keep vocal choices");
                ui.add_space(5.);
                hint(ui, draft_picker::summary(&d.action));
                ui.add_space(10.);
                ui.label("Draft name");
                let mut field = egui::TextEdit::singleline(&mut name.text)
                    .id(editor)
                    .desired_width(f32::INFINITY)
                    .char_limit(256)
                    .show(ui);
                self.mark("draft-title", field.response.rect);
                if name.first {
                    use egui::text::{CCursor, CCursorRange};
                    name.first = false;
                    field.response.request_focus();
                    let last = CCursor::new(name.text.chars().count());
                    field
                        .state
                        .cursor
                        .set_char_range(Some(CCursorRange::two(CCursor::new(0), last)));
                    field.state.store(ctx, editor);
                }
                if field.response.changed() {
                    name.problem = None;
                }
                let text = name.text.trim();
                let existing = d.saved.and_then(|id| self.session.p.comp_draft(id));
                let lower = text.to_lowercase();
                let taken = self
                    .session
                    .p
                    .comp_drafts()
                    .iter()
                    .find(|k| k.name.to_lowercase() == lower)
                    .map(|k| k.id);
                let full = self.session.p.comp_drafts().len() >= MAX_DRAFTS;
                let can_add = !full && taken.is_none();
                let valid =
                    !text.is_empty() && text.len() <= 256 && !text.chars().any(char::is_control);
                let can_update = existing.is_some_and(|e| {
                    (taken.is_none() || Some(e.id) == taken)
                        && (e.name != text || e.action != d.action)
                });
                ui.add_space(5.);
                if let Some(e) = &name.problem {
                    ui.colored_label(CORAL, e);
                } else if !valid {
                    ui.colored_label(GOLD, "Enter a short name on one line.");
                } else if taken.is_some() && taken != d.saved {
                    ui.colored_label(GOLD, "That name is already in use. Choose another.");
                } else if full {
                    ui.colored_label(GOLD, "Remove one of the 64 drafts before keeping another.");
                } else if let Some(item) = existing {
                    let current = clipped(&item.name, 32);
                    let help =
                        format!("Update \"{current}\" or use a new name to keep both versions.");
                    ui.add(egui::Label::new(help).wrap());
                } else {
                    ui.label("Keep these choices in the song without creating a track.");
                }
                ui.add_space(6.);
                hint(ui, "Save the project in Arrange to keep the draft on disk.");
                hint(
                    ui,
                    "Older versions of Tracknest cannot open songs with drafts.",
                );
                ui.add_space(12.);
                ui.horizontal_wrapped(|ui| {
                    if let Some(id) = d.saved {
                        let update = ui
                            .add_enabled_ui(valid && can_update, |ui| {
                                primary(ui, "Update draft", MINT)
                            })
                            .inner;
                        self.mark("draft-update", update.rect);
                        if update.clicked() {
                            choice = Some(Edit::Update {
                                id,
                                name: text.into(),
                                action: d.action.clone(),
                            });
                        }
                    }
                    let (label, color) = if d.saved.is_some() {
                        ("Keep both", LILAC)
                    } else {
                        ("Keep draft", MINT)
                    };
                    let add = ui
                        .add_enabled_ui(valid && can_add, |ui| primary(ui, label, color))
                        .inner;
                    self.mark("draft-add", add.rect);
                    if add.clicked() || (enter && valid && can_add) {
                        choice = Some(Edit::Add {
                            name: text.into(),
                            action: d.action.clone(),
                        });
                    }
                    let cancel = ui.button("Back to editing");
                    self.mark("draft-back", cancel.rect);
                    if cancel.clicked() {
                        back = true;
                    }
                });
            });
        if back || modal.backdrop_response.clicked() {
            ctx.memory_mut(|m| m.stop_text_input());
            return false;
        }
        if let Some(edit) = choice {
            if self.apply(Command::CompDraft(edit)).is_some() {
                self.tell(
                    "Draft kept. Save the song to keep it on disk. Resume it from Comp drafts.",
                );
                ctx.memory_mut(|m| m.stop_text_input());
                return true;
            }
            name.problem = Some(self.alert.clone());
        }
        d.naming = Some(name);
        false
    }

    fn hear_comp(&mut self, d: &Draft, mix: bool) {
        self.stop(false);
        let score = match d.action.audition(&self.session.p, mix, d.backing) {
            Ok(p) => p,
            Err(e) => {
                self.warn(e);
                return;
            }
        };
        if self.silent {
            self.tell("Preview prepared. Audio devices are off.");
            return;
        }
        self.start_audio(
            self.listen.settings.play_window(&score, d.window()),
            Transport::Preview,
        );
    }
    fn commit_comp(&mut self, d: &Draft) -> bool {
        if let Err(e) = d.valid(&self.session.p) {
            self.warn(e);
            return false;
        }
        if self.session.rev != d.rev {
            self.warn("The session changed. Cancel this draft and reopen the takes.");
            return false;
        }
        self.stop(false);
        let Some(id) = self.apply(Command::Comp(d.action.clone())) else {
            return false;
        };
        let t = self.session.p.track(id).unwrap();
        let pieces = t.clips.len();
        let first = t.clips[0].id;
        let inaudible =
            t.mix.mute || (!t.mix.solo && self.session.p.tracks.iter().any(|t| t.mix.solo));
        self.select_clip(first, false);
        self.view.first = self.session.p.tick(d.span.start).saturating_sub(PPQ);
        self.view.cursor = self.session.p.tick(d.span.start);
        self.view.volume = false;
        if inaudible {
            self.warn("Comp added. Check track mute and solo to hear it.")
        } else {
            self.tell(format!(
                "Comp added with {}. Undo restores the previous takes.",
                plural(pieces, "editable clip")
            ))
        }
        true
    }
    pub(super) fn comp_editor(&mut self, ctx: &egui::Context) {
        let mut d = self.comp.take().unwrap();
        let mut finish = None;
        let typing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        if d.rev != self.session.rev {
            self.stop(false);
            self.warn("The song changed. Reopen the selected takes.");
            return;
        }
        if d.confirm {
            d.naming = None;
        }
        let naming = d.naming.is_some();
        if !typing && !naming && (d.confirm || !self.escape_monitor(ctx)) {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if d.confirm {
                    d.confirm = false;
                    d.close = false;
                } else if self.active() {
                    self.stop(false)
                } else if d.pending() {
                    d.reset_range();
                } else {
                    d.confirm = true
                }
            } else if !d.confirm {
                if let Some(redo) = ctx.input(|i| {
                    if !i.modifiers.command {
                        None
                    } else if i.key_pressed(Key::Z) {
                        Some(i.modifiers.shift)
                    } else if i.key_pressed(Key::Y) {
                        Some(true)
                    } else {
                        None
                    }
                }) {
                    self.stop(false);
                    d.restore(redo);
                }
                if self.active()
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space))
                {
                    self.stop(false);
                }
            }
        }
        if d.confirm && !d.changed(&self.session.p) {
            finish = Some(if d.close {
                Finish::Close
            } else {
                Finish::Cancel
            })
        }
        let strip = |color| {
            egui::Frame::new()
                .fill(color)
                .inner_margin(egui::Margin::symmetric(12, 7))
        };
        egui::TopBottomPanel::top("comp-title")
            .exact_height(54.)
            .frame(strip(PANEL))
            .show(ctx, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.logo(ui);
                    ui.separator();
                    ui.label(RichText::new("Comp takes").size(20.).color(TEXT));
                    let status = if d.saved.is_none() {
                        "Draft"
                    } else if d.changed(&self.session.p) {
                        "Edited"
                    } else {
                        "Kept"
                    };
                    ui.colored_label(if status == "Kept" { MINT } else { GOLD }, status);
                    if d.confirm {
                        return;
                    }
                    ui.separator();
                    let mut title = self.session_title();
                    if let Some(x) = d.saved.and_then(|id| self.session.p.comp_draft(id)) {
                        title = format!("{}  /  {title}", x.name);
                    }
                    ui.add_sized(
                        [(ui.available_width() - 412.).clamp(60., 460.), 24.],
                        egui::Label::new(&title).truncate(),
                    )
                    .on_hover_text(&title);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let valid = d.valid(&self.session.p);
                        let create = ui
                            .add_enabled_ui(valid.is_ok(), |ui| primary(ui, "Create track", MINT))
                            .inner;
                        self.mark("comp-commit", create.rect);
                        if create.clicked() {
                            finish = Some(Finish::Create);
                        }
                        let keep = ui.add_enabled(
                            valid.is_ok(),
                            Button::new(RichText::new("Keep draft").color(LILAC)),
                        );
                        self.mark("comp-keep", keep.rect);
                        if keep.clicked() {
                            self.stop(false);
                            d.begin_name(&self.session.p);
                        }
                        if let Err(e) = valid {
                            create.on_disabled_hover_text(&e);
                            keep.on_disabled_hover_text(e);
                        } else {
                            create.on_hover_text(
                                "Make an editable performance. Any kept versions remain unchanged.",
                            );
                            keep.on_hover_text(
                                "Return to these choices later without creating a track.",
                            );
                        }
                        let cancel = ui.button("Cancel");
                        self.mark("comp-cancel", cancel.rect);
                        if cancel.clicked() {
                            self.stop(false);
                            if !d.changed(&self.session.p) {
                                finish = Some(Finish::Cancel)
                            } else {
                                d.confirm = true
                            }
                        }
                        for (name, redo, enabled) in [
                            ("Redo", true, !d.redo.is_empty()),
                            ("Undo", false, !d.undo.is_empty() || d.pending()),
                        ] {
                            let button = ui.add_enabled(enabled, Button::new(name));
                            self.mark(if redo { "comp-redo" } else { "comp-undo" }, button.rect);
                            if button.clicked() {
                                self.stop(false);
                                d.restore(redo);
                            }
                        }
                    });
                });
            });
        egui::TopBottomPanel::bottom("comp-feedback")
            .exact_height(34.)
            .frame(strip(PANEL))
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.monitor_button(ui, !d.confirm);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&self.alert).color(if self.warning {
                                CORAL
                            } else {
                                MUTED
                            }))
                            .truncate(),
                        )
                        .on_hover_text(&self.alert);
                    });
                });
            });
        egui::CentralPanel::default().frame(strip(BASE)).show(ctx,|ui|{
            ui.add_space(3.);
            if d.confirm{
                ui.vertical_centered(|ui|{
                    ui.add_space(ui.available_height()*0.28);
                    ui.heading(if d.saved.is_some(){"Discard your changes?"}else{"Discard the draft comp?"});
                    hint(ui,if d.saved.is_some(){"The kept version and the original takes will stay in the song."}else{"Your takes will stay in the song. Use Keep draft to return to your choices later."});
                    ui.add_space(12.);
                    let stay=primary(ui,"Keep editing",MINT);
                    self.mark("comp-stay",stay.rect);
                    if stay.clicked(){d.confirm=false;d.close=false;}
                    let discard=ui.button(if d.saved.is_some(){"Discard changes"}else{"Discard choices"});
                    self.mark("comp-discard",discard.rect);
                    if discard.clicked(){finish=Some(if d.close{Finish::Close}else{Finish::Cancel})}
                });
                return;
            }
            self.comp_tools(ui,&mut d);
            ui.add_enabled_ui(!d.pending(),|ui|self.comp_lanes(ui,&mut d));
            self.comp_options(ui,&mut d);
        });
        if !d.confirm && !naming {
            self.monitor_panel(ctx);
        }
        if d.naming.is_some() && !d.confirm && self.name_draft(ctx, &mut d) {
            finish = Some(Finish::Keep);
        }
        match finish {
            Some(Finish::Keep) => {}
            Some(Finish::Create) if self.commit_comp(&d) => {}
            Some(Finish::Cancel) => {
                self.stop(false);
                self.tell("Draft closed. The arrangement is unchanged.");
            }
            Some(Finish::Close) => {
                self.stop(false);
                self.request(Intent::Close)
            }
            _ => self.comp = Some(d),
        }
    }
    fn comp_tools(&mut self, ui: &mut Ui, d: &mut Draft) {
        ui.horizontal_wrapped(|ui| {
            let add = ui.menu_button("+ Add take", |ui| {
                let mut found = false;
                ui.set_min_width(258.);
                hint(ui, "Overlapping clips in this song");
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(300.)
                    .show(ui, |ui| {
                        let mut choice = None;
                        let mut hits = vec![];
                        for t in &self.session.p.tracks {
                            for c in &t.clips {
                                if d.action.takes.contains(&c.id) {
                                    continue;
                                }
                                let Ok(span) = comp::bounds(&self.session.p, c) else {
                                    continue;
                                };
                                if span.start >= d.span.end || span.end <= d.span.start {
                                    continue;
                                }
                                found = true;
                                let name = &self.session.p.blocks[&c.block].name;
                                let button = ui.selectable_label(
                                    false,
                                    format!(
                                        "{}   /   {}   /   {}",
                                        clipped(&t.name, 16),
                                        clipped(name, 18),
                                        time(span.start)
                                    ),
                                );
                                hits.push((c.id, button.rect));
                                if button.clicked() {
                                    choice = Some(c.id);
                                }
                            }
                        }
                        for (id, rect) in hits {
                            self.mark(format!("comp-add-{id}"), rect);
                        }
                        if let Some(id) = choice {
                            self.stop(false);
                            if d.action.takes.len() >= comp::MAX_TAKES {
                                self.warn("Up to 32 takes fit in a comp.");
                            } else if let Ok(l) = Lane::read(&self.session.p, id) {
                                d.action.takes.push(id);
                                d.lanes.push(l);
                                self.tell("Drag on the new lane to use a phrase.");
                            }
                            ui.close_menu();
                        }
                        if !found {
                            hint(ui, "Place another take over the main one in Arrange.");
                        }
                    });
            });
            self.mark("comp-add", add.response.rect);
            if d.lanes.len() < 2 {
                hint(ui, "Add an overlapping recording to compare performances.")
            } else {
                hint(
                    ui,
                    "Drag on a take to use a phrase. Drag on Main to restore it.",
                )
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let zoom = ui.add_enabled(d.selected.is_some(), Button::new("To phrase"));
                self.mark("comp-zoom", zoom.rect);
                if zoom.clicked() {
                    d.whole = false;
                    d.change_zoom(true);
                }
                let fit = ui.button("Fit");
                self.mark("comp-fit", fit.rect);
                if fit.clicked() {
                    d.change_zoom(false);
                }
                hint(ui, plural(d.action.picks.len(), "phrase"));
            });
        });
        ui.add_space(5.);
    }
    fn comp_lanes(&mut self, ui: &mut Ui, d: &mut Draft) {
        let width = ui.available_width() - 14.;
        let header = ui.allocate_exact_size(vec2(width, 55.), Sense::hover()).0;
        let start = d.visible.start;
        let span = (d.visible.end - start).max(1);
        let left = header.left() + LEFT;
        let w = header.width() - LEFT;
        let x = |n: u64| left + w * ((n as f64 - start as f64) / span as f64) as f32;
        let frame =
            |px: f32| start + (((px - left) / w).clamp(0., 1.) as f64 * span as f64).round() as u64;
        let range = |r: Rect, from: u64, to: u64| {
            Rect::from_min_max(pos2(x(from), r.top()), pos2(x(to), r.bottom()))
        };
        let area = |r: Rect| Rect::from_min_max(pos2(left, r.top()), r.right_bottom());
        let bar = Rect::from_min_max(pos2(left, header.top() + 25.), header.right_bottom());
        let launch = ui.painter().clone();
        launch.text(
            header.left_top() + vec2(7., 3.),
            Align2::LEFT_TOP,
            "SONG TIME",
            FontId::proportional(11.),
            MUTED,
        );
        launch.text(
            header.left_bottom() + vec2(7., -15.),
            Align2::LEFT_CENTER,
            "New performance",
            FontId::proportional(14.),
            TEXT,
        );
        let cols = (w / 140.).floor().clamp(2., 10.) as u64;
        for i in 0..=cols {
            let f = start + span * i / cols;
            let align = if i == 0 {
                Align2::LEFT_TOP
            } else if i == cols {
                Align2::RIGHT_TOP
            } else {
                Align2::CENTER_TOP
            };
            launch.text(
                pos2(x(f), header.top() + 3.),
                align,
                time(f),
                FontId::monospace(12.),
                MUTED,
            );
            launch.vline(
                x(f),
                (header.top() + 19.)..=(header.top() + 25.),
                Stroke::new(1.0_f32, EDGE),
            );
        }
        launch.rect_filled(bar, 5., BLUE.gamma_multiply(0.3));
        let mut openings = Vec::new();
        let mut at = d.span.start;
        for (i, pick) in d.action.picks.iter().enumerate() {
            if at < pick.from {
                openings.push((at, pick.from));
            }
            at = pick.to;
            let block = range(bar, pick.from, pick.to).intersect(bar);
            if !block.is_positive() {
                continue;
            }
            let lane = d.lanes.iter().position(|l| l.id == pick.clip).unwrap();
            let color = accent(lane);
            launch.rect_filled(block, 3., color);
            if block.width() > 40. {
                launch.with_clip_rect(block).text(
                    block.center(),
                    Align2::CENTER_CENTER,
                    clipped(&d.lane_tag(lane), ((block.width() - 6.) / 7.5) as usize),
                    FontId::proportional(13.),
                    BASE,
                );
            }
            self.mark(format!("comp-choice-{i}"), block);
            if ui
                .interact(block, ui.id().with(("choice", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.stop(false);
                d.selected = Some(Selection {
                    area: *pick,
                    editing: Some(*pick),
                    pending: false,
                });
            }
        }
        if at < d.span.end {
            openings.push((at, d.span.end));
        }
        for &(a, b) in &openings {
            let cell = range(bar, a, b).intersect(bar);
            if cell.width() > 43. {
                launch.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    "Main",
                    FontId::proportional(13.),
                    BLUE,
                );
            }
        }
        if d.action.fade > 0 {
            let mut cuts = BTreeSet::new();
            for part in &d.action.picks {
                for cut in [part.from, part.to] {
                    if cut > d.visible.start && cut < d.visible.end {
                        cuts.insert(cut);
                    }
                }
            }
            let pen = launch.with_clip_rect(bar);
            let mut last = bar.left() - 14.;
            for cut in cuts {
                let cx = x(cut);
                if cx - last < 13. {
                    continue;
                }
                last = cx;
                // The crossing spans the height of the strip to distinguish
                // a blend from a close button. Keep very short fades visible.
                let radius = (w * d.action.fade as f32 / span as f32 * 0.5).clamp(4., 17.);
                for dy in [1., -1.] {
                    let y = (bar.height() * 0.5 - 2.) * dy;
                    pen.line_segment(
                        [
                            pos2(cx - radius, bar.center().y - y),
                            pos2(cx + radius, bar.center().y + y),
                        ],
                        Stroke::new(1.5_f32, PANEL),
                    );
                }
            }
        }
        let height = (ui.available_height() - 181.).max(119.);
        let rows = d.lanes.len().max(2) as f32;
        let row_height = ((height - ui.spacing().item_spacing.y * (rows - 1.)) / rows)
            .floor()
            .clamp(53., 198.);
        let mut new_area = None;
        let mut selected_pick = None;
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("phrase-takes")
            .auto_shrink([false, false])
            .max_height(height)
            .show(ui, |ui| {
                for (index, lane) in d.lanes.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(width, row_height), Sense::hover());
                    let field = area(r);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let tag = d.lane_tag(index);
                    let detail = if tag == lane.label {
                        format!(
                            "{:.3} s",
                            (lane.span.end - lane.span.start) as f64 / RATE as f64
                        )
                    } else {
                        clipped(&lane.label, 16)
                    };
                    let color = accent(index);
                    let art = ui.painter_at(r);
                    art.rect_filled(r, 5., PANEL);
                    art.rect_filled(
                        Rect::from_min_size(r.left_top(), vec2(3., r.height())),
                        2.,
                        color,
                    );
                    art.text(
                        r.left_center() + vec2(10., -10.),
                        Align2::LEFT_CENTER,
                        tag,
                        FontId::proportional(14.),
                        color,
                    );
                    art.with_clip_rect(Rect::from_min_size(
                        r.left_top(),
                        vec2(LEFT - 40., r.height()),
                    ))
                    .text(
                        r.left_center() + vec2(10., 10.),
                        Align2::LEFT_CENTER,
                        detail,
                        FontId::proportional(13.),
                        TEXT,
                    );
                    let label = Rect::from_min_size(r.left_top(), vec2(LEFT - 40., r.height()));
                    let name = ui
                        .interact(label, ui.id().with(("name", lane.id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(format!(
                            "{}\nClick or press Enter to enter a range.",
                            lane.detail
                        ));
                    self.mark(format!("comp-lane-{}", lane.id), label);
                    if name.has_focus() || name.hovered() {
                        art.rect_stroke(
                            label.shrink(2.),
                            3.,
                            Stroke::new(1.5_f32, color),
                            StrokeKind::Inside,
                        );
                    }
                    if name.has_focus() {
                        self.mark(format!("comp-focus-{}", lane.id), label);
                    }
                    if name.clicked() {
                        self.stop(false);
                        let bounds = d.active_bounds(lane.id);
                        let existing = d.selected.as_ref().map(|v| v.area);
                        let a = existing
                            .map_or(d.visible.start, |c| c.from)
                            .clamp(bounds.start, bounds.end - 1);
                        let b = existing
                            .map_or(a + u64::from(RATE) / 2, |c| c.to)
                            .clamp(a + 1, bounds.end);
                        d.selected = Some(Selection {
                            area: Choice {
                                clip: lane.id,
                                from: a,
                                to: b,
                            },
                            editing: None,
                            pending: true,
                        });
                    }
                    if index > 0 && !d.action.picks.iter().any(|p| p.clip == lane.id) {
                        // The lane already owns its row. Putting a widget
                        // on the parent moves its cursor to the button's
                        // bottom and pulls the next take over this one.
                        let bounds = Rect::from_center_size(
                            r.left_center() + vec2(138., 0.),
                            vec2(24., 23.),
                        );
                        let mut control = ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt(("drop-take", lane.id))
                                .max_rect(bounds)
                                .layout(Layout::centered_and_justified(
                                    egui::Direction::LeftToRight,
                                )),
                        );
                        let remove_btn = control.add(Button::new("×")).on_hover_text(
                            "Remove this lane from the draft. Keep the original clip.",
                        );
                        self.mark(format!("comp-remove-{}", lane.id), remove_btn.rect);
                        if remove_btn.clicked() {
                            remove = Some(index);
                        }
                    }
                    let full = range(field, lane.span.start, lane.span.end);
                    let available = full.intersect(field);
                    if !available.is_positive() {
                        continue;
                    }
                    let draw = art.with_clip_rect(available);
                    draw.rect_filled(available, 3., ROW);
                    let (_, c) = comp::song_take(&self.session.p, lane.id).unwrap();
                    let b = &self.session.p.blocks[&c.block];
                    let wave_rect = full.shrink2(vec2(0., 5.));
                    arrange::miniature(
                        &draw,
                        wave_rect,
                        &mut self.peaks,
                        &self.session.p,
                        b,
                        c,
                        color.gamma_multiply(0.43),
                    );
                    let highlight = |a, b| range(field, a, b).intersect(available);
                    let portions = if index == 0 {
                        openings.clone()
                    } else {
                        d.action
                            .picks
                            .iter()
                            .filter(|p| p.clip == lane.id)
                            .map(|p| (p.from, p.to))
                            .collect()
                    };
                    for (a, z) in portions {
                        let on = highlight(a, z);
                        if on.is_positive() {
                            draw.rect_filled(on, 2., color.gamma_multiply(0.16));
                            arrange::miniature(
                                &draw.with_clip_rect(on),
                                wave_rect,
                                &mut self.peaks,
                                &self.session.p,
                                b,
                                c,
                                color,
                            );
                        }
                    }
                    let bounds = d.active_bounds(lane.id);
                    let quantize = |px| frame(px).clamp(bounds.start, bounds.end);
                    self.mark(format!("take-lane-{}", lane.id), available);
                    let drag = ui
                        .interact(
                            available,
                            ui.id().with(("perform", lane.id)),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::Crosshair);
                    if drag.drag_started() {
                        if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                            self.stop(false);
                            d.dragging = Some((lane.id, quantize(pos.x)));
                        }
                    }
                    if let Some((who, anchor)) = d.dragging.filter(|v| v.0 == lane.id) {
                        if let Some(pos) = drag.interact_pointer_pos() {
                            let tip = quantize(pos.x);
                            let area = Choice {
                                clip: who,
                                from: anchor.min(tip),
                                to: anchor.max(tip),
                            };
                            if area.from < area.to {
                                let on = highlight(area.from, area.to);
                                draw.rect_filled(on, 0., color.gamma_multiply(0.4));
                                draw.rect_stroke(
                                    on,
                                    0.,
                                    Stroke::new(2.0_f32, TEXT),
                                    StrokeKind::Inside,
                                );
                                if drag.drag_stopped() {
                                    new_area = Some(area);
                                }
                            }
                        }
                    }
                    if drag.clicked() {
                        if let Some(pos) = drag.interact_pointer_pos() {
                            let f = quantize(pos.x);
                            if let Some(c) = d
                                .action
                                .picks
                                .iter()
                                .find(|c| c.clip == lane.id && c.from <= f && c.to > f)
                            {
                                selected_pick = Some(*c);
                            } else {
                                self.stop(false);
                                let to = (f + u64::from(RATE) / 2).min(bounds.end);
                                let from = f.min(to - 1);
                                d.selected = Some(Selection {
                                    area: Choice {
                                        clip: lane.id,
                                        from,
                                        to,
                                    },
                                    editing: None,
                                    pending: true,
                                });
                            }
                        }
                    }
                    if let Some(s) = d.selected.as_ref().filter(|s| s.area.clip == lane.id) {
                        let on = highlight(s.area.from, s.area.to);
                        if on.is_positive() {
                            draw.rect_stroke(
                                on,
                                2.,
                                Stroke::new(2.0_f32, TEXT),
                                StrokeKind::Inside,
                            );
                        }
                    }
                    if let Some(device) = &self.device {
                        let cursor = x(device.frame());
                        draw.vline(cursor, field.y_range(), Stroke::new(2.0_f32, GOLD));
                    }
                }
            });
        if let Some(area) = new_area {
            if let Err(e) = d.edit(area, None) {
                self.warn(e)
            } else {
                self.tell("Phrase updated. Click a coloured phrase to adjust its edges.")
            }
        } else if let Some(selected) = selected_pick {
            self.stop(false);
            d.select(selected);
        }
        if ui.input(|i| !i.pointer.any_down()) {
            d.dragging = None;
        }
        if let Some(i) = remove {
            self.stop(false);
            let id = d.action.takes.remove(i);
            d.lanes.remove(i);
            d.selected = None;
            for item in d.undo.iter_mut().chain(&mut d.redo) {
                item.picks.retain(|c| c.clip != id);
                if item.selected.as_ref().is_some_and(|s| s.area.clip == id) {
                    item.selected = None;
                }
            }
        }
    }
    fn comp_options(&mut self, ui: &mut Ui, d: &mut Draft) {
        ui.add_space(4.);
        let mut reset = false;
        let mut replace = None;
        let mut restore = None;
        ui.horizontal_wrapped(|ui| {
            let id = d
                .selected
                .as_ref()
                .map(|s| s.area.clip)
                .unwrap_or(d.lanes[0].id);
            let span = d.active_bounds(id);
            let index = d.lanes.iter().position(|l| l.id == id).unwrap();
            let frames = pill(ui, "Frames", d.frames, BLUE);
            self.mark("comp-frames", frames.rect);
            if frames.clicked() {
                d.frames = !d.frames;
            }
            let tag = d.lane_tag(index);
            if let Some(selection) = &mut d.selected {
                ui.separator();
                let c = &mut selection.area;
                ui.colored_label(accent(index), tag);
                let a = editor::trim_field(
                    ui,
                    &mut c.from,
                    span.start..=c.to - 1,
                    "From ",
                    RATE,
                    d.frames,
                );
                let b =
                    editor::trim_field(ui, &mut c.to, c.from + 1..=span.end, "To ", RATE, d.frames);
                self.mark("comp-from", a.rect);
                self.mark("comp-to", b.rect);
                if a.changed() || b.changed() {
                    selection.pending = selection.editing != Some(*c);
                    self.stop(false);
                }
                let apply = ui.add_enabled(
                    selection.pending,
                    Button::new(if index == 0 {
                        "Restore main"
                    } else {
                        "Use range"
                    }),
                );
                self.mark("comp-apply", apply.rect);
                if apply.clicked() {
                    replace = Some((*c, selection.editing));
                }
                if selection.pending {
                    let clear = ui.button("Reset range");
                    self.mark("comp-reset", clear.rect);
                    if clear.clicked() {
                        reset = true;
                    }
                } else if let Some(old) = selection.editing {
                    let erase = ui.button("Remove phrase");
                    self.mark("comp-erase", erase.rect);
                    if erase.clicked() {
                        restore = Some(Choice {
                            clip: d.action.takes[0],
                            ..old
                        });
                    }
                }
            } else {
                hint(
                    ui,
                    "Choose a take name or click a waveform to enter a range.",
                );
            }
        });
        if reset {
            self.stop(false);
            d.reset_range();
        }
        if let Some((c, old)) = replace.or_else(|| restore.map(|c| (c, None))) {
            self.stop(false);
            if let Err(e) = d.edit(c, old) {
                self.warn(e);
            }
        }
        ui.add_space(3.);
        ui.horizontal_wrapped(|ui| {
            let main = ui.button("Hear main");
            let result = ui.add_enabled(d.valid(&self.session.p).is_ok(), Button::new("Hear comp"));
            self.mark("comp-hear-main", main.rect);
            self.mark("comp-hear-result", result.rect);
            if main.clicked() {
                self.hear_comp(d, false);
            }
            if result.clicked() {
                self.hear_comp(d, true);
            }
            let stop = ui.add_enabled(self.active(), Button::new("Stop"));
            self.mark("comp-stop", stop.rect);
            if stop.clicked() {
                self.stop(false);
            }
            let bed = ui.checkbox(&mut d.backing, "With backing");
            self.mark("comp-backing", bed.rect);
            let whole = ui.checkbox(&mut d.whole, "Whole take");
            if bed.changed() || whole.changed() {
                self.stop(false);
            }
            if d.selected.is_some() && !d.whole {
                hint(ui, "Preview includes 0.5 s on each side.");
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui|{
            hint(ui,"Crossfade");
            let fade=ui.add(egui::DragValue::new(&mut d.action.fade)
                .range(0..=comp::MAX_FADE)
                .speed(6.)
                .custom_formatter(|n,_|format!("{:.3} ms",n/48.))
                .custom_parser(|s|s.trim().trim_end_matches("ms").trim().parse::<f64>().ok().filter(|n|n.is_finite()).map(|n|(n*48.).round()))
                .update_while_editing(false));
            self.mark("comp-fade",fade.rect);
            if fade.changed(){self.stop(false);}
            for (ms,title) in [(0,"Hard cut"),(5,"5 ms"),(20,"20 ms")]{
                let pick=pill(ui,title,d.action.fade==ms*48,GOLD);
                self.mark(if ms==0{"comp-hard".into()}else{format!("comp-{ms}")},pick.rect);
                if pick.clicked(){self.stop(false);d.action.fade=ms*48;}
            }
            ui.separator();
            for (name,deep) in [("Deep Copy",true),("Linked Copy",false)] {
                let mode=pill(ui,name,d.action.deep==deep,LILAC);
                self.mark(if deep{"comp-deep"}else{"comp-linked"},mode.rect);
                if mode.clicked(){d.action.deep=deep;}
                mode.on_hover_text(if deep{"Edit new blocks independently. The original audio is stored once."}else{"Use the same blocks. Source edits will affect every linked use."});
            }
            let original=ui.checkbox(&mut d.action.mute_originals,format!("Mute {}",plural(d.lanes.len(),"original")));
            self.mark("comp-mute",original.rect);
            original.on_hover_text("Mute only these clips. Other clips stay unchanged. Preview compares one performance at a time.");
        });
        ui.add_space(3.);
        if let Err(issue) = d.valid(&self.session.p) {
            ui.colored_label(
                if d.action.picks.is_empty() {
                    MUTED
                } else {
                    GOLD
                },
                issue,
            );
        } else if !d.action.mute_originals {
            ui.colored_label(
                GOLD,
                "Other takes may play with the new track. Check for doubled sound.",
            );
        } else {
            let copy = if d.action.deep {
                "Independent blocks"
            } else {
                "Linked blocks. Content edits affect originals"
            };
            let join = if d.action.fade == 0 {
                "Hard cuts"
            } else {
                "Crossfades centred where possible"
            };
            hint(
                ui,
                format!("{copy}  /  Main track mix and automation  /  {join}"),
            );
        }
    }
}
