//! Offline reader for the same version-controlled instructions bundled with the app.
//! No OS shell, network request or external Markdown renderer is needed.
use super::ui::*;
use super::*;
use egui::{Context, RichText, ScrollArea, TextEdit, Vec2};
use std::sync::OnceLock;

#[derive(Default)]
pub(super) struct GuideState {
    filter: String,
    topic: usize,
    last: Option<usize>,
}
struct Topic {
    title: &'static str,
    key: String,
    text: String,
    keywords: String,
}
fn slug(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ' ')
        .map(|c| {
            if c == ' ' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}
fn topics() -> &'static [Topic] {
    static CONTENT: OnceLock<Vec<Topic>> = OnceLock::new();
    CONTENT.get_or_init(|| {
        let mut v = Vec::<Topic>::new();
        for line in include_str!("../../docs/Guide.md").lines() {
            if let Some(title) = line
                .strip_prefix("## ")
                .or_else(|| line.strip_prefix("### "))
            {
                v.push(Topic {
                    title,
                    key: slug(title),
                    text: String::new(),
                    keywords: title.to_lowercase(),
                });
            } else if let Some(item) = v.last_mut() {
                if line.starts_with("| ---") {
                    continue;
                }
                let line = line
                    .trim_matches('|')
                    .trim()
                    .replace("**", "")
                    .replace('→', ">")
                    .replace('↔', "linked")
                    .replace('`', "")
                    .replace(" | ", "   ·   ");
                item.text.push_str(&line);
                item.text.push('\n');
            }
        }
        v
    })
}
#[test]
fn menu_paths_use_printable_separators_in_the_bundled_font() {
    for topic in topics() {
        assert!(!topic.text.contains(['→', '↔']), "{}", topic.title);
    }
}
impl Studio {
    pub(super) fn open_guide(&mut self, ctx: &Context, shortcuts: bool) {
        let topic = if shortcuts {
            topics()
                .iter()
                .position(|t| t.key == "shortcuts")
                .unwrap_or(0)
        } else {
            0
        };
        ctx.memory_mut(|m| {
            m.close_popup();
            m.stop_text_input();
        });
        self.guide = Some(GuideState {
            topic,
            ..Default::default()
        });
    }
    pub(super) fn guide_panel(&mut self, ctx: &Context) {
        let Some(mut g) = self.guide.take() else {
            return;
        };
        let all = topics();
        let mut close = false;
        let dialog = egui::Modal::new(egui::Id::new("tracknest-guide")).show(ctx, |ui| {
            let size = ctx.screen_rect().size();
            ui.set_width((size.x - 80.).clamp(420., 1024.));
            ui.horizontal(|ui| {
                ui.heading("Feature guide");
                ui.label(RichText::new("F1").color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let back = ui.button("Close    Esc");
                    self.mark("guide-close", back.rect);
                    close = back.clicked();
                });
            });
            ui.separator();
            let h = (size.y - 166.).clamp(220., 640.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((size.x * 0.295).clamp(180., 310.));
                    let field = ui.add(
                        TextEdit::singleline(&mut g.filter)
                            .hint_text("Filter topics or controls")
                            .desired_width(f32::INFINITY),
                    );
                    self.mark("guide-search", field.rect);
                    let q = g.filter.trim().to_lowercase();
                    ScrollArea::vertical()
                        .id_salt("guide-contents")
                        .max_height(h - 38.)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut any = false;
                            for (i, item) in all.iter().enumerate() {
                                if !q.is_empty()
                                    && !item.keywords.contains(&q)
                                    && !item.text.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let b = ui.selectable_label(i == g.topic, item.title);
                                self.mark(format!("topic-{}", item.key), b.rect);
                                if i == g.topic {
                                    self.mark(format!("topic-selected-{}", item.key), b.rect);
                                }
                                if b.clicked() {
                                    g.topic = i;
                                }
                                any = true;
                            }
                            if !any {
                                hint(ui, "No matching topics. Try a shorter word.")
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let t = &all[g.topic];
                    ui.label(RichText::new(t.title).size(18.).strong().color(MINT));
                    let mut area = ScrollArea::vertical()
                        .id_salt("guide-content")
                        .max_height(h - 38.)
                        .auto_shrink([false, false]);
                    if g.last != Some(g.topic) {
                        area = area.scroll_offset(Vec2::ZERO);
                    }
                    g.last = Some(g.topic);
                    area.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 9.;
                        for line in t.text.lines().filter(|l| !l.is_empty()) {
                            ui.label(line);
                        }
                    });
                });
            });
        });
        if !(close || dialog.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.guide = Some(g);
        }
    }
}
