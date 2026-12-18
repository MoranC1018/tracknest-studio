//! A small, explicit set of user actions. Finding an action grants no API
//! capability. Commands use the same controller and checks as the page buttons.
use super::channel_ui::Tool;
use super::ui::*;
use super::*;
use egui::{vec2, Align, Align2, Context, FontId, Key, Modifiers, RichText, Sense, Stroke, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Vocal,
    Pattern,
    Beat,
    Import,
    MidiBlocks,
    Wired,
    Punch,
    Extract,
    Comp,
    Drafts,
    AddTrack,
    SongTempo,
    OpeningBars,
    Timeline,
    Ranges,
    LoopSelection,
    Edit,
    Place,
    Linked,
    Deep,
    Group,
    Back,
    Split,
    Edge(edge_ui::Part),
    Bounce,
    Wave(Tool),
    Faders,
    Monitor,
    Equipment,
    AddBus,
    Route,
    Volume,
    PanLane,
    DelayLane,
    History(bool),
    Start,
    Export,
    Deliver(ExportKind),
    Open,
    SaveAs,
    New,
    MidiSession,
    RestoreMedia,
    QuickSave,
    FindCommand,
    SelectAll,
    DeleteClips,
    TogglePlay,
    Repeat,
    LoadInstrument,
    Effects,
    Chorus,
    StripDetails,
    ToolPanel(Page),
    FloatPanel,
    SaveLayout,
    OpenLayout,
    ResetLayout,
    Guide(bool),
}

struct Entry {
    task: Task,
    key: &'static str,
    section: &'static str,
    name: &'static str,
    help: &'static str,
    aliases: &'static str,
    shortcut: &'static str,
}

use Task::*;

#[path = "find_catalog.rs"]
mod catalog;
use catalog::ITEMS;
#[path = "find_menu.rs"]
mod menu;

// Build case-folded strings once per app process. Screen redraws examine only
// a small catalog. Never scan source audio or project filenames to search.
struct Words {
    name: String,
    other: String,
    shortcut: String,
}

fn vocabulary() -> &'static [Words] {
    static WORDS: std::sync::OnceLock<Vec<Words>> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        ITEMS
            .iter()
            .map(|e| Words {
                name: e.name.to_ascii_lowercase(),
                other: format!("{} {}", e.section.to_ascii_lowercase(), e.aliases),
                shortcut: e.shortcut.to_ascii_lowercase(),
            })
            .collect()
    })
}

impl Words {
    fn score(&self, text: &str, terms: &[&str]) -> Option<u16> {
        if text.is_empty() || text == self.name || text == self.shortcut {
            return Some(0);
        }
        if self.name.starts_with(text) {
            return Some(1);
        }
        let mut cost = 2u16;
        for word in terms {
            let n = if self.name.split_whitespace().any(|s| s == *word) {
                0
            } else if self.name.contains(word) {
                1
            } else if self.other.split_whitespace().any(|s| s == *word) {
                2
            } else if self.other.contains(word) || self.shortcut.contains(word) {
                3
            } else {
                return None;
            };
            cost = cost.saturating_add(n);
        }
        Some(cost)
    }
}

#[derive(Clone, Copy)]
struct Hit {
    entry: &'static Entry,
    reason: Option<&'static str>,
}

