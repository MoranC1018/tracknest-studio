//! Song-level routing. Each assignment is one ordinary undoable command.
use super::{ui::*, *};
use egui::{vec2, Button, ComboBox, Label, RichText, ScrollArea, Ui};

#[derive(Default)]
pub(super) struct RoutingView {
    pub open: bool,
    pub selected: Id,
    pub reveal: Option<Id>,
    search: String,
}

fn short(name: &str, n: usize) -> String {
    if name.trim().is_empty() {
        return "Unnamed".into();
    }
    let mut chars = name.chars();
    let mut text = chars.by_ref().take(n).collect::<String>();
    if chars.next().is_some() {
        text.push('…')
    }
    text
}
fn bus_label(p: &Project, id: Option<Id>, n: usize) -> String {
    if let Some((i, b)) = p.buses().iter().enumerate().find(|(_, b)| Some(b.id) == id) {
        format!("{:02} · {}", i + 1, short(&b.name, n))
    } else {
        "Master".into()
    }
}

fn routing_heading(ui: &mut Ui, title: &str) {
    let col = (ui.available_width() - 102. - ui.spacing().item_spacing.x * 2.).max(182.);
    ui.horizontal(|ui| {
        for (w, text) in [
            (col * 0.49, title),
            (col * 0.51, "CURRENT OUTPUT"),
            (94., "ACTION"),
        ] {
            ui.allocate_ui_with_layout(
                vec2(w, 15.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(w);
                    overline(ui, text);
                },
            );
        }
    });
}
impl Studio {
    pub(super) fn inspect_bus(&mut self, id: Id) {
        self.routing.open = true;
        self.routing.selected = id;
        self.routing.search.clear();
    }
    pub(super) fn add_mixer_bus(&mut self) {
        let buses = self.session.p.buses();
        let name = (buses.len() + 1..)
            .map(|n| format!("Bus {n}"))
            .find(|s| !buses.iter().any(|b| b.name == *s))
            .unwrap();
        if let Some(id) = self.apply(Command::Bus {
            name,
            inputs: vec![],
        }) {
            self.inspect_bus(id);
            self.tell("Bus added. Name it and choose which channels feed it.");
        }
    }
    pub(super) fn route_toolbar(&mut self, ui: &mut Ui) {
        let levels = pill(ui, "Levels", !self.routing.open, MINT);
        self.mark("mix-levels", levels.rect);
        if levels.clicked() {
            self.routing.open = false;
        }
        let routing = pill(ui, "Routing", self.routing.open, LILAC);
        self.mark("mix-routing", routing.rect);
        if routing
            .on_hover_text("Choose buses and see the output of every song channel.")
            .clicked()
        {
            self.routing.open = true;
        }
        let available = self.session.p.buses().len() < crate::bus::MAX_BUSES;
        let add = ui.add_enabled(
            available,
            Button::new(RichText::new("+ Bus").strong().color(LILAC)),
        );
        self.mark("add-bus", add.rect);
        if add.has_focus() {
            self.mark("add-bus-focus", add.rect);
        }
        if add
            .on_hover_text(
                "Combine several tracks on one stereo fader. Routing changes stop playback.",
            )
            .clicked()
        {
            self.add_mixer_bus();
        }
    }

