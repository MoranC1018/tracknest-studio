//! Conventional menus backed by the same action descriptions and enablement
//! rules as Find. A menu opens a tool. Its persistent header owns dragging.
use super::*;
use crate::automation::Parameter;
use egui::Button;

const MENUS: [&str; 9] = [
    "File", "Edit", "Create", "Arrange", "Audio", "Mixer", "Export", "Window", "Help",
];

impl Task {
    fn menu(self) -> &'static str {
        match self {
            New | Open | MidiSession | Import | MidiBlocks | RestoreMedia | QuickSave | SaveAs => {
                "File"
            }
            FindCommand | History(_) | SelectAll | DeleteClips | Linked | Deep | Group | Split
            | Edge(_) | Bounce => "Edit",
            Vocal | Pattern | Beat | LoadInstrument | Edit | Extract | Comp | Drafts | Punch
            | Wired => "Create",
            Timeline | AddTrack | Place | LoopSelection | Start | SongTempo | OpeningBars
            | Ranges | Repeat | Back | TogglePlay | Volume | PanLane | DelayLane => "Arrange",
            Equipment | Wave(_) | Monitor => "Audio",
            Route | AddBus | Faders | Effects | Chorus | StripDetails => "Mixer",
            Export | Deliver(_) => "Export",
            ToolPanel(_) | FloatPanel | SaveLayout | OpenLayout | ResetLayout => "Window",
            Guide(_) => "Help",
        }
    }
    fn checked(self, s: &Studio) -> bool {
        match self {
            ToolPanel(p) => s.page == p || s.workspace.out(p),
            Repeat => s.view.cycle.repeat,
            TogglePlay => s.active(),
            Effects => {
                s.page == Page::Mixer
                    && s.inspector == effects_ui::Inspector::Shared
                    && !s.routing.open
            }
            Chorus => {
                s.page == Page::Mixer
                    && matches!(s.inspector, effects_ui::Inspector::Chorus(_))
                    && !s.routing.open
            }
            StripDetails => s.page == Page::Mixer && s.advanced && !s.routing.open,
            Route => s.page == Page::Mixer && s.routing.open,
            Deliver(mode) => s.page == Page::Export && s.render_mode == mode,
            Volume | PanLane | DelayLane if s.page == Page::Arrange && s.view.volume => {
                matches!(
                    (self, s.view.parameter),
                    (Volume, Parameter::Volume)
                        | (PanLane, Parameter::Pan)
                        | (DelayLane, Parameter::Delay)
                )
            }
            _ => false,
        }
    }
    fn entry(self) -> &'static Entry {
        ITEMS
            .iter()
            .find(|e| e.task == self)
            .expect("every menu action belongs to the command catalog")
    }
}