impl Studio {
    fn blocked(&self, task: Task) -> Option<&'static str> {
        let p = &self.session.p;
        let placed = self.page == Page::Arrange && self.selected().len() == 1;
        let block = p.blocks.get(&self.focus);
        let group = block.is_some_and(|b| matches!(b.kind, Kind::Group { .. }));
        let at_song = self.scope() == 0;
        match task {
            FloatPanel if !self.workspace.can_float() => {
                Some("Keep one tab in the main window. Dock another panel first.")
            }
            RestoreMedia if p.offline_count() == 0 => Some("All source audio is available."),
            SelectAll
                if self.page != Page::Arrange
                    || p.tracks_in(self.scope())
                        .is_none_or(|ts| ts.iter().all(|t| t.clips.is_empty())) =>
            {
                Some("Open Arrange and place a block first.")
            }
            DeleteClips if self.page != Page::Arrange || self.selected().is_empty() => {
                Some("Select one or more placements in Arrange.")
            }
            Equipment if self.active() => Some("Stop playback before choosing devices."),
            Wired if self.active() => Some("Stop playback before checking input timing."),
            OpeningBars if p.tracks.iter().all(|t| t.clips.is_empty()) => {
                Some("Place a block in the song first.")
            }
            Wired | Route | AddBus | Punch | Comp | Drafts | SongTempo | OpeningBars
                if !at_song =>
            {
                Some("Go back to the song first.")
            }
            AddBus if p.buses().len() >= crate::bus::MAX_BUSES => {
                Some("The song already has the maximum number of buses.")
            }
            Chorus if self.chorus_target().is_none() => Some("Add a track or bus first."),
            Volume | PanLane | DelayLane
                if p.tracks_in(self.scope()).is_none_or(|t| t.is_empty()) =>
            {
                Some("First add a track to this arrangement.")
            }
            Back if at_song => Some("Open a group to move between levels."),
            Edit | Place if block.is_none() => Some("First choose a block or pattern in Blocks."),
            Edit | Place if self.focus == self.scope() => {
                Some("Choose a block outside the open group.")
            }
            Linked | Deep | Split | Bounce if !placed => Some("Select one placement in Arrange."),
            Group | LoopSelection if self.page != Page::Arrange || self.selected().is_empty() => {
                Some("Select one or more placements in Arrange.")
            }
            Edge(part) => self.edge_at_playhead(part).err(),
            Split => {
                let c = p.clip(self.selected()[0])?;
                let (start, end) = self.view.ticks(p, c);
                if matches!(p.blocks[&c.block].kind, Kind::Group { .. }) {
                    Some("Open the group to split one of its parts.")
                } else if self.view.cursor <= start || self.view.cursor >= end {
                    Some("Place the playhead inside the selected clip.")
                } else {
                    None
                }
            }
            Drafts if p.comp_drafts().is_empty() => Some("Use Keep draft in Comp takes first."),
            Comp if self.page != Page::Arrange
                || self.selected().is_empty()
                || !self
                    .selected()
                    .iter()
                    .all(|id| p.clip(*id).is_some_and(|c| p.blocks[&c.block].is_audio())) =>
            {
                Some("Select overlapping audio takes in Arrange.")
            }
            Wave(_) | Extract => {
                let Some(Kind::Audio {
                    source, channels, ..
                }) = block.map(|b| &b.kind)
                else {
                    return Some(if group {
                        "Open the group and select a recording."
                    } else {
                        "Select a recording in Blocks or on the timeline."
                    });
                };
                let asset = &p.media[source];
                if matches!(asset.data, Content::Offline) {
                    Some("Use File > Restore source to reconnect this recording.")
                } else if task == Wave(Tool::Mix)
                    && (asset.channels != 2 || channels.layout.input().is_some())
                {
                    Some("Choose a stereo recording with both inputs.")
                } else {
                    None
                }
            }
            Deliver(ExportKind::Audio(Output::TrackFeeds)) if p.buses().is_empty() => {
                Some("First add a bus or choose aligned stems instead.")
            }
            History(false) if !self.session.can_undo() => Some("No edit to undo."),
            History(true) if !self.session.can_redo() => Some("No edit to redo."),
            _ => None,
        }
    }

    fn suggestions(&self, query: &str) -> Vec<Hit> {
        let text = query.trim().to_ascii_lowercase();
        let mut terms: Vec<_> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if terms.len() > 1 {
            terms.retain(|w| {
                !matches!(
                    *w,
                    "a" | "an"
                        | "the"
                        | "and"
                        | "my"
                        | "to"
                        | "do"
                        | "how"
                        | "i"
                        | "in"
                        | "of"
                        | "from"
                )
            });
        }
        if terms.is_empty() && !text.is_empty() {
            return vec![];
        }
        let selected = self.page == Page::Arrange && !self.selected().is_empty();
        let audio = self
            .session
            .p
            .blocks
            .get(&self.focus)
            .is_some_and(Block::is_audio);
        let mut found = Vec::with_capacity(ITEMS.len());
        for (index, (entry, keys)) in ITEMS.iter().zip(vocabulary()).enumerate() {
            let Some(score) = keys.score(&text, &terms) else {
                continue;
            };
            let reason = self.blocked(entry.task);
            let relevant = match entry.task {
                Linked | Deep | Group | Edit => selected,
                Wave(_) | Extract => audio,
                Route | Faders | AddBus => self.page == Page::Mixer,
                Export | Deliver(_) => self.page == Page::Export,
                Back => self.scope() != 0,
                _ => false,
            };
            // Exact typed requests remain visible even when disabled.
            let priority = if text.is_empty() {
                u8::from(!relevant)
            } else {
                0
            };
            found.push((
                (score, reason.is_some(), priority, index),
                Hit { entry, reason },
            ));
        }
        found.sort_unstable_by_key(|f| f.0);
        found.into_iter().map(|(_, hit)| hit).collect()
    }

    pub(super) fn prepare_vocal(&mut self) {
        self.leave_timing();
        self.punch = None;
        self.page = Page::Create;
        self.focus = 0;
        self.grid.gesture = None;
        self.tell("Prepare your input. The microphone stays off until Start recording.");
    }

    pub(super) fn new_track(&mut self) {
        let scope = self.scope();
        let n = self.session.p.tracks_in(scope).unwrap_or_default().len();
        if let Some(id) = self.apply(Command::Track {
            scope,
            name: format!("Track {}", n + 1),
        }) {
            self.page = Page::Arrange;
            self.view.automation_bus = None;
            self.view.track = id;
            self.view.reveal = Some(id);
        }
    }

    fn use_task(&mut self, task: Task, shift: bool, ctx: &Context) {
        if !self.can_find() || self.blocked(task).is_some() {
            return;
        }
        self.last_pick = None;
        match task {
            New => self.request(Intent::New),
            MidiSession => self.request(Intent::Midi),
            RestoreMedia => self.restore(),
            QuickSave => self.save(false, false),
            FindCommand => self.begin_find(ctx),
            SelectAll => {
                self.view.selected = self
                    .session
                    .p
                    .tracks_in(self.scope())
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|t| t.clips.iter().map(|c| c.id))
                    .collect();
            }
            DeleteClips => self.remove_selected(),
            Repeat => self.change_loop(),
            TogglePlay => {
                if self.active() {
                    self.stop(true)
                } else {
                    self.play()
                }
            }
            LoadInstrument => {
                self.page = Page::Create;
                self.pick_instrument()
            }
            Chorus => {
                if let Some(id) = self.chorus_target() {
                    self.select_panel(Page::Mixer);
                    self.routing.open = false;
                    self.inspector = effects_ui::Inspector::Chorus(id);
                    self.routing.reveal = Some(id);
                }
            }
            Effects | StripDetails => {
                self.page = Page::Mixer;
                self.routing.open = false;
                if task == Effects {
                    self.inspector = effects_ui::Inspector::Shared;
                } else {
                    self.advanced = true;
                }
            }
            ToolPanel(page) => self.select_panel(page),
            FloatPanel => self.detach(ctx, self.page, None),
            OpenLayout => self.open_layout(ctx),
            SaveLayout => self.save_layout(),
            ResetLayout => self.reset_workspace(ctx),
            Guide(keys) => self.open_guide(ctx, keys),
            Vocal => self.prepare_vocal(),
            Pattern => self.new_pattern(),
            Beat => self.new_beat(),
            Import => self.pick_audio(),
            MidiBlocks => self.pick_midi_blocks(),
            Wired => self.open_timing(),
            Punch => self.start_punch(None),
            Comp => self.open_comp(),
            Drafts => self.open_drafts(),
            Extract => self.extract(),
            AddTrack => self.new_track(),
            OpeningBars => {
                self.stop(false);
                self.opening = Some(4);
            }
            SongTempo => {
                self.stop(false);
                self.page = Page::Arrange;
                self.focus_tempo = true;
                self.tell("Type the tempo here. Enter applies this point. Esc cancels.");
            }
            Timeline => self.page = Page::Arrange,
            Ranges => self.open_ranges(),
            LoopSelection => self.loop_selected(),
            Edit => self.edit(self.focus),
            Place => self.add_at_cursor(),
            Linked => self.copy_selected(false),
            Deep if shift => self.replace_with_fork(),
            Deep => self.copy_selected(true),
            Group => self.group_selected(),
            Back => self.back(),
            Split => self.split(),
            Edge(part) => self.commit_edge(part),
            Bounce => self.bounce(),
            Wave(tool) => {
                self.edit(self.focus);
                self.select_wave_tool(tool);
            }
            Monitor => self.show_monitor(),
            Equipment => self.choose_equipment(true),
            Faders | Route | AddBus => {
                self.page = Page::Mixer;
                self.routing.open = task != Faders;
                if task == AddBus {
                    self.add_mixer_bus()
                }
            }
            Volume => self.open_lane(self.lane_id(), crate::automation::Parameter::Volume),
            PanLane => self.open_lane(self.lane_id(), crate::automation::Parameter::Pan),
            DelayLane => self.open_lane(self.lane_id(), crate::automation::Parameter::Delay),
            History(redo) => self.history(redo),
            Start => {
                self.stop(false);
                self.view.cursor = 0;
                self.view.first = 0;
                self.page = Page::Arrange;
            }
            Export => self.page = Page::Export,
            Deliver(mode) => {
                self.page = Page::Export;
                self.choose_delivery(mode);
            }
            Open => self.request(Intent::Open),
            SaveAs => self.save(true, false),
        }
    }
}

