//! Native immediate viewports borrow the same controller on the UI thread.
//! No second session, device, history or background polling loop is created.
use super::{
    ui::*,
    workspace::{self, Layout, Panel},
    *,
};
use egui::{
    pos2, vec2, Button, Context, CursorIcon, Frame, Margin, Response, RichText, Sense, Ui,
    ViewportBuilder, ViewportCommand, ViewportId,
};

#[derive(Default)]
pub(super) struct Workspace {
    pub layout: Layout,
    // Transient interaction and window lifetime state never goes in a song.
    launched: Vec<Page>,
    generation: u64,
    dock_zone: Option<Rect>,
    hover: Option<Page>,
    drop_here: bool,
    last_check: Option<Instant>,
    screens: Vec<Rect>,
}
impl Workspace {
    pub fn out(&self, page: Page) -> bool {
        self.layout.out(page)
    }
    pub fn can_float(&self) -> bool {
        self.layout.floats.len() < workspace::PAGES.len() - 1
    }
    fn id(&self, page: Page) -> ViewportId {
        ViewportId::from_hash_of(("Tracknest panel", self.generation, page.label()))
    }
    fn close(&mut self, page: Page) {
        self.launched.retain(|&p| p != page);
        self.layout.floats.retain(|p| p.page != page);
        self.hover = None;
        self.drop_here = false;
    }
    fn refresh(&mut self, force: bool) {
        if force
            || self
                .last_check
                .is_none_or(|t| t.elapsed() > Duration::from_secs(3))
        {
            self.screens = workspace::displays();
            self.last_check = Some(Instant::now());
        }
    }
}

fn desktop(ctx: &Context, pos: Pos2) -> Pos2 {
    let top = ctx.input(|i| i.viewport().inner_rect.map_or(Pos2::ZERO, |r| r.min));
    ((top.to_vec2() + pos.to_vec2()) * ctx.pixels_per_point()).to_pos2()
}
fn activate(ctx: &Context, id: ViewportId) {
    ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
    ctx.request_repaint_of(id);
}
fn handle_position(ctx: &Context) -> Option<Pos2> {
    ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()))
        .map(|p| desktop(ctx, p))
}
fn safe_corner(requested: Pos2, screens: &[Rect]) -> Pos2 {
    let Some(m) = screens.iter().min_by(|a, b| {
        a.distance_sq_to_pos(requested)
            .total_cmp(&b.distance_sq_to_pos(requested))
    }) else {
        return requested;
    };
    requested.clamp(m.min, (m.max - vec2(330., 120.)).max(m.min))
}