    pub(super) fn bus_link(&mut self, ui: &mut Ui, id: Id) {
        let output = self.session.p.output(id);
        let name = bus_label(&self.session.p, output, 11);
        let col = if output.is_some() { LILAC } else { MUTED };
        let line = ui.add_sized(
            [138., 22.],
            Button::new(RichText::new(format!("To  {name}")).size(12.5).color(col)).truncate(),
        );
        self.mark(format!("mix-output-{id}"), line.rect);
        if line
            .on_hover_text(format!(
                "Output to {}. Open Routing.",
                bus_label(&self.session.p, output, 512)
            ))
            .clicked()
        {
            let dest = if self.session.p.bus(id).is_some() {
                id
            } else {
                output.unwrap_or(self.routing.selected)
            };
            self.inspect_bus(dest);
        }
    }
    fn bus_inspector(&mut self, ui: &mut Ui) {
        let selected = self.routing.selected;
        overline(ui, "SELECTED BUS");
        let mut pick = selected;
        let text = bus_label(&self.session.p, Some(selected), 21);
        let combo = ComboBox::from_id_salt("bus-pick")
            .width(ui.available_width())
            .selected_text(RichText::new(text).strong().color(LILAC))
            .show_ui(ui, |ui| {
                for b in self.session.p.buses() {
                    let label = bus_label(&self.session.p, Some(b.id), 26);
                    ui.selectable_value(&mut pick, b.id, label)
                        .on_hover_text(&b.name);
                }
            });
        self.mark("bus-picker", combo.response.rect);
        if pick != selected {
            self.inspect_bus(pick);
            return;
        }
        let Some(b) = self.session.p.bus(selected) else {
            return;
        };
        let mut name = b.name.clone();
        ui.add_space(4.);
        hint(ui, "Name");
        let field = ui.add(
            egui::TextEdit::singleline(&mut name)
                .desired_width(f32::INFINITY)
                .hint_text("Name this bus"),
        );
        self.mark("bus-name", field.rect);
        if field.changed() {
            self.apply(Command::TrackName {
                track: selected,
                name,
            });
        }
        hint(ui, "Output");
        let old = self.session.p.output(selected);
        let mut dest = old;
        let response = ComboBox::from_id_salt("bus-destination")
            .width(ui.available_width())
            .selected_text(bus_label(&self.session.p, old, 20))
            .show_ui(ui, |ui| {
                let master = ui.selectable_value(&mut dest, None, "Master");
                self.mark("bus-out-master", master.rect);
                let choices = self
                    .session
                    .p
                    .buses()
                    .iter()
                    .filter(|b| self.session.p.can_route_to(selected, b.id))
                    .map(|b| (b.id, bus_label(&self.session.p, Some(b.id), 28)))
                    .collect::<Vec<_>>();
                for (id, label) in choices {
                    let b = ui.selectable_value(&mut dest, Some(id), label);
                    self.mark(format!("bus-out-{id}"), b.rect);
                }
            });
        self.mark("bus-output", response.response.rect);
        if old != dest {
            self.apply(Command::Route {
                strip: selected,
                bus: dest,
            });
        }
        ui.separator();
        let count = self.session.p.inputs(selected).count();
        ui.horizontal(|ui| {
            ui.colored_label(LILAC, plural(count, "input"));
            let show = ui.button("Show faders");
            self.mark("bus-reveal", show.rect);
            if show.clicked() {
                self.routing.reveal = Some(selected);
                self.routing.open = false;
            }
        });
        if count == 0 {
            hint(ui, "Use Add next to a channel to send it here.");
        } else {
            hint(
                ui,
                "These channels share a fader, EQ and compressor. Each keeps its own edits.",
            );
        }
        let remove = ui.add_enabled(count == 0, Button::new("Remove bus"));
        self.mark("remove-bus", remove.rect);
        if remove
            .on_disabled_hover_text("Move all inputs to the master or another bus first.")
            .clicked()
            && self.apply(Command::RemoveBus(selected)).is_some()
        {
            self.routing.selected = 0;
            self.routing.search.clear();
            self.tell("Empty bus removed. Undo restores its settings.");
        }
    }

