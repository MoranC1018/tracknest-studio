//! Offline reader for the same version-controlled instructions bundled with the app.
//! No OS shell, network request or external Markdown renderer is needed.
use super::ui::*;
use super::*;
use egui::{Context, RichText, ScrollArea, TextEdit, Vec2};
use std::sync::OnceLock;

#[derive(Default)]
pub(super) struct GuideState {
    filter: String,
    index: bool,
    last_query: String,
    topic: usize,
    last: Option<usize>,
}
struct Feature {
    group: &'static str,
    label: &'static str,
    shortcut: &'static str,
    example: &'static str,
    topic: usize,
    keywords: String,
}

/// The Markdown table is the source for the offline index too. Resolve the
/// links once at startup of Help. A malformed row is caught in the gate.
fn features() -> &'static [Feature] {
    static INDEX: OnceLock<Vec<Feature>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut group = "";
        let mut index = Vec::new();
        for line in include_str!("../../docs/Features.md").lines() {
            if let Some(name) = line.strip_prefix("## ") {
                group = name;
                continue;
            }
            let Some((label, tail)) = line
                .strip_prefix("| [")
                .and_then(|r| r.split_once("](Guide.md#"))
            else {
                continue;
            };
            let Some((key, tail)) = tail.split_once(") | ") else {
                continue;
            };
            let Some((shortcut, example)) = tail.trim_end_matches(" |").split_once(" | ") else {
                continue;
            };
            let Some(topic) = topics().iter().position(|t| t.key == key) else {
                continue;
            };
            index.push(Feature {
                group,
                label,
                shortcut: shortcut.trim_matches('`'),
                example,
                topic,
                keywords: format!("{group} {label} {shortcut} {example}").to_lowercase(),
            });
        }
        index
    })
}
#[test]
fn every_index_entry_opens_a_local_guide_section() {
    let entries = features();
    assert!(!entries.is_empty());
    assert_eq!(
        entries.len(),
        include_str!("../../docs/Features.md")
            .lines()
            .filter(|l| l.starts_with("| ["))
            .count()
    );
    for f in entries {
        assert!(
            !f.group.is_empty()
                && !f.label.is_empty()
                && !f.example.is_empty()
                && !topics()[f.topic].text.trim().is_empty(),
            "{}",
            f.label
        );
    }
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
            index: !shortcuts,
            ..Default::default()
        });
    }
    fn feature_index(&mut self, ui: &mut egui::Ui, g: &mut GuideState, h: f32) {
        ui.label(
            RichText::new("Feature index")
                .size(18.)
                .strong()
                .color(MINT),
        );
        let q = g.filter.trim().to_lowercase();
        let exact = features().iter().any(|f| f.label.to_lowercase() == q);
        let mut area = ScrollArea::vertical()
            .id_salt("guide-index")
            .max_height(h - 38.)
            .auto_shrink([false, false]);
        if g.last.is_some() || g.last_query != q {
            area = area.scroll_offset(Vec2::ZERO);
        }
        g.last = None;
        area.show(ui, |ui| {
            let mut last = "";
            for f in features().iter().filter(|f| {
                if exact {
                    f.label.to_lowercase() == q
                } else {
                    f.keywords.contains(&q)
                }
            }) {
                if f.group != last {
                    ui.add_space(6.);
                    ui.strong(f.group);
                    ui.separator();
                    last = f.group;
                }
                ui.horizontal_wrapped(|ui| {
                    let pick = ui.link(RichText::new(f.label).color(MINT).underline());
                    self.mark(format!("feature-{}", f.label), pick.rect);
                    if pick.on_hover_text(topics()[f.topic].title).clicked() {
                        g.index = false;
                        g.topic = f.topic;
                        g.filter.clear();
                    }
                    if f.shortcut != "—" {
                        ui.monospace(f.shortcut);
                    }
                    ui.label(f.example);
                });
            }
            if last.is_empty() {
                hint(
                    ui,
                    "No matching controls. Select a topic or try a shorter word.",
                );
            }
        });
        g.last_query = q;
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
                    if field.changed() {
                        g.index = true;
                    }
                    let index = ui.selectable_label(g.index, "Feature index");
                    self.mark("guide-index", index.rect);
                    if index.clicked() {
                        g.index = true;
                        g.filter.clear();
                    }
                    let q = g.filter.trim().to_lowercase();
                    ScrollArea::vertical()
                        .id_salt("guide-contents")
                        .max_height(h - 65.)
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
                                let b = ui.selectable_label(!g.index && i == g.topic, item.title);
                                self.mark(format!("topic-{}", item.key), b.rect);
                                if !g.index && i == g.topic {
                                    self.mark(format!("topic-selected-{}", item.key), b.rect);
                                }
                                if b.clicked() {
                                    g.topic = i;
                                    g.index = false;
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
                    if g.index {
                        self.feature_index(ui, &mut g, h);
                        return;
                    }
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