impl Studio {
    pub(in crate::studio) fn detach(&mut self, ctx: &Context, page: Page, pos: Option<Pos2>) {
        if self.workspace.out(page) {
            activate(ctx, self.workspace.id(page));
            return;
        }
        if ctx.embed_viewports() {
            self.warn("Separate panels need the Windows desktop app.");
            return;
        }
        if !self.silent {
            self.workspace.refresh(true);
        }
        let target = pos.unwrap_or_else(|| desktop(ctx, pos2(48., 60.)));
        let point = safe_corner(target, &self.workspace.screens);
        self.workspace.layout.docked = self.page;
        match self.workspace.layout.float(page, point) {
            Ok(()) => {
                self.page = self.workspace.layout.docked;
                self.workspace.hover = None;
                self.tell(format!(
                    "{} is in its own window. Drag its header back onto the tabs to dock.",
                    page.label()
                ));
                ctx.request_repaint();
            }
            Err(e) => self.warn(e),
        }
    }
    pub(in crate::studio) fn reset_workspace(&mut self, ctx: &Context) {
        let generation = self.workspace.generation.wrapping_add(1);
        self.workspace = Workspace {
            generation,
            ..Workspace::default()
        };
        self.select_panel(Page::Arrange);
        self.tell("All panels are back in the main window.");
        ctx.request_repaint();
    }
    pub(in crate::studio) fn save_layout(&mut self) {
        if self.silent {
            return;
        }
        self.workspace.layout.docked = self.page;
        match files::pick_save("Workspace", "tnlayout") {
            Ok(Some(path)) => match self.workspace.layout.save(&path) {
                Ok(()) => self.tell("Saved the panel layout separately from the song."),
                Err(e) => self.warn(e),
            },
            Ok(None) => (),
            Err(e) => self.warn(e),
        }
    }
    pub(in crate::studio) fn open_layout(&mut self, ctx: &Context) {
        if self.silent {
            return;
        }
        if let Some(path) = files::pick_open("Tracknest workspace", &["tnlayout"]) {
            match Layout::load(&path) {
                Ok(mut layout) => {
                    let screens = workspace::displays();
                    let missing = layout.recover(&screens);
                    self.reset_workspace(ctx);
                    self.select_panel(layout.docked);
                    self.workspace.layout = layout;
                    self.workspace.screens = screens;
                    if missing == 0 {
                        self.tell("Panel layout restored.");
                    } else {
                        self.tell(format!(
                            "{} returned to the tabs because a display is unavailable.",
                            plural(missing, "panel")
                        ));
                    }
                }
                Err(e) => self.warn(e),
            }
        }
    }
    // Reconcile page changes from any existing action with window ownership.
    pub(in crate::studio) fn route_page(&mut self, ctx: &Context) {
        if self.workspace.out(self.page) {
            activate(ctx, self.workspace.id(self.page));
            self.page = self.workspace.layout.docked;
        } else {
            self.workspace.layout.docked = self.page;
        }
    }
    pub(in crate::studio) fn tab_drag(&mut self, ui: &mut Ui, page: Page, b: &Response) {
        let ctx = ui.ctx();
        let zone = ui.max_rect().expand2(vec2(0., 8.));
        self.workspace.dock_zone = Some(Rect::from_two_pos(
            desktop(ctx, zone.min),
            desktop(ctx, zone.max),
        ));
        let detached = self.workspace.out(page);
        let mut action = None;
        if !self.recording() && (detached || self.workspace.can_float()) && b.enabled() {
            b.context_menu(|ui| {
                if ui
                    .button(if detached {
                        "Dock panel"
                    } else {
                        "Float panel"
                    })
                    .clicked()
                {
                    action = Some(None);
                    ui.close_menu();
                }
                if !self.silent {
                    self.workspace.refresh(false);
                    if self.workspace.screens.len() > 1 {
                        ui.separator();
                        for (i, screen) in self.workspace.screens.iter().enumerate() {
                            if ui.button(format!("Move to display {}", i + 1)).clicked() {
                                action = Some(Some(screen.min + vec2(54., 56.)));
                                ui.close_menu();
                            }
                        }
                    }
                }
            });
        }
        if let Some(destination) = action {
            if detached {
                if destination.is_none() {
                    self.dock_again(ctx, page);
                    return;
                }
                self.workspace.close(page);
            }
            self.detach(ctx, page, destination);
            return;
        }
        if detached {
            return;
        }
        if b.dragged() || b.drag_stopped() {
            let Some(pos) = handle_position(ctx) else {
                return;
            };
            let away = !self.workspace.dock_zone.is_some_and(|r| r.contains(pos));
            if b.drag_stopped() {
                if away && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.detach(
                        ctx,
                        page,
                        Some(pos - vec2(64., 28.) * ctx.pixels_per_point()),
                    );
                }
            } else {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
                if let Some(pointer) = ctx.pointer_interact_pos() {
                    egui::Area::new(egui::Id::new("float-preview"))
                        .order(egui::Order::Tooltip)
                        .interactable(false)
                        .fixed_pos(pointer + vec2(10., 14.))
                        .show(ctx, |ui| {
                            Frame::popup(ui.style()).show(ui, |ui| {
                                ui.colored_label(
                                    MINT,
                                    if away {
                                        format!("Release to float {}", page.label())
                                    } else {
                                        "Drag away from the tabs to float".into()
                                    },
                                );
                            });
                        });
                }
            }
        }
    }

    fn dock_again(&mut self, ctx: &Context, page: Page) {
        self.workspace.close(page);
        self.workspace.layout.dock(page);
        self.select_panel(page);
        if !self.warning {
            self.tell(format!("{} is docked in the main window.", page.label()));
        }
        activate(ctx, ViewportId::ROOT);
    }
    pub(in crate::studio) fn dock_hint(&self, ui: &mut Ui) {
        if let Some(page) = self.workspace.hover {
            let r = ui.max_rect();
            ui.painter()
                .rect_filled(r, 4., if self.workspace.drop_here { MINT } else { TILE });
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("Drop here to dock {}", page.label()),
                egui::FontId::proportional(16.),
                if self.workspace.drop_here { BASE } else { MINT },
            );
        }
    }
    fn panel_header(&mut self, ui: &mut Ui, page: Page, enabled: bool) {
        let ctx = ui.ctx().clone();
        let name = page.label();
        let drag = ui
            .add_sized(
                [ui.available_width().min(420.), 28.],
                Button::new(
                    RichText::new(format!("{name}     Drag to move or dock"))
                        .strong()
                        .color(MINT),
                )
                .sense(Sense::click_and_drag()),
            )
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(
                "Drag onto the tabs of the main window to dock. Drop elsewhere to move.",
            );
        self.mark(format!("window-{name}"), drag.rect);
        let dock = ui.button("Dock panel");
        self.mark(format!("dock-{name}"), dock.rect);
        if dock.clicked() {
            self.dock_again(&ctx, page);
            return;
        }
        if drag.dragged() || drag.drag_stopped() {
            if let Some(global) = handle_position(&ctx) {
                self.workspace.hover = Some(page);
                let over = self.workspace.dock_zone.is_some_and(|r| r.contains(global));
                self.workspace.drop_here = over;
                ctx.set_cursor_icon(CursorIcon::Grabbing);
                if drag.drag_stopped() {
                    self.workspace.hover = None;
                    if over {
                        self.dock_again(&ctx, page);
                        return;
                    }
                    let pos = safe_corner(
                        global - vec2(70., 40.) * ctx.pixels_per_point(),
                        &self.workspace.screens,
                    );
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                        (pos.to_vec2() / ctx.pixels_per_point()).to_pos2(),
                    ));
                }
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        } else if self.workspace.hover == Some(page) {
            self.workspace.hover = None;
        }
        if !enabled {
            hint(ui, "Finish the current action in the main window.");
            return;
        }
        ui.separator();
        let undo = ui.add_enabled(self.session.can_undo(), Button::new("Undo"));
        self.mark(format!("undo-{name}"), undo.rect);
        if undo.clicked() {
            self.history(false);
        }
        let redo = ui.add_enabled(self.session.can_redo(), Button::new("Redo"));
        self.mark(format!("redo-{name}"), redo.rect);
        if redo.clicked() {
            self.history(true);
        }
        if ui.button("Save").clicked() {
            self.save(false, false);
        }
        ui.separator();
        ui.add(egui::Label::new(self.session_title()).truncate());
    }
    fn draw_child(&mut self, ctx: &Context, panel: Panel, opening: bool) -> bool {
        let page = panel.page;
        let ppp = ctx.pixels_per_point();
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.performance_here(ctx) {
                self.cancel_performance();
            }
            self.workspace.close(page);
            if !self.warning {
                self.tell(format!("{} closed. Use Window to reopen it.", page.label()));
            }
            ctx.request_repaint_of(ViewportId::ROOT);
            return false;
        }
        if opening {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                (Pos2::from(panel.origin).to_vec2() / ppp).to_pos2(),
            ));
            ctx.request_repaint();
        } else if let Some(p) = self
            .workspace
            .layout
            .floats
            .iter_mut()
            .find(|p| p.page == page)
        {
            ctx.input(|i| {
                let info = i.viewport();
                if info.maximized == Some(true) || info.minimized == Some(true) {
                    return;
                }
                if let (Some(outer), Some(inner)) = (info.outer_rect, info.inner_rect) {
                    if outer.is_finite() && inner.width() >= 320. && inner.height() >= 240. {
                        p.origin = (outer.min.to_vec2() * ppp).into();
                        p.size = inner.size().into();
                    }
                }
            });
        }
        let root = self.page;
        let root_keys = (self.had_keyboard_focus, self.had_edit_focus);
        self.page = page;
        let focused = ctx.input(|i| i.focused);
        let allowed = self.workspace_enabled() && !self.recording();
        let monitor_was_open = self.listen.open;
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.session.begin_gesture();
        }
        if focused && allowed && !ctx.memory(|m| m.any_popup_open()) {
            let active_id = ctx.viewport_id();
            (self.had_keyboard_focus, self.had_edit_focus) = ctx
                .data(|d| d.get_temp(egui::Id::new(("panel-focus", active_id))))
                .unwrap_or_default();
            self.keys(ctx);
        }
        let id = ctx.viewport_id();
        let enabled = self.workspace_enabled() && !self.recording();
        egui::TopBottomPanel::top(egui::Id::new((id, "handles")))
            .exact_height(38.)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if self.performance.is_some() {
                        hint(
                            ui,
                            "Finish the performance edit to return to the workspace.",
                        );
                    } else {
                        self.panel_header(ui, page, enabled);
                    }
                })
            });
        let editing = self.performance_here(ctx);
        if self.workspace.out(page) && (enabled || editing) && self.page == page {
            egui::TopBottomPanel::top(egui::Id::new((id, "transport")))
                .exact_height(39.)
                .frame(
                    Frame::new()
                        .fill(ROW)
                        .inner_margin(Margin::symmetric(12, 2)),
                )
                .show(ctx, |ui| {
                    if !enabled {
                        ui.disable();
                    }
                    ui.horizontal_centered(|ui| self.transport_bar(ui))
                });
            egui::TopBottomPanel::bottom(egui::Id::new((id, "feedback")))
                .exact_height(28.)
                .frame(
                    Frame::new()
                        .fill(PANEL)
                        .inner_margin(Margin::symmetric(10, 4)),
                )
                .show(ctx, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.monitor_button(ui, enabled);
                        ui.separator();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let tint = if self.warning { CORAL } else { MUTED };
                            ui.add(
                                egui::Label::new(RichText::new(&self.alert).color(tint)).truncate(),
                            )
                            .on_hover_text(&self.alert);
                        });
                    });
                });
            if !self.recording() && (self.workspace_enabled() || editing) {
                self.draw_panel(ctx, enabled);
                self.performance_panel(ctx);
            }
        } else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(if self.performance.is_some() {
                        "Finish the performance edit in the other window."
                    } else {
                        "Continue in the main Tracknest window."
                    });
                });
            });
        }
        let focus = ctx.memory(|m| m.focused());
        let edit = focus.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new(("panel-focus", id)), (focus.is_some(), edit))
        });
        (self.had_keyboard_focus, self.had_edit_focus) = root_keys;
        let next = self.page;
        self.page = self.workspace.layout.docked;
        if next != page {
            self.page = next;
            self.route_page(ctx);
            if self.page == next {
                activate(ctx, ViewportId::ROOT);
            }
        } else if (self.page != root
            || !self.workspace_enabled()
            || self.recording()
            || self.comp.is_some()
            || (!monitor_was_open && self.listen.open))
            && focused
            && !self.performance_here(ctx)
            && allowed
        {
            activate(ctx, ViewportId::ROOT);
        }
        let down = ctx.input(|i| i.pointer.any_down());
        if focused && (down || ctx.input(|i| !i.events.is_empty())) {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        down
    }

    pub(in crate::studio) fn float_windows(&mut self, ctx: &Context) -> bool {
        let mut pressed = false;
        if self.workspace.layout.floats.is_empty() {
            return false;
        }
        if ctx.embed_viewports() {
            self.reset_workspace(ctx);
            return false;
        }
        for panel in self.workspace.layout.floats.clone() {
            let page = panel.page;
            if !self.workspace.out(page) {
                continue;
            }
            let id = self.workspace.id(page);
            let first = !self.workspace.launched.contains(&page);
            let mut builder = ViewportBuilder::default()
                // The project owns one taskbar button. Window and the tabs
                // still focus detached panels, including a minimised panel.
                .with_taskbar(false)
                .with_title(format!(
                    "{}  |  {}  |  Tracknest",
                    page.label(),
                    self.session_title()
                ))
                .with_min_inner_size([980., 640.]);
            // Do not send stale saved bounds back on each redraw. Allow the
            // native title bar, maximise button and Windows Snap to own them.
            if first {
                self.workspace.launched.push(page);
                let pos = (Pos2::from(panel.origin).to_vec2() / ctx.pixels_per_point()).to_pos2();
                builder = builder.with_position(pos).with_inner_size(panel.size);
            }
            pressed |= ctx.show_viewport_immediate(id, builder, |child, class| {
                if class == egui::ViewportClass::Embedded {
                    return false;
                }
                self.draw_child(child, panel, first)
            });
        }
        pressed
    }
}