    fn routing_row(&mut self, ui: &mut Ui, id: Id, label: &str, bus: bool, index: usize) {
        let selected = self.routing.selected;
        let current = self.session.p.output(id);
        let attached = current == Some(selected);
        let blocked = !attached && !self.session.p.can_route_to(id, selected);
        let color = if bus { LILAC } else { BLUE };
        let tone = if attached { MINT } else { MUTED };
        let name = if label.trim().is_empty() {
            "Unnamed"
        } else {
            label
        };
        let total = ui.available_width();
        let buffer = ui.spacing().item_spacing.x;
        let width = (total - 102. - buffer * 2.).max(182.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = buffer;
            ui.allocate_ui_with_layout(
                vec2(width * 0.49, 31.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(width * 0.49);
                    if bus {
                        let b = ui.add_sized(
                            [ui.available_width(), 25.],
                            Button::new(
                                RichText::new(format!("Bus {:02}  {name}", index + 1)).color(color),
                            )
                            .truncate(),
                        );
                        self.mark(format!("inspect-bus-{id}"), b.rect);
                        if b.on_hover_text(format!("Inspect {name}")).clicked() {
                            self.inspect_bus(id);
                        }
                    } else {
                        ui.colored_label(color, format!("{:02}", index + 1));
                        ui.add(Label::new(RichText::new(name).strong()).truncate())
                            .on_hover_text(name);
                    }
                },
            );
            let dest = bus_label(&self.session.p, current, 512);
            ui.allocate_ui_with_layout(
                vec2(width * 0.51, 31.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(width * 0.51);
                    let (arrow, _) = ui.allocate_exact_size(vec2(20., 14.), egui::Sense::hover());
                    ui.painter().arrow(
                        arrow.left_center() + vec2(1., 0.),
                        vec2(16., 0.),
                        egui::Stroke::new(1.5_f32, tone),
                    );
                    ui.add(Label::new(RichText::new(&dest).color(tone)).truncate())
                        .on_hover_text(dest);
                },
            );
            let caption = if attached {
                "To master"
            } else if blocked {
                "Loop blocked"
            } else if current.is_some() {
                "Move here"
            } else {
                "+ Add"
            };
            let b = ui.add_enabled(
                !blocked,
                Button::new(RichText::new(caption).color(if attached { TEXT } else { LILAC }))
                    .min_size(vec2(94., 26.)),
            );
            let tip = if blocked {
                "That would create a feedback loop."
            } else if attached {
                "Leave this bus and go directly to the master."
            } else {
                "Change the output of this channel to the selected bus."
            };
            if blocked {
                self.mark(format!("blocked-{id}"), b.rect);
            }
            self.mark(format!("route-to-{id}"), b.rect);
            if b.on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                let next = if attached { None } else { Some(selected) };
                if self
                    .apply(Command::Route {
                        strip: id,
                        bus: next,
                    })
                    .is_some()
                {
                    self.tell(format!(
                        "{} now feeds {}.",
                        short(label, 42),
                        bus_label(&self.session.p, next, 42)
                    ));
                }
            }
        });
    }

    fn routing_inputs(&mut self, ui: &mut Ui) {
        let selected = self.routing.selected;
        let title = bus_label(&self.session.p, Some(selected), 32);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("Inputs to {title}"))
                    .strong()
                    .size(17.),
            );
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.routing.search)
                    .hint_text("Find a channel")
                    .desired_width(142.),
            );
            self.mark("route-search", search.rect);
            if !self.routing.search.is_empty() && ui.small_button("Clear").clicked() {
                self.routing.search.clear();
            }
        });
        hint(
            ui,
            "Add sends a channel here. To master sends it directly to the main mix.",
        );
        ui.separator();
        let filter = self.routing.search.trim().to_lowercase();
        let p = &self.session.p;
        let rows = p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, &t.name, false, i))
            .chain(
                p.buses()
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (b.id, &b.name, true, i)),
            )
            .filter(|(id, name, _, _)| {
                *id != selected && (filter.is_empty() || name.to_lowercase().contains(&filter))
            })
            .map(|(id, name, bus, i)| (id, name.clone(), bus, i))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            if filter.is_empty() {
                hint(ui, "Add a track in Arrange to send it here.");
                if ui.button("Go to Arrange").clicked() {
                    self.page = Page::Arrange;
                }
            } else {
                hint(ui, "No channels match. Clear the search to see them all.");
            }
            return;
        }
        let mut is_bus = false;
        if rows.iter().any(|row| !row.2) {
            routing_heading(ui, "SONG TRACKS");
        }
        for (id, name, bus, index) in rows {
            if bus && !is_bus {
                is_bus = true;
                ui.separator();
                routing_heading(ui, "OTHER BUSES");
            }
            ui.push_id(id, |ui| self.routing_row(ui, id, &name, bus, index));
        }
    }

    pub(super) fn routing_panel(&mut self, ui: &mut Ui) {
        if self.session.p.bus(self.routing.selected).is_none() {
            let Some(first) = self.session.p.buses().first() else {
                card().show(ui,|ui|{
                    ui.heading("Mix channels together");
                    hint(ui,"Send a lead and its harmonies to one bus to balance them with one fader. Each part stays editable.");
                    if primary(ui,"Add a bus",LILAC).clicked(){self.add_mixer_bus();}
                });
                return;
            };
            self.routing.selected = first.id;
        }
        let width = ui.available_width();
        let left = (width * 0.29).clamp(224., 302.);
        let space = ui.spacing().item_spacing.x;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(left, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ScrollArea::vertical().id_salt("bus-info").show(ui, |ui| {
                        card().show(ui, |ui| {
                            ui.set_width(left - 32.);
                            self.bus_inspector(ui);
                        });
                    });
                },
            );
            if self.session.p.bus(self.routing.selected).is_some() {
                ui.vertical(|ui| {
                    ui.set_width(width - left - space);
                    ScrollArea::vertical()
                        .id_salt(("bus-inputs", self.routing.selected))
                        .show(ui, |ui| {
                            card().show(ui, |ui| {
                                ui.set_width((width - left - space - 34.).max(286.));
                                self.routing_inputs(ui);
                            });
                        });
                });
            }
        });
    }
}
