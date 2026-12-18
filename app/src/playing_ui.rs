//! A single auditionable draft for the selected placement, shared pattern or note.
use super::ui::*;
use super::*;
use egui::{Context, DragValue, Key, Ui, ViewportId};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Target {
    Clip(Id),
    Pattern(Id),
    Note(Id, Id),
    // Beat targets carry the row track so the nested clip stays in the preview.
    Piece(Id),
    Hit(Id, Id),
}

pub(super) struct Draft {
    owner: ViewportId,
    project: Id,
    revision: u64,
    target: Target,
    block: Id,
    caption: String,
    scope: String,
    parent: Playing,
    varies: [bool; 7],
    picked: bool,
    drum_body: bool,
    upright: bool,
    original: Playing,
    value: Playing,
    audible: bool,
    beat_clip: Playing,
}

/// Show only fields somebody actually set. A pinned zero still matters.
pub(super) fn settings_line(label: &str, v: Playing) -> String {
    if v.empty() {
        return String::new();
    }
    let fields = [
        v.cents.map(|x| format!("Tuning {x:+} cents")),
        v.tone_db.map(|x| format!("Tone {x:+} dB")),
        v.attack_db.map(|x| format!("Attack {x:+} dB")),
        v.damp_db_s.map(|x| format!("Damping {x} dB/s")),
        v.octave_ring
            .map(|x| format!("Octave ring {x}% (Bright Upright)")),
        v.drum_body.map(|x| format!("Drum body {x}%")),
        v.string_contact
            .map(|x| format!("String contact {x}% (Picked Bass)")),
    ];
    format!(
        "\n{label}  /  {}",
        fields.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    )
}
pub(super) fn clip_description(b: &Block, c: &Placement) -> String {
    let Kind::Notes { playing, notes, .. } = &b.kind else {
        return String::new();
    };
    let mut text = String::from("\nRight-click for Performance.");
    text.push_str(&settings_line("Clip", c.playing));
    let until = c.offset + c.span.unwrap_or(b.length - c.offset);
    if notes
        .iter()
        .any(|n| n.at + n.len > c.offset && n.at < until && !n.playing.empty())
    {
        text.push_str("\nIndividual notes have settings of their own.");
    }
    text.push_str(&settings_line("Pattern", *playing));
    text
}
pub(super) fn note_description(n: &Note, base: Playing) -> String {
    format!(
        "Right-click for Performance.{}{}",
        settings_line("Note", n.playing),
        settings_line("Pattern", base)
    )
}