/// Exists only while the foreground search field owns navigation.
pub(super) struct Finder {
    query: String,
    found: Vec<Hit>,
    index: usize,
    reveal: bool,
    restore: Option<egui::Id>,
}

impl Studio {
    fn can_find(&self) -> bool {
        !self.busy()
            && !self.recording()
            && self.intent.is_none()
            && self.opening.is_none()
            && !self.closing
            && self.comp.is_none()
            && self.drafts.is_none()
            && self.equipment.is_none()
            && self.drag.is_none()
            && self.grid.gesture.is_none()
    }
    pub(super) fn begin_find(&mut self, ctx: &Context) {
        if self.finder.is_some() || !self.can_find() {
            return;
        }
        let restore = ctx.memory_mut(|m| {
            m.close_popup();
            let previous = m.focused();
            m.stop_text_input();
            previous
        });
        self.finder = Some(Finder {
            query: String::new(),
            found: self.suggestions(""),
            index: 0,
            reveal: true,
            restore,
        });
    }

    pub(super) fn finder_panel(&mut self, ctx: &Context) {
        let Some(mut f) = self.finder.take() else {
            return;
        };
        if !self.can_find() {
            return;
        }
        let input = egui::Id::new("find-query");
        let mut close = false;
        let mut choose = None;
        // Consume these before TextEdit treats Enter as losing focus, and
        // before handling any task. The same event must never reach the song.
        let (previous, next, accept, cancel) = ctx.input_mut(|i| {
            let old = i.consume_key(Modifiers::SHIFT, Key::Tab)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp);
            let new = i.consume_key(Modifiers::NONE, Key::Tab)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown);
            // The frame can end after Shift is released. Preserve the Enter
            // event's modifier so a replacement cannot become a second voice.
            let shift_enter = i.consume_key(Modifiers::SHIFT, Key::Enter);
            let enter = i.consume_key(Modifiers::NONE, Key::Enter);
            let accept = (shift_enter || enter).then_some(shift_enter);
            let cancel = i.consume_key(Modifiers::NONE, Key::Escape);
            (old, new, accept, cancel)
        });
        let visible_rows = ((ctx.screen_rect().height() - 220.) / 54.)
            .floor()
            .clamp(2., 8.);
        // Keep the search field stationary as results shrink or grow.
        let top = ((ctx.screen_rect().height() - visible_rows * 54. - 164.) / 2.).max(10.);
        let id = egui::Id::new("command-finder");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0., top)))
            .frame(card().inner_margin(16))
            .backdrop_color(egui::Color32::from_black_alpha(148))
            .show(ctx, |ui| {
                let w = (ctx.screen_rect().width() - 76.).clamp(310., 612.);
                ui.set_width(w);
                ui.horizontal(|ui| {
                    ui.heading("Find a command");
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let x = ui.button("Close");
                        self.mark("find-close", x.rect);
                        close |= x.clicked();
                        hint(ui, "Esc");
                    });
                });
                ui.add_space(5.);
                ctx.memory_mut(|m| m.request_focus(input));
                let field = ui.add_sized(
                    [w, 34.],
                    egui::TextEdit::singleline(&mut f.query)
                        .id(input)
                        .vertical_align(Align::Center)
                        .char_limit(100)
                        .font(egui::TextStyle::Button)
                        .hint_text("Try vocal, copy, noise or stems"),
                );
                self.mark("find-input", field.rect);
                if field.has_focus() {
                    self.mark("find-focused", field.rect);
                }
                if field.changed() {
                    f.found = self.suggestions(&f.query);
                    f.index = 0;
                    f.reveal = true;
                }
                let count = f.found.len();
                if count > 0 && (previous || next) {
                    f.index = if previous {
                        (f.index + count - 1) % count
                    } else {
                        (f.index + 1) % count
                    };
                    f.reveal = true;
                }
                if let Some(shift) = accept {
                    choose = f.found.get(f.index).map(|&hit| (hit, shift));
                }
                ui.add_space(5.);
                let h = visible_rows.min(if count == 0 { 2. } else { count as f32 }) * 54. - 3.;
                egui::ScrollArea::vertical()
                    .id_salt("command-choices")
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        if count == 0 {
                            ui.add_space(22.);
                            ui.vertical_centered(|ui| {
                                let l = ui.label(RichText::new("No matching commands").size(16.));
                                self.mark("find-empty", l.rect);
                                hint(ui, "Try one word, like “voice”, “pattern” or “mix”.");
                            });
                        }
                        for (n, hit) in f.found.iter().enumerate() {
                            let selected = n == f.index;
                            if self.choice_row(ui, *hit, selected, f.reveal) {
                                f.index = n;
                                choose = Some((*hit, ui.input(|i| i.modifiers.shift)));
                            }
                        }
                    });
                f.reveal = false;
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MINT, plural(count, "result"));
                    ui.separator();
                    hint(
                        ui,
                        "Up, Down or Tab to move     Enter to choose     Esc to return",
                    );
                });
            });
        self.mark("find-panel", modal.response.rect);
        close |= cancel || modal.backdrop_response.clicked();
        if close || choose.is_some_and(|(hit, _)| hit.reason.is_none()) {
            ctx.memory_mut(|m| {
                m.surrender_focus(input);
                if close {
                    if let Some(id) = f.restore {
                        m.request_focus(id)
                    }
                }
            });
            if !close {
                if let Some((hit, shift)) = choose {
                    self.use_task(hit.entry.task, shift, ctx);
                }
            }
            ctx.request_repaint();
        } else {
            ctx.memory_mut(|m| m.request_focus(input));
            self.finder = Some(f);
        }
    }

    fn choice_row(&mut self, ui: &mut Ui, hit: Hit, selected: bool, reveal: bool) -> bool {
        let entry = hit.entry;
        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 51.), Sense::click());
        if selected && reveal {
            row.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
        }
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let enabled = hit.reason.is_none();
        let focus = if enabled { MINT } else { GOLD };
        let bg = if selected {
            if enabled {
                egui::Color32::from_rgb(28, 57, 56)
            } else {
                egui::Color32::from_rgb(56, 46, 36)
            }
        } else if row.hovered() {
            TILE
        } else {
            ROW
        };
        let pen = if selected {
            Stroke::new(1_f32, focus)
        } else {
            Stroke::NONE
        };
        let painter = ui.painter_at(rect);
        painter.rect(rect, 6., bg, pen, egui::StrokeKind::Inside);
        let at = rect.min + vec2(11., 7.);
        let title = if selected {
            focus
        } else if enabled {
            TEXT
        } else {
            MUTED
        };
        let info = hit.reason.unwrap_or(entry.help);
        painter.text(
            at,
            Align2::LEFT_TOP,
            entry.name,
            FontId::proportional(15.),
            title,
        );
        let right = rect.right_top() + vec2(-12., 8.);
        let applicable = match entry.task {
            Edit => {
                self.page == Page::Arrange
                    && !self.view.volume
                    && self.selected().len() == 1
                    && self
                        .session
                        .p
                        .clip(self.selected()[0])
                        .is_some_and(|c| c.block == self.focus)
            }
            Linked | Deep | Group | LoopSelection | Volume | PanLane | DelayLane | Start => {
                self.page == Page::Arrange
            }
            _ => true,
        };
        let suffix = if !applicable || entry.shortcut.is_empty() {
            entry.section.to_string()
        } else {
            format!("{}    {}", entry.section, entry.shortcut)
        };
        painter.text(
            right,
            Align2::RIGHT_TOP,
            suffix,
            FontId::proportional(12.5),
            if selected { title } else { MUTED },
        );
        painter.text(
            at + vec2(0., 21.),
            Align2::LEFT_TOP,
            info,
            FontId::proportional(13.),
            if enabled { MUTED } else { GOLD },
        );
        row.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                enabled,
                format!("{}. {}", entry.name, info),
            )
        });
        if self.silent {
            self.mark(
                format!(
                    "find-{}{}",
                    if enabled { "" } else { "blocked-" },
                    entry.key
                ),
                rect,
            );
            if selected {
                self.mark(format!("find-highlight-{}", entry.key), rect);
            }
        }
        row.on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::NotAllowed
        })
        .clicked()
            && enabled
    }
}

