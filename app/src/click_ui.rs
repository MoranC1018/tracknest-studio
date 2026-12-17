//! A search changes the displayed input and range. Keep a route back to
//! the exact previous zoom and selection until the musician dismisses it.
use super::*;
use crate::repair::{self, Action as Fix};
use std::ops::Range;

#[derive(Clone, Copy)]
pub(super) struct Search {
    original: Option<usize>,
    ranges: [[u64; 2]; 2],
    frames: bool,
    window: Window,
    last: [u64; 2],
    lane: usize,
}
impl Search {
    fn scope(self) -> [u64; 2] {
        self.ranges[self.original.unwrap_or(0)]
    }
    fn here(self, v: &WaveView) -> bool {
        v.selected == Some(self.lane) && v.bounds() == self.last
    }
}

pub(super) fn context(r: Range<u64>, info: &SourceView) -> Range<u64> {
    if r.end - r.start > repair::click_limit(info.rate) {
        return r;
    }
    let margin = u64::from(info.rate) / 4;
    r.start.saturating_sub(margin)..(r.end + margin).min(info.total)
}

impl Studio {
    pub(in crate::studio) fn show_candidate(&mut self, candidate: repair::Candidate) {
        let Some((id, side, r)) = self.checked(candidate.selection(&self.session)) else {
            return;
        };
        let v = &mut self.wave;
        if id != self.focus || id != v.block || v.tool != Tool::Repair {
            return;
        }
        let Some(a) = self.session.p.media.get(&v.source) else {
            return;
        };
        let last = [r.start, r.end];
        let mut search = v.search.filter(|s| s.here(v)).unwrap_or(Search {
            original: v.selected,
            ranges: v.ranges,
            window: v.window,
            frames: self.trim_frames,
            last,
            lane: side,
        });
        search.last = last;
        search.lane = side;
        v.search = Some(search);
        v.select(Some(side));
        v.set(last);
        v.window = Window::at(
            a.frames,
            (r.start + r.end) / 2,
            (r.end - r.start).saturating_mul(5).max(64),
        );
        self.trim_frames = true;
        let label = if a.channels == 1 {
            "mono"
        } else if side == 0 {
            "left"
        } else {
            "right"
        };
        self.tell(format!(
            "Possible click on {label} at frame {}. Listen before applying. No audio changed.",
            r.start
        ));
    }
    pub(super) fn click_controls(
        &mut self,
        ui: &mut Ui,
        b: &Block,
        info: &SourceView,
        v: &mut WaveView,
        label: &str,
    ) {
        let [a, z] = v.bounds();
        let short = z - a <= repair::click_limit(info.rate);
        let pad = u64::from(info.rate) / 1000;
        let ready = short && a >= pad && info.total - z >= pad;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 6.;
            ui.spacing_mut().item_spacing.x = 5.;
            self.click_search(ui, b.id, v);
            if ready {
                ui.separator();
                let preview = ui.button("Hear repair");
                self.mark("click-preview", preview.rect);
                if preview.on_hover_text(
                    "Try the proposed change with earlier edits and up to ¼ second of audio on either side."
                ).clicked() {
                    self.preview_click(b.id, v.selected, a..z, context(a..z, info))
                }
                let apply = primary(ui, &format!("Heal {label}"), MINT);
                self.mark("click-heal", apply.rect);
                if apply.has_focus() {
                    self.mark("click-heal-focus", apply.rect);
                }
                if apply.on_hover_text(
                    "Estimate these samples from their neighbors. Updates linked uses. Undo restores the previous sound."
                ).clicked() {
                    self.repair_input(b.id, v.selected, a..z, Fix::HealClick)
                }
                hint(ui, "Preview includes nearby audio");
            } else if short {
                hint(ui, "Leave 1 ms on both sides to repair a click.");
            } else {
                hint(ui, "Find an isolated spike or select up to 3 ms to repair by hand.");
            }
        });
    }

    fn click_search(&mut self, ui: &mut Ui, id: Id, v: &mut WaveView) {
        let [a, z] = v.bounds();
        if let Some(s) = v.search.filter(|s| s.here(v)) {
            // Resume in time then channel order. The other input can have
            // a fault at exactly the same time, or within the previous gap.
            let same_frame = s.original.is_none() && s.lane == 0;
            let start = if same_frame { a } else { a + 1 };
            let end = s.scope()[1];
            let next = ui.add_enabled(start < end, egui::Button::new("Next click"));
            self.mark("click-next", next.rect);
            if next
                .on_hover_text("Keep searching the previous range. No audio changes.")
                .clicked()
            {
                self.find_click(id, s.original, start..end, same_frame);
            }
        } else {
            let find = ui.button("Find click");
            self.mark("click-find", find.rect);
            if find.on_hover_text(
                "Look for an isolated spike in the selection. A drum hit or consonant may be intentional."
            ).clicked() {
                self.find_click(id, v.selected, a..z, false)
            }
        }
        if let Some(s) = v.search {
            let back = ui.button("Back to range");
            self.mark("click-back", back.rect);
            if back
                .on_hover_text("Restore the previous selection and zoom. Keep any applied edits.")
                .clicked()
            {
                v.select(s.original);
                v.ranges = s.ranges;
                v.window = s.window;
                v.search = None;
                self.trim_frames = s.frames;
                self.tell("Search range restored. Your edits are unchanged.");
            }
        }
    }
}
