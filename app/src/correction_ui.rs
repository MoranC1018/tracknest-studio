//! Edit one phrase in source frames. Drafts never change the document.
use super::*;
use crate::correction::{Change, Settings, CENTS};
use egui::Button;

#[derive(Clone, Copy, PartialEq)]
struct Selection {
    bounds: [u64; 2],
    side: Option<usize>,
    saved: [Option<Settings>; 2],
}
#[derive(Default)]
pub(super) struct Draft {
    selection: Option<Selection>,
    values: Settings,
}
fn marked(c: &Change) -> [u64; 2] {
    let r = c.range();
    [r.start, r.end]
}

fn at(route: &Route, side: usize, position: u64) -> Option<&Change> {
    let list = route.inputs[side].corrections.changes();
    let i = list.partition_point(|v| v.range().end <= position);
    list.get(i).filter(|v| v.range().contains(&position))
}
pub(super) fn recall(view: &mut WaveView, route: &Route, side: usize, at_frame: u64) -> bool {
    let Some(change) = at(route, side, at_frame) else {
        return false;
    };
    let both = view.selected.is_none() && at(route, 1 - side, at_frame) == Some(change);
    view.select(if both { None } else { Some(side) });
    view.set(marked(change));
    true
}
/// On the first visit, offer a saved edit instead of a non-editable
/// overlap across the default selection. Respect deliberate subranges and
/// never move the selection to audio outside the trim.
pub(super) fn first_edit(view: &mut WaveView, route: &Route, trim: [u64; 2]) {
    if view.correction.selection.is_some() || view.bounds() != trim {
        return;
    }
    let first = (0..2)
        .filter(|i| view.selected.is_none_or(|s| s == *i))
        .filter_map(|side| {
            let list = route.inputs[side].corrections.changes();
            let pos = list.partition_point(|v| v.range().start < trim[0]);
            let edit = list.get(pos).filter(|v| v.range().end <= trim[1])?;
            Some((edit.range().start, side))
        })
        .min();
    if let Some((frame, side)) = first {
        recall(view, route, side, frame);
    }
}
fn next(view: &mut WaveView, route: &Route, total: u64) {
    let selected = view.selected;
    let start = view.bounds()[0];
    let choice = (0..2)
        .filter(|i| selected.is_none_or(|s| s == *i))
        .flat_map(|i| {
            route.inputs[i]
                .corrections
                .changes()
                .iter()
                .map(move |c| (c.range().start, i))
        })
        .min_by_key(|(frame, side)| (*frame <= start, *frame, *side));
    if let Some((frame, side)) = choice {
        recall(view, route, side, frame);
        let [a, b] = view.bounds();
        if a < view.window.start || b > view.window.end {
            view.window = Window::at(total, a + (b - a) / 2, view.window.width().max((b - a) * 2));
        }
    }
}
impl Studio {
    pub(super) fn correction_controls(
        &mut self,
        ui: &mut Ui,
        b: &Block,
        info: &SourceView,
        view: &mut WaveView,
    ) {
        let Some(route) = b.route() else { return };
        let bounds = view.bounds();
        let [from, to] = bounds;
        let side = view.selected;
        let mut overlap = false;
        let mut any = false;
        let saved = [0, 1].map(|i| {
            if side.is_some_and(|s| s != i) {
                return None;
            }
            let list = route.inputs[i].corrections.changes();
            any |= !list.is_empty();
            let pos = list.partition_point(|c| c.range().end <= from);
            let c = list.get(pos).filter(|c| c.range().start < to)?;
            if marked(c) != bounds {
                overlap = true;
                return None;
            }
            Some(c.settings())
        });
        let mixed = side.is_none() && saved[0] != saved[1];
        let current = saved[0].or(saved[1]).unwrap_or_default();
        let selection = Selection {
            bounds,
            side,
            saved,
        };
        let draft = &mut view.correction;
        if draft.selection != Some(selection) {
            draft.selection = Some(selection);
            draft.values = current;
        }
        let mut action = None;
        let mut navigate = false;
        let ready = !mixed && !overlap;
        let values = &mut draft.values;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.spacing_mut().button_padding.x = 6.;
            let pitch = ui.add(
                DragValue::new(&mut values.cents)
                    .prefix("Pitch ")
                    .suffix(" cents")
                    .speed(0.5)
                    .range(-CENTS..=CENTS),
            );
            self.mark("correct-pitch", pitch.rect);
            pitch.on_hover_text(
                "100 cents is one semitone. Shift the note with its slides and vibrato.",
            );
            let scale = f64::from(info.rate) / 1000.;
            let timing = if self.trim_frames {
                let limit = (info.rate / 4) as i32;
                ui.add(
                    DragValue::new(&mut values.frames)
                        .prefix("Move ")
                        .suffix(" frames")
                        .range(-limit..=limit)
                        .speed(1.),
                )
            } else {
                let mut ms = f64::from(values.frames) / scale;
                let response = ui.add(
                    DragValue::new(&mut ms)
                        .prefix("Move ")
                        .suffix(" ms")
                        .range(-250.0..=250.0)
                        .speed(0.25)
                        .min_decimals(1)
                        .max_decimals(3),
                );
                if response.changed() {
                    let limit = (info.rate / 4) as i32;
                    values.frames = ((ms * scale).round() as i32).clamp(-limit, limit);
                }
                response
            };
            self.mark("correct-move", timing.rect);
            timing.on_hover_text(
                "Negative moves earlier. Positive moves later. Leave quiet space at both ends.",
            );
            let (step, tip) = if self.trim_frames {
                (1, "Move by one source frame")
            } else {
                ((10. * scale).round() as i32, "Move by 10 milliseconds")
            };
            for (label, dir) in [("Earlier", -1), ("Later", 1)] {
                let n = values.frames + dir * step;
                let button = ui.add_enabled(n.unsigned_abs() <= info.rate / 4, Button::new(label));
                self.mark(format!("correct-{label}"), button.rect);
                if button.on_hover_text(tip).clicked() {
                    values.frames = n;
                }
            }
            if any {
                let button = ui.button("Next edit");
                self.mark("correct-next", button.rect);
                navigate = button
                    .on_hover_text("Select the next correction on this input.")
                    .clicked();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding.x = 7.;
            for (label, key, settings, preview, enabled, tip) in [
                (
                    "Hear dry",
                    "dry",
                    Settings::default(),
                    true,
                    true,
                    "Bypass this local edit. Keep the same lead-in and other processing.",
                ),
                (
                    "Hear change",
                    "hear",
                    *values,
                    true,
                    *values != Settings::default(),
                    "Try the current settings with exactly the same lead-in.",
                ),
                (
                    "Apply",
                    "apply",
                    *values,
                    false,
                    *values != current && *values != Settings::default(),
                    "Update the selected phrase and all linked uses.",
                ),
                (
                    "Reset range",
                    "reset",
                    Settings::default(),
                    false,
                    current != Settings::default() || *values != current,
                    "Clear the pitch and timing change for just this range.",
                ),
            ] {
                let button = ui.add_enabled(ready && enabled, Button::new(label));
                self.mark(format!("correct-{key}"), button.rect);
                if key == "apply" && button.has_focus() {
                    self.mark("correct-focus", button.rect);
                }
                if button.on_hover_text(tip).clicked() {
                    if key == "reset" && current == Settings::default() {
                        *values = current;
                    } else {
                        action = Some((settings, preview));
                    }
                }
            }
            let uses = self.session.p.uses(b.id);
            if uses > 1 {
                ui.colored_label(GOLD, format!("All {uses} linked uses"));
            } else {
                hint(ui, "This recording");
            }
        });
        if overlap {
            ui.colored_label(
                GOLD,
                "Overlapping correction. Click its mark or choose Next edit.",
            );
        } else if mixed {
            ui.colored_label(GOLD, "These inputs have different edits. Choose L or R.");
        } else if current != Settings::default() {
            hint(
                ui,
                format!(
                    "Applied pitch {:+} cents, timing {:+} frames. Reset range keeps other edits.",
                    current.cents, current.frames
                ),
            );
        } else if from == 0 && to == info.total {
            hint(
                ui,
                "Whole take selected. Drag over one note or include quiet space to move a phrase.",
            );
        } else {
            hint(ui,"Drag over one note. Include quiet space to move it. Negative values move it earlier.");
        }
        if navigate {
            next(view, route, info.total);
        }
        if let Some((settings, preview)) = action {
            if self.recording() {
                self.warn("Finish recording before correcting a phrase.");
                return;
            }
            let padding = u64::from(info.rate) / 4;
            let context = from.saturating_sub(padding)..(to + padding).min(info.total);
            // A single side can belong to a shared stereo alignment. Preserve
            // that exact map when comparing an already-applied setting.
            if preview && settings == current {
                self.preview(
                    crate::repair::preview(b, info.count, side, context, false),
                    None,
                );
                return;
            }
            let Some(plan) = self.checked(crate::correction::Plan::new(
                &self.session,
                b.id,
                side,
                from..to,
                settings,
            )) else {
                return;
            };
            self.correct_phrase(plan, preview.then_some(context), side);
        }
    }
}