#[cfg(test)]
mod catalog_checks {
    use super::*;
    #[test]
    fn the_feature_wiki_lists_the_actual_labels_and_key_bindings() {
        let wiki = include_str!("../../docs/Features.md");
        for e in ITEMS {
            let prefix = format!("| [{}](Guide.md#", e.name);
            let row = wiki
                .lines()
                .find(|l| l.starts_with(&prefix))
                .unwrap_or_else(|| panic!("Missing help for {}", e.name));
            if !e.shortcut.is_empty() {
                assert!(
                    row.contains(&format!("`{}`", e.shortcut)),
                    "Check shortcut for {}",
                    e.name
                );
            }
        }
    }
    #[test]
    fn every_visible_task_has_a_unique_key_and_can_be_found_by_its_full_name() {
        let app = Studio::silent();
        let mut keys = BTreeSet::new();
        for (n, entry) in ITEMS.iter().enumerate() {
            assert!(keys.insert(entry.key), "duplicate action {}", entry.key);
            assert!(
                entry.aliases.is_ascii() && entry.aliases == entry.aliases.to_ascii_lowercase()
            );
            assert_eq!(app.suggestions(entry.name)[0].entry.task, entry.task);
            assert!(!ITEMS[..n].iter().any(|e| e.task == entry.task));
        }
    }
}