impl Target {
    fn note(self) -> Option<Id> {
        match self {
            Self::Note(_, n) | Self::Hit(_, n) => Some(n),
            _ => None,
        }
    }
    fn draft(self, owner: ViewportId, session: &Session) -> Option<Draft> {
        let p = &session.p;
        let (id, c, beat_clip) = match self {
            Self::Clip(c) => {
                let clip = p.clip(c)?;
                (clip.block, Some(clip), Playing::default())
            }
            Self::Pattern(id) | Self::Note(id, _) => (id, None, Playing::default()),
            Self::Piece(track) | Self::Hit(track, _) => {
                let [clip] = p.track(track)?.clips.as_slice() else {
                    return None;
                };
                (clip.block, None, clip.playing)
            }
        };
        let b = p.blocks.get(&id)?;
        let Kind::Notes {
            notes,
            playing,
            preset,
            ..
        } = &b.kind
        else {
            return None;
        };
        let shared = || match p.uses(id) {
            0 => "Edits stay with this block when you place it.".to_owned(),
            1 => "Edits follow this block, including future linked copies.".to_owned(),
            n => format!("This edit affects all {n} linked placements."),
        };
        let (title, scope, mut parent, original) = match self {
            Self::Clip(cid) => {
                let parent = p.scope_of(p.owner(cid)?.id)?;
                let scope = if parent == 0 {
                    "Only this clip. Other placements keep their performance.".into()
                } else {
                    format!(
                        "Inside {}  /  {}. Linked groups share this clip.",
                        arrange::short(&p.blocks.get(&parent)?.name, 28),
                        usage_label(p.uses(parent))
                    )
                };
                ("Clip".to_owned(), scope, *playing, c?.playing)
            }
            Self::Pattern(_) | Self::Piece(_) => {
                let label = if matches!(self, Self::Piece(_)) {
                    "Drum"
                } else {
                    "Pattern"
                };
                (label.to_owned(), shared(), Playing::default(), *playing)
            }
            Self::Note(_, n) | Self::Hit(_, n) => {
                let event = notes.iter().find(|v| v.id == n)?;
                let label = if matches!(self, Self::Hit(..)) {
                    "Hit".to_owned()
                } else {
                    format!("Note {}", note_name(event.key))
                };
                (label, shared(), *playing, event.playing)
            }
        };
        // A trimmed clip can start halfway through a phrase. Show only
        // inherited values of notes which will actually sound in this clip.
        let mut varies = [false; 7];
        let mut audible = !notes.is_empty();
        if let Some(c) = c {
            let until = c.offset + c.span.unwrap_or(b.length - c.offset);
            let mut active = notes
                .iter()
                .filter(|n| n.at + n.len > c.offset && n.at < until)
                .map(|n| n.playing.over(*playing));
            if let Some(first) = active.next() {
                parent = first;
                for v in active {
                    varies[0] |= v.cents.unwrap_or(0) != parent.cents.unwrap_or(0);
                    varies[1] |= v.tone_db.unwrap_or(0) != parent.tone_db.unwrap_or(0);
                    varies[2] |= v.attack_db.unwrap_or(0) != parent.attack_db.unwrap_or(0);
                    varies[3] |= v.damp_db_s.unwrap_or(0) != parent.damp_db_s.unwrap_or(0);
                    varies[4] |= v.octave_ring.unwrap_or(0) != parent.octave_ring.unwrap_or(0);
                    varies[5] |= v.drum_body.unwrap_or(0) != parent.drum_body.unwrap_or(0);
                    varies[6] |=
                        v.string_contact.unwrap_or(0) != parent.string_contact.unwrap_or(0);
                }
            } else {
                audible = false;
            }
        }
        Some(Draft {
            owner,
            project: p.id,
            revision: session.rev,
            target: self,
            block: id,
            caption: format!("{title}   /   {}", b.name),
            upright: preset == "bright-upright",
            picked: preset == "picked-bass",
            drum_body: looproom_instruments::preset(preset).is_some_and(|p| p.has_drum_body()),
            scope,
            parent,
            varies,
            original,
            value: original,
            audible,
            beat_clip,
        })
    }
}
impl Draft {
    fn command(&self, p: &Project, value: Playing) -> Option<Command> {
        if let Target::Clip(clip) = self.target {
            let mut c = p.clip(clip)?.clone();
            c.playing = value;
            return Some(Command::Adjust(c));
        }
        let mut b = p.blocks.get(&self.block)?.clone();
        let Kind::Notes { playing, notes, .. } = &mut b.kind else {
            return None;
        };
        if let Some(id) = self.target.note() {
            notes.iter_mut().find(|n| n.id == id)?.playing = value;
        } else {
            *playing = value;
        }
        Some(Command::Edit(b))
    }
    /// Preview only the instrument. Trim a clip at its source boundaries and
    /// listen to the selected note from its own start, with inherited settings.
    fn solo(&self, p: &Project, value: Playing) -> Option<Block> {
        let mut b = match self.command(p, value)? {
            Command::Edit(mut b) => {
                if let Some(id) = self.target.note() {
                    let note = b.notes_mut()?.iter().find(|n| n.id == id)?.clone();
                    b.length = note.len.max(PPQ);
                    *b.notes_mut()? = vec![Note { at: 0, ..note }];
                }
                b
            }
            Command::Adjust(c) => {
                let mut b = p.blocks.get(&c.block)?.clone();
                let start = c.offset;
                b.length = c.span.unwrap_or(b.length - start);
                let end = start + b.length;
                b.notes_mut()?.retain_mut(|n| {
                    let on = n.at.max(start);
                    let off = (n.at + n.len).min(end);
                    if on >= off {
                        return false;
                    }
                    n.at = on - start;
                    n.len = off - on;
                    n.playing = c.playing.over(n.playing);
                    true
                });
                b
            }
            _ => return None,
        };
        if !self.beat_clip.empty() {
            for n in b.notes_mut()? {
                n.playing = self.beat_clip.over(n.playing);
            }
        }
        b.id = 0;
        Some(b)
    }
}
impl Studio {
    pub(super) fn performance_button(&mut self, ui: &mut Ui, target: Target, changed: bool) {
        let (label, key) = match target {
            Target::Clip(_) => ("Performance", "clip-touch"),
            Target::Pattern(_) => ("Performance", "pattern-touch"),
            Target::Note(..) => ("Note touch", "note-touch"),
            Target::Piece(_) => ("Drum", "piece-touch"),
            Target::Hit(..) => ("Hit", "hit-touch"),
        };
        let response = pill(ui, label, changed, LILAC);
        self.mark(key, response.rect);
        if response
            .on_hover_text(
                "Tune, brighten, accent or damp this instrument. Purple indicates an override.",
            )
            .clicked()
        {
            self.open_performance(ui, target);
        }
    }
    pub(super) fn open_performance(&mut self, ui: &Ui, target: Target) {
        if !ui.is_enabled() || self.recording() || !self.workspace_enabled() {
            return;
        }
        let Some(d) = target.draft(ui.ctx().viewport_id(), &self.session) else {
            return;
        };
        self.stop(false);
        self.performance = Some(d);
        ui.ctx().request_repaint();
    }
    pub(super) fn performance_here(&self, ctx: &Context) -> bool {
        self.performance
            .as_ref()
            .is_some_and(|d| d.owner == ctx.viewport_id())
    }
    pub(super) fn cancel_performance(&mut self) {
        if self.performance.take().is_some() {
            self.stop(false);
            self.tell("Performance changes cancelled.");
        }
    }
    fn performance_fields(&mut self, ui: &mut Ui, d: &mut Draft) {
        let parent = d.parent;
        let v = &mut d.value;
        let fields = [
            (
                "cents",
                "Tuning",
                &mut v.cents,
                parent.cents,
                -600..=600,
                " cents",
                "100 cents is one semitone. On noise sounds this changes colour.",
            ),
            (
                "tone",
                "Tone",
                &mut v.tone_db,
                parent.tone_db,
                -15..=15,
                " dB",
                "Add brightness or soften the top above 1.45 kHz.",
            ),
            (
                "attack",
                "Attack",
                &mut v.attack_db,
                parent.attack_db,
                -12..=12,
                " dB",
                "Bring out the first instant of a note or soften the strike.",
            ),
            (
                "damp",
                "Damping",
                &mut v.damp_db_s,
                parent.damp_db_s,
                0..=60,
                " dB/s",
                "Extra loss each second. Zero keeps the natural sustain.",
            ),
            (
                "ring",
                "Octave ring",
                &mut v.octave_ring,
                parent.octave_ring,
                0..=100,
                "%",
                "Bring out the upper strings on Bright Upright and let them ring after release. Zero retains the original sound.",
            ),
            (
                "body",
                "Drum body",
                &mut v.drum_body,
                parent.drum_body,
                0..=100,
                "%",
                "Emphasise the kick beater, lower snare head, cymbal wash, rim rebound or clap room. Zero keeps the original hit.",
            ),
            (
                "contact",
                "String contact",
                &mut v.string_contact,
                parent.string_contact,
                0..=100,
                "%",
                "Bring out pick and fret noise on Picked Bass. Touch two different notes for a slide, or leave a gap to pluck again. Zero keeps the original sound.",
            ),
        ];
        egui::Grid::new("performance-fields")
            .spacing([20., 9.])
            .show(ui, |ui| {
                for (i, (id, label, field, base, range, unit, help)) in
                    fields.into_iter().enumerate()
                {
                    let inactive = match id {
                        "ring" if !d.upright => Some("Upright only"),
                        "body" if !d.drum_body => Some("Other sound"),
                        "contact" if !d.picked => Some("Other sound"),
                        _ => None,
                    };
                    if let Some(reason) = inactive {
                        if field.is_some() {
                            hint(ui, label);
                            hint(ui, "Inactive");
                            hint(ui, reason);
                            let reset = ui.small_button("Inherit");
                            self.mark(format!("touch-inherit-{id}"), reset.rect);
                            if reset
                                .on_hover_text(format!("Clear the stored {label} setting"))
                                .clicked()
                            {
                                *field = None;
                            }
                            ui.end_row();
                        }
                        continue;
                    }
                    let mut x = field.or(base).unwrap_or(0);
                    ui.strong(label).on_hover_text(help);
                    let input = DragValue::new(&mut x)
                        .speed(1.)
                        .range(range)
                        .suffix(unit)
                        .update_while_editing(false);
                    let control = ui.add_sized([95., 26.], input);
                    self.mark(format!("touch-{id}"), control.rect);
                    if control.on_hover_text(help).changed() {
                        *field = Some(x);
                    }
                    if field.is_some() {
                        ui.colored_label(LILAC, "Override");
                        let reset = ui.small_button("Inherit");
                        self.mark(format!("touch-inherit-{id}"), reset.rect);
                        if reset.on_hover_text("Remove just this override").clicked() {
                            *field = None;
                        }
                    } else {
                        let source = match d.target {
                            Target::Clip(_) if d.varies[i] => "By note",
                            Target::Clip(_) => "Notes",
                            Target::Note(..) | Target::Hit(..) => "Pattern",
                            _ => "Instrument",
                        };
                        hint(ui, source);
                        let set = ui.small_button("Set here");
                        self.mark(format!("touch-set-{id}"), set.rect);
                        if set
                            .on_hover_text("Pin this value even if the defaults change")
                            .clicked()
                        {
                            *field = Some(x);
                        }
                    }
                    ui.end_row();
                }
            });
    }
    pub(super) fn performance_panel(&mut self, ctx: &Context) {
        if !self.performance_here(ctx) {
            return;
        }
        let mut d = self.performance.take().unwrap();
        let cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        if cancel || d.project != self.session.p.id || d.revision != self.session.rev {
            self.stop(false);
            self.tell("Performance changes cancelled.");
            return;
        }
        let mut close = false;
        let mut apply = false;
        let mut hear = None;
        let id = egui::Id::new(("play-instrument", d.project, d.target, d.owner));
        egui::Modal::new(id)
            .frame(card().inner_margin(18))
            .backdrop_color(egui::Color32::from_black_alpha(65))
            .show(ctx, |ui| {
                ui.set_width(407.);
                ui.spacing_mut().item_spacing.y = 7.;
                overline(ui, "PERFORMANCE");
                let caption = egui::RichText::new(&d.caption)
                    .strong()
                    .color(MINT)
                    .size(18.);
                ui.add(egui::Label::new(caption).truncate())
                    .on_hover_text(&d.caption);
                ui.label(&d.scope);
                let message = match d.target {
                    Target::Clip(_) if d.varies.contains(&true) => {
                        "Notes vary. Set a value here to override it across this clip."
                    }
                    Target::Clip(_) => "Untouched values follow the notes and pattern.",
                    Target::Note(..) | Target::Hit(..) => {
                        "Untouched values follow the pattern. Clip settings take priority."
                    }
                    _ => "These defaults apply unless a note or clip sets its own value.",
                };
                if d.beat_clip.empty() {
                    hint(ui, message);
                } else {
                    hint(ui, settings_line("Clip takes priority", d.beat_clip).trim());
                }
                ui.separator();
                self.performance_fields(ui, &mut d);
                ui.add_space(2.);
                hint(
                    ui,
                    "Drag or click to type. Set here keeps a value even at zero.",
                );
                ui.separator();
                ui.horizontal(|ui| {
                    for (key, title, v) in [
                        ("original", "Hear original", d.original),
                        ("hear", "Hear changes", d.value),
                    ] {
                        let btn = ui.add_enabled(d.audible, egui::Button::new(title));
                        self.mark(format!("touch-{key}"), btn.rect);
                        let tip = "Listen to the instrument alone before the track mix";
                        if btn.on_hover_text(tip).clicked() {
                            hear = Some(v);
                        }
                    }
                    if ui
                        .add_enabled(self.active(), egui::Button::new("Stop"))
                        .clicked()
                    {
                        self.stop(false);
                    }
                });
                if !d.audible {
                    hint(ui, "Add notes to audition this pattern.");
                }
                ui.horizontal(|ui| {
                    let button = primary(ui, "Apply", MINT);
                    self.mark("touch-apply", button.rect);
                    if button.has_focus() {
                        self.mark("touch-focus", button.rect);
                    }
                    apply = button.clicked();
                    let cancel = ui.button("Cancel");
                    self.mark("touch-cancel", cancel.rect);
                    close = cancel.clicked();
                    let reset = ui.add_enabled(!d.value.empty(), egui::Button::new("Reset all"));
                    self.mark("touch-reset", reset.rect);
                    let tip = "Follow all inherited settings. Choose Apply to keep this change.";
                    if reset.on_hover_text(tip).clicked() {
                        d.value = Playing::default();
                    }
                });
            });
        if apply || close {
            self.stop(false);
            if apply && d.value != d.original {
                if let Some(cmd) = d.command(&self.session.p, d.value) {
                    self.apply(cmd);
                }
            }
            ctx.request_repaint_of(ViewportId::ROOT);
        } else {
            if let Some(block) = hear.and_then(|v| d.solo(&self.session.p, v)) {
                self.preview(block, None);
            }
            self.performance = Some(d);
        }
    }
}