impl Studio {
    pub(in crate::studio) fn menu_bar(&mut self, ui: &mut Ui) {
        // The egui menu bar keeps its own state outside Memory's popup list.
        // Claim keys until dismissal so Escape and Delete cannot reach a clip below.
        self.menu_open = false;
        egui::menu::bar(ui, |ui| {
            // One Tab stop for the entire bar. F10 returns to File and
            // arrows move the active stop without crossing every menu.
            let state = ui.id().with("keyboard-nav");
            let (mut active, had_focus) = ui
                .data(|d| d.get_temp::<(usize, bool)>(state))
                .unwrap_or_default();
            let mut focus =
                ui.is_enabled() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F10));
            if focus {
                active = 0;
            } else if had_focus && ui.is_enabled() {
                for (key, offset) in [(Key::ArrowLeft, MENUS.len() - 1), (Key::ArrowRight, 1)] {
                    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                        active = (active + offset) % MENUS.len();
                        focus = true;
                    }
                }
            }
            let mut focused = false;
            for (n, group) in MENUS.into_iter().enumerate() {
                let mut sense = egui::Sense::click();
                if n != active {
                    sense.remove(egui::Sense::focusable_noninteractive());
                }
                let menu =
                    egui::menu::menu_custom_button(ui, Button::new(group).sense(sense), |ui| {
                        self.menu_contents(ui, group)
                    });
                if n == active && focus {
                    menu.response.request_focus();
                }
                if menu.response.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            menu.response.id,
                            egui::EventFilter {
                                horizontal_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                    focused = true;
                    self.mark(format!("menu-focus-{group}"), menu.response.rect);
                }
                self.mark(format!("menu-{group}"), menu.response.rect);
                if group == "File" {
                    self.mark("file-menu", menu.response.rect);
                }
            }
            ui.data_mut(|d| d.insert_temp(state, (active, focused)));
        });
    }
    fn menu_contents(&mut self, ui: &mut Ui, group: &str) {
        self.menu_open = true;
        ui.set_min_width(248.);
        ui.spacing_mut().item_spacing.y = 2.;
        if group == "File" {
            for task in [
                New,
                Open,
                MidiSession,
                Import,
                MidiBlocks,
                RestoreMedia,
                QuickSave,
                SaveAs,
                Export,
                FindCommand,
            ] {
                if matches!(task, Import | QuickSave | Export) {
                    ui.separator();
                }
                self.menu_action(ui, task.entry(), None);
            }
            ui.separator();
            hint(ui, "Session name");
            let mut name = self.session.p.name.clone();
            if ui.text_edit_singleline(&mut name).changed() {
                self.apply(Command::Name(name));
            }
            return;
        }
        let home = match group {
            "Arrange" => Some(Page::Arrange),
            "Create" => Some(Page::Create),
            "Mixer" => Some(Page::Mixer),
            "Export" => Some(Page::Export),
            _ => None,
        };
        if let Some(page) = home {
            self.menu_action(ui, ToolPanel(page).entry(), Some("Open as Panel"));
            ui.separator();
        }
        if group == "Edit" {
            for task in [
                History(false),
                History(true),
                SelectAll,
                DeleteClips,
                FindCommand,
            ] {
                self.menu_action(ui, task.entry(), None);
            }
            ui.separator();
        }
        for entry in ITEMS.iter().filter(|e| e.task.menu() == group) {
            if group == "Edit"
                && matches!(
                    entry.task,
                    History(_) | FindCommand | SelectAll | DeleteClips
                )
            {
                continue;
            }
            if matches!(
                entry.task,
                Edge(edge_ui::Part::Left)
                    | Equipment
                    | Volume
                    | LoadInstrument
                    | Effects
                    | FloatPanel
                    | TogglePlay
            ) {
                ui.separator();
            }
            self.menu_action(ui, entry, None);
        }
    }
    fn menu_action(&mut self, ui: &mut Ui, e: &Entry, title: Option<&str>) {
        let why = self.blocked(e.task);
        let b = Button::new(title.unwrap_or(e.name))
            .shortcut_text(e.shortcut)
            .selected(e.task.checked(self));
        let item = ui.add_enabled(why.is_none(), b);
        self.mark(format!("menu-item-{}", e.key), item.rect);
        if item.has_focus() {
            self.mark(format!("item-focus-{}", e.key), item.rect);
        }
        if why.is_some() {
            self.mark(format!("unavailable-{}", e.key), item.rect);
        }
        match e.task {
            MidiSession => self.mark("midi-session", item.rect),
            MidiBlocks => self.mark("midi-blocks", item.rect),
            FindCommand => self.mark("file-find", item.rect),
            _ => {}
        }
        if item
            .on_disabled_hover_text(why.unwrap_or_default())
            .on_hover_text(e.help)
            .clicked()
        {
            self.menu_open = false;
            ui.close_menu();
            self.use_task(e.task, false, ui.ctx());
        }
    }
    pub(in crate::studio) fn key_command(
        &mut self,
        ctx: &Context,
        key: Key,
        mods: Modifiers,
    ) -> bool {
        // Shift+Ctrl+Z and Ctrl+Y are equivalent on Windows.
        let task = if mods.command && mods.shift && !mods.alt && key == Key::Z {
            History(true)
        } else {
            let label = match key {
                Key::OpenBracket | Key::OpenCurlyBracket => "[",
                Key::CloseBracket | Key::CloseCurlyBracket => "]",
                Key::ArrowLeft => "Left",
                _ => key.name(),
            };
            let chord = format!(
                "{}{}{}{}",
                if mods.command { "Ctrl+" } else { "" },
                if mods.alt { "Alt+" } else { "" },
                if mods.shift { "Shift+" } else { "" },
                label
            );
            let Some(entry) = ITEMS
                .iter()
                .find(|e| !e.shortcut.is_empty() && e.shortcut == chord)
            else {
                return false;
            };
            entry.task
        };
        if self.page != Page::Arrange
            && matches!(
                task,
                SelectAll
                    | DeleteClips
                    | LoopSelection
                    | Linked
                    | Deep
                    | Group
                    | Edge(_)
                    | Edit
                    | Repeat
                    | Start
            )
        {
            return false;
        }
        if let Some(why) = self.blocked(task) {
            self.warn(why);
            return true;
        }
        self.use_task(task, false, ctx);
        true
    }
}
