//! Delivery options live outside the song. A position in a nested editor
//! resolves to the occurrence that was opened from the arrangement.
use super::ui::*;
use super::*;
use egui::{Button, RichText, Ui};
use formats::Excerpt;

type Chosen = (Vec<Vec<Id>>, bool);
pub(super) type MasterScope = (Option<Excerpt>, u64);
#[derive(Default)]
pub(super) struct Options {
    pub(super) range: Option<Excerpt>,
    pub(super) items: bool,
    pub(super) include_muted: bool,
    pub(super) literal_keys: bool,
    range_tail: bool,
    frames: bool,
    checked: Option<Checked>,
}

struct Checked {
    state: u64,
    explode: bool,
    selected: Vec<Id>,
    trail: Vec<Id>,
    scope: Id,
    info: Result<formats::SelectionInfo>,
}

impl Checked {
    fn matches(&self, s: &Studio, explode: bool) -> bool {
        self.state == s.session.state
            && self.explode == explode
            && self.scope == s.scope()
            && self.trail == s.view.trail
            && self.selected == s.view.selected
    }
}

impl Studio {
    pub(super) fn master_scope(&self) -> MasterScope {
        let use_tail = if self.delivery.range.is_some() {
            self.delivery.range_tail
        } else {
            self.tail
        };
        (
            self.delivery.range,
            if use_tail {
                self.session.p.tail_frames()
            } else {
                0
            },
        )
    }
    pub(super) fn selection_paths(&self) -> Result<Vec<Vec<Id>>> {
        if self.view.selected.is_empty() {
            return Err("Select clips in Arrange, then return to Export.".into());
        }
        if self.scope() != 0 && self.view.trail.is_empty() {
            return Err(
                "Open a group from the song timeline to choose a specific placement.".into(),
            );
        }
        Ok(self
            .view
            .selected
            .iter()
            .map(|id| {
                let mut path = self.view.trail.clone();
                path.push(*id);
                path
            })
            .collect())
    }
    fn selected_range(&self) -> Result<Excerpt> {
        formats::selected_bounds(&self.session.p, &self.selection_paths()?)
    }
    fn selected_info(&mut self, explode: bool) -> Result<formats::SelectionInfo> {
        if !self
            .delivery
            .checked
            .as_ref()
            .is_some_and(|c| c.matches(self, explode))
        {
            self.delivery.include_muted = false;
            let info = self
                .selection_paths()
                .and_then(|paths| formats::selection_info(&self.session.p, &paths, explode));
            self.delivery.checked = Some(Checked {
                state: self.session.state,
                explode,
                trail: self.view.trail.clone(),
                selected: self.view.selected.clone(),
                scope: self.scope(),
                info,
            });
        }
        self.delivery.checked.as_ref().unwrap().info.clone()
    }
    pub(super) fn item_scope(&mut self, mode: Output) -> Result<Option<Chosen>> {
        if !self.delivery.items {
            return Ok(None);
        }
        self.selected_info(mode == Output::Explode)?;
        Ok(Some((self.selection_paths()?, self.delivery.include_muted)))
    }
    fn hear_selection(&mut self, mode: Output) {
        if self.silent || self.recording() {
            return;
        }
        self.stop(false);
        let result = (|| {
            let (paths, include_muted) = self
                .item_scope(mode)?
                .ok_or("Choose a placement to hear it.")?;
            let (score, w) = formats::preview_item(
                &self.session.p,
                &paths,
                mode == Output::Explode,
                include_muted,
            )?;
            self.listen.path().play_excerpt(
                &score,
                w,
                if self.tail {
                    self.session.p.tail_frames()
                } else {
                    0
                },
            )
        })();
        self.start_audio(result, Transport::Preview);
    }
    fn hear_range(&mut self) {
        let (Some(span), tail) = self.master_scope() else {
            return;
        };
        if self.silent || self.recording() {
            return;
        }
        self.stop(false);
        let result = self.listen.path().play_excerpt(&self.session.p, span, tail);
        self.start_audio(result, Transport::Preview);
    }
    fn item_choices(&mut self, ui: &mut Ui, mode: Output, ready: bool) -> bool {
        ui.horizontal_wrapped(|ui| {
            let all = ui.selectable_value(&mut self.delivery.items, false, "All placements");
            self.mark("export-all", all.rect);
            if all.clicked() {
                self.delivery.include_muted = false;
            }
            let sel = ui.selectable_value(&mut self.delivery.items, true, "Selected clips");
            self.mark("export-selected", sel.rect);
        });
        if !self.delivery.items {
            hint(ui, "Muted placements print as silence.");
            return true;
        }
        let summary = match self.selected_info(mode == Output::Explode) {
            Ok(info) => info,
            Err(why) => {
                ui.colored_label(GOLD, why);
                return false;
            }
        };
        ui.horizontal_wrapped(|ui| {
            if summary.count == 1 {
                let hear = ui
                    .add_enabled(
                        ready && (summary.muted == 0 || self.delivery.include_muted),
                        Button::new("Hear clip"),
                    )
                    .on_disabled_hover_text("Enable the clip for these files to hear it.");
                self.mark("hear-item", hear.rect);
                if hear.clicked() {
                    self.hear_selection(mode);
                }
                ui.add(egui::Label::new(RichText::new(&summary.first).strong()).truncate())
                    .on_hover_text(&summary.first);
            } else {
                ui.label(format!(
                    "{} selected   /   {} files",
                    self.selected().len(),
                    summary.count
                ));
            }
        });
        if summary.muted > 0 {
            let b = ui.checkbox(
                &mut self.delivery.include_muted,
                "Unmute for these files only",
            );
            self.mark("export-unmute", b.rect);
            if self.delivery.include_muted {
                hint(
                    ui,
                    "The clips stay muted in the song. Each group keeps its internal mix.",
                );
            } else {
                ui.colored_label(
                    GOLD,
                    if summary.muted == 1 {
                        "One muted clip will export as silence.".to_string()
                    } else {
                        format!("{} muted clips will export as silence.", summary.muted)
                    },
                );
            }
        }
        true
    }
    fn range_choices(&mut self, ui: &mut Ui, duration: u64, ready: bool) -> bool {
        let mut range = self.delivery.range;
        ui.horizontal_wrapped(|ui| {
            let all = ui.selectable_label(range.is_none(), "Whole song");
            self.mark("export-song", all.rect);
            if all.clicked() {
                range = None;
                self.delivery.range_tail = false;
            }
            let part = ui
                .add_enabled_ui(duration > 0, |ui| {
                    ui.selectable_label(range.is_some(), "Time range")
                })
                .inner;
            self.mark("export-range", part.rect);
            if let Some(mark) = self.use_arrange_range(ui, "range-arrange") {
                range = Some(mark);
                self.delivery.range_tail = false;
            }
            if part.clicked() && range.is_none() {
                range = Some(self.selected_range().unwrap_or(Excerpt {
                    start: 0,
                    end: duration,
                }));
            }
        });
        let Some(mut span) = range else {
            self.delivery.range = None;
            return true;
        };
        ui.horizontal_wrapped(|ui| {
            let bounds = 0..=duration.max(span.start).max(span.end);
            let a = editor::trim_field(
                ui,
                &mut span.start,
                bounds.clone(),
                "In  ",
                RATE,
                self.delivery.frames,
            );
            self.mark("range-in", a.rect);
            let b = editor::trim_field(
                ui,
                &mut span.end,
                bounds,
                "Out  ",
                RATE,
                self.delivery.frames,
            );
            self.mark("range-out", b.rect);
            let frames = ui.checkbox(&mut self.delivery.frames, "Frames");
            self.mark("range-frames", frames.rect);
        });
        let mut preview = false;
        ui.horizontal_wrapped(|ui| {
            let choose = ui
                .add_enabled(
                    !self.selected().is_empty(),
                    Button::new("Use selected bounds"),
                )
                .on_hover_text(
                    "Use the start and end of the selected clips. Every active track is included.",
                );
            self.mark("range-selected", choose.rect);
            if choose.clicked() {
                match self.selected_range() {
                    Ok(w) => span = w,
                    Err(e) => self.warn(e),
                }
            }
            let hear = ui.add_enabled(
                ready && span.length(duration, 0).is_ok(),
                Button::new("Hear range"),
            );
            self.mark("range-hear", hear.rect);
            preview = hear.clicked();
            if span.start < span.end {
                hint(
                    ui,
                    if self.delivery.frames {
                        format!("{} frames", span.end - span.start)
                    } else {
                        time(span.end - span.start)
                    },
                );
            }
        });
        self.delivery.range = Some(span);
        if let Err(why) = span.length(duration, 0) {
            ui.colored_label(GOLD, why);
            return false;
        }
        if preview {
            self.hear_range();
        }
        true
    }
    pub(super) fn delivery_choices(
        &mut self,
        ui: &mut Ui,
        mode: Output,
        duration: u64,
        ready: bool,
    ) -> bool {
        let clips = matches!(mode, Output::Blocks | Output::Explode);
        let valid = if clips {
            self.item_choices(ui, mode, ready)
        } else {
            self.range_choices(ui, duration, ready)
        };
        let ranged = !clips && self.delivery.range.is_some();
        let option = if ranged {
            &mut self.delivery.range_tail
        } else {
            &mut self.tail
        };
        let tail = ui.checkbox(
            option,
            format!(
                "Include note and effect tails ({:.2} s)",
                self.session.p.tail_frames() as f64 / RATE as f64
            ),
        );
        self.mark("export-tail", tail.rect);
        if ranged {
            tail.on_hover_text("Out excludes the next frame. A tail releases held notes and stops new audio at Out.");
        }
        valid
    }
}
