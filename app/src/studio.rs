//! Desktop controller. Files, dialogs and devices live outside the edit API.
use crate::{
    capture,
    commands::*,
    device::{self, Change, Device, Endpoints, Levels},
    formats::{self, Output},
    project::*,
    storage,
};
use eframe::egui::{self, Pos2, Rect};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[path = "arrange.rs"]
mod arrange;
#[cfg(test)]
#[path = "beat_controls.rs"]
mod beat_controls;
#[path = "beat_ui.rs"]
mod beat_ui;
#[cfg(test)]
#[path = "bus_control_tests.rs"]
mod bus_controls;
#[path = "bus_ui.rs"]
mod bus_ui;
#[path = "channel_ui.rs"]
mod channel_ui;
#[path = "comp_ui.rs"]
mod comp_ui;
#[cfg(test)]
#[path = "compatibility_tests.rs"]
mod compatibility_tests;
#[path = "console.rs"]
mod console;
#[cfg(test)]
#[path = "cycle_controls.rs"]
mod cycle_controls;
#[path = "cycle_ui.rs"]
mod cycle_ui;
#[path = "delivery.rs"]
mod delivery;
#[path = "draft_picker.rs"]
mod draft_picker;
#[cfg(test)]
#[path = "edge_controls.rs"]
mod edge_controls;
#[path = "edge_ui.rs"]
mod edge_ui;
#[path = "editor.rs"]
mod editor;
#[path = "effects_ui.rs"]
mod effects_ui;
#[cfg(test)]
#[path = "equipment_controls.rs"]
mod equipment_controls;
#[path = "equipment_ui.rs"]
mod equipment_ui;
#[cfg(test)]
#[path = "export_control_tests.rs"]
mod export_controls;
#[path = "files.rs"]
mod files;
#[path = "find.rs"]
mod find;
#[cfg(test)]
#[path = "find_tests.rs"]
mod find_tests;
#[path = "guide.rs"]
mod guide;
#[cfg(test)]
#[path = "panel_tests.rs"]
pub(crate) mod panel_tests;
#[path = "panels.rs"]
mod panels;
#[cfg(test)]
#[path = "piano_controls.rs"]
mod piano_controls;
#[path = "playing_ui.rs"]
mod playing_ui;
#[path = "punch_ui.rs"]
mod punch_ui;
#[path = "range_panel.rs"]
mod range_panel;
#[path = "recording.rs"]
mod recording;
#[path = "ruler.rs"]
mod ruler;
#[path = "timing_series.rs"]
mod timing_series;
#[path = "timing_ui.rs"]
mod timing_ui;
#[path = "ui.rs"]
mod ui;
#[path = "volume_ui.rs"]
mod volume_ui;
#[path = "wave.rs"]
mod wave;
#[cfg(test)]
#[path = "timing_controls.rs"]
mod wired_controls;
#[path = "workspace.rs"]
mod workspace;
pub use ui::theme;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Arrange,
    Create,
    Mixer,
    Export,
}
#[derive(Default, Clone)]
struct View {
    cycle: cycle_ui::Cycle,
    scope: Id,
    trail: Vec<Id>,
    selected: Vec<Id>,
    cursor: u64,
    first: u64,
    row: usize,
    reveal: Option<Id>,
    reveal_cursor: bool,
    at: u64,
    track: Id,
    volume: bool,
    parameter: crate::automation::Parameter,
    automation_bus: Option<Id>,
    level: Option<(Id, u64)>,
}
impl View {
    fn resolve(&self, p: &Project, c: &Placement) -> Placement {
        p.resolve(c, self.at, &self.trail)
    }
    fn ticks(&self, p: &Project, c: &Placement) -> (u64, u64) {
        let (a, b) = p.visible_ticks(&self.resolve(p, c));
        let start = a.saturating_sub(self.at);
        (start, b.saturating_sub(self.at).max(start + 1))
    }
    fn length(&self, p: &Project) -> u64 {
        p.length_in(self.scope, self.at, &self.trail)
    }
}
#[derive(Clone, Copy)]
enum Drag {
    Block(Id),
    Clip(Id, u64),
}
#[derive(Clone, Copy)]
enum Intent {
    New,
    Open,
    Midi,
    Close,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Transport {
    Song,
    Preview,
    Recording,
    Timing,
}
#[derive(Clone, Copy)]
enum Stroke {
    Draw,
    Erase,
    Move(usize, u64),
    Left(usize),
    Right(usize),
}
struct Gesture {
    mode: Stroke,
    origin: Pos2,
    dragged: bool,
    block: Block,
    old: Option<(u8, u64)>,
}
struct Grid {
    top: u8,
    first: u64,
    zoom: f32,
    step: u64,
    duration: u64,
    selected: Option<usize>,
    gesture: Option<Gesture>,
    snap_pitch: bool,
    strength: f32,
}
impl Default for Grid {
    fn default() -> Self {
        Self {
            top: 76,
            first: 0,
            zoom: 1.,
            step: 240,
            duration: 240,
            selected: None,
            gesture: None,
            snap_pitch: false,
            strength: 1.,
        }
    }
}
type PeakBins = Vec<[f32; 4]>;
struct Scan {
    key: String,
    stop: Arc<AtomicBool>,
    task: JoinHandle<wave::Overview>,
}
#[derive(Default)]
struct Peaks {
    values: BTreeMap<String, wave::Overview>,
    pending: BTreeMap<String, (String, Arc<crate::channels::Route>)>,
    work: Option<Scan>,
    rev: u64,
}
impl Drop for Peaks {
    fn drop(&mut self) {
        if let Some(scan) = &self.work {
            scan.stop.store(true, Ordering::Release)
        }
    }
}
impl Peaks {
    fn request(&mut self, hash: &str, route: &Arc<crate::channels::Route>) -> String {
        let key = route.waveform_key(hash);
        if !self.values.contains_key(&key) && self.work.as_ref().is_none_or(|job| job.key != key) {
            self.pending
                .entry(key.clone())
                .or_insert_with(|| (hash.to_owned(), route.clone()));
        }
        key
    }
    fn poll(&mut self, session: &Session) {
        // Discard obsolete edits while keeping a source shared by every
        // block that still uses the same native repair map.
        if self.rev != session.rev {
            self.rev = session.rev;
            if self.work.is_some()
                || !self.pending.is_empty()
                || self.values.len() > session.p.blocks.len() + 8
            {
                let used: BTreeSet<_> = session
                    .p
                    .blocks
                    .values()
                    .filter_map(|b| {
                        let Kind::Audio {
                            source, channels, ..
                        } = &b.kind
                        else {
                            return None;
                        };
                        Some(channels.waveform_key(b.input_source().unwrap_or(source)))
                    })
                    .collect();
                if let Some(scan) = &self.work {
                    if !used.contains(&scan.key) {
                        scan.stop.store(true, Ordering::Release);
                    }
                }
                self.pending.retain(|key, _| used.contains(key));
                self.values.retain(|key, _| used.contains(key));
            }
        }
        if self.work.as_ref().is_some_and(|w| w.task.is_finished()) {
            let scan = self.work.take().unwrap();
            let data = scan.task.join().unwrap_or_default();
            if !scan.stop.load(Ordering::Acquire) {
                self.values.insert(scan.key, data);
            }
        }
        if self.work.is_some() {
            return;
        }
        if let Some((key, (hash, route))) = self.pending.pop_first() {
            let Some(a) = session.p.media.get(&hash).cloned() else {
                return;
            };
            let stop = Arc::new(AtomicBool::new(false));
            let cancel = stop.clone();
            match thread::Builder::new()
                .name("Tracknest overview".into())
                .spawn(move || {
                    let all = wave::Window::all(a.frames);
                    wave::analyse_input(&a, &route, all, &cancel).unwrap_or_default()
                }) {
                Ok(task) => self.work = Some(Scan { key, task, stop }),
                Err(_) => {
                    self.values.insert(key, Default::default());
                }
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportKind {
    Audio(Output),
    Midi,
}
impl ExportKind {
    fn extension(self) -> Option<&'static str> {
        match self {
            Self::Midi => Some("mid"),
            Self::Audio(Output::Master | Output::Float) => Some("wav"),
            Self::Audio(Output::Flac) => Some("flac"),
            Self::Audio(Output::Stems | Output::TrackFeeds | Output::Blocks | Output::Explode) => {
                None
            }
        }
    }
}
struct Job {
    title: String,
    abort: Arc<AtomicBool>,
    task: JoinHandle<Result<Outcome>>,
    background: bool,
    cancellable: bool,
}
#[derive(Clone, Copy)]
enum SavePurpose {
    Recovery,
    Manual(Option<Intent>),
}
struct HeldTake {
    audio: Asset,
    reason: String,
}
enum Outcome {
    NewerProject(u8),
    Loaded(Project, Option<PathBuf>, String),
    Saved(PathBuf, u64, SavePurpose),
    Imported(Vec<(String, Asset)>),
    Decoded(Project, u64, Id, usize),
    Instrument(Project, u64, String),
    Pattern(Block),
    Repaired(crate::repair::Prepared),
    Comparison(Id, u64, Box<Project>, &'static str),
    Reduced(Box<crate::noise::Prepared>, &'static str),
    Located(Option<crate::repair::Candidate>),
    Wired(timing_series::Route, Result<crate::timing::Measurement>),
    RangePreview(crate::repair::Prepared, Option<usize>, std::ops::Range<u64>),
    Timed(crate::elastic::Prepared, bool),
    Finished(String),
    Rescued(PathBuf),
    Measured(u64, delivery::MasterScope, formats::MasterCheck),
    Relink(String, Asset),
}
#[cfg(test)]
#[path = "monitor_controls.rs"]
mod monitor_controls;

#[cfg(test)]
#[path = "menu_tests.rs"]
mod menu_tests;
#[path = "monitor_ui.rs"]
mod monitor_ui;
use monitor_ui::Listening;

pub struct Studio {
    workspace: panels::Workspace,
    listen: Listening,
    equipment: Option<equipment_ui::Picker>,
    finder: Option<find::Finder>,
    guide: Option<guide::GuideState>,
    performance: Option<playing_ui::Draft>,
    focus_tempo: bool,
    opening: Option<u64>,
    header_mark: Option<(u32, egui::TextureHandle)>,
    pub page: Page,
    pub session: Session,
    /// Geometry is collected only during a device-free interaction check.
    pub hits: BTreeMap<String, Rect>,
    silent: bool,
    /// Keep the prepared score for device-free playback comparisons only.
    pub(crate) silent_preview: Option<Box<Project>>,
    view: View,
    comp: Option<comp_ui::Draft>,
    drafts: Option<draft_picker::Picker>,
    parents: Vec<View>,
    focus: Id,
    drag: Option<Drag>,
    timeline_press: Option<Pos2>,
    edge: Option<edge_ui::Draft>,
    zoom: f32,
    snap: u64,
    grid: Grid,
    beat: beat_ui::Editor,
    trim_frames: bool,
    wave: channel_ui::WaveView,
    peaks: Peaks,
    search: String,
    alert: String,
    warning: bool,
    path: Option<PathBuf>,
    last_title: String,
    menu_open: bool,
    had_keyboard_focus: bool,
    had_edit_focus: bool,
    intent: Option<Intent>,
    future_format: Option<u8>,
    closing: bool,
    job: Option<Job>,
    // A foreground request may join a running recovery write, but it always
    // performs its own verified commit, including edits since the snapshot.
    waiting_save: Option<(PathBuf, SavePurpose)>,
    autosave_at: Instant,
    auto_revision: Option<u64>,
    cue: device::cue::Cache,
    device: Option<Device>,
    held_take: Option<HeldTake>,
    discard_pending: bool,
    transport: Transport,
    timing: timing_ui::Timing,
    endpoint: Option<Endpoints>,
    input_route: capture::InputRoute,
    take_cues: BTreeMap<Id, recording::TakeCue>,
    bars: u64,
    punch: Option<punch_ui::Setup>,
    started: Instant,
    cycle_drag: Option<cycle_ui::Draft>,
    pub(crate) silent_span: Option<formats::Excerpt>,
    levels: Levels,
    clipping: BTreeSet<Id>,
    held: BTreeMap<Id, f32>,
    sound: String,
    render_mode: ExportKind,
    delivery: delivery::Options,
    master_check: Option<(u64, delivery::MasterScope, formats::MasterCheck)>,
    tail: bool,
    folder_name: String,
    advanced: bool,
    inspector: effects_ui::Inspector,
    routing: bus_ui::RoutingView,
    group_name: String,
    last_pick: Option<(Id, f64)>,
    reset_at: u64,
}
impl Default for Studio {
    fn default() -> Self {
        Self::new()
    }
}
impl Studio {
    pub fn new() -> Self {
        Self {
            header_mark: None,
            finder: None,
            guide: None,
            performance: None,
            focus_tempo: false,
            opening: None,
            page: Page::Arrange,
            session: Session::new(),
            hits: BTreeMap::new(),
            silent: false,
            silent_preview: None,
            view: View::default(),
            comp: None,
            drafts: None,
            parents: vec![],
            focus: 0,
            drag: None,
            timeline_press: None,
            edge: None,
            zoom: 42.,
            snap: 240,
            grid: Grid::default(),
            beat: beat_ui::Editor::default(),
            trim_frames: false,
            wave: Default::default(),
            peaks: Peaks::default(),
            search: String::new(),
            alert: "Create a block or drop an audio file here.".into(),
            warning: false,
            path: None,
            last_title: String::new(),
            menu_open: false,
            had_keyboard_focus: false,
            had_edit_focus: false,
            intent: None,
            future_format: None,
            closing: false,
            job: None,
            waiting_save: None,
            autosave_at: Instant::now(),
            auto_revision: None,
            cue: Default::default(),
            device: None,
            workspace: panels::Workspace::default(),
            listen: Listening::default(),
            equipment: None,
            held_take: None,
            discard_pending: false,
            transport: Transport::Song,
            endpoint: None,
            timing: Default::default(),
            input_route: Default::default(),
            take_cues: BTreeMap::new(),
            bars: 4,
            punch: None,
            started: Instant::now(),
            cycle_drag: None,
            silent_span: None,
            levels: Levels::default(),
            clipping: BTreeSet::new(),
            held: BTreeMap::new(),
            sound: "soft-keys".into(),
            render_mode: ExportKind::Audio(Output::Master),
            delivery: Default::default(),
            master_check: None,
            tail: true,
            folder_name: "Tracks".into(),
            advanced: false,
            inspector: Default::default(),
            routing: Default::default(),
            group_name: "Section".into(),
            last_pick: None,
            reset_at: 0,
        }
    }
    pub fn silent() -> Self {
        Self {
            silent: true,
            ..Self::new()
        }
    }
    pub(crate) fn inject_dry_fixture(&mut self, samples: &[f32]) -> Result<()> {
        if !self.silent
            || self.active()
            || self.page != Page::Create
            || !self.session.p.blocks.is_empty()
        {
            return Err("Only a blank, device-free verification session accepts a guide.".into());
        }
        let (lead, length) = device::record_range(&self.session.p, 0, self.bars)?;
        let device = Device::fixture_take(lead, length, samples)?;
        self.start_audio(Ok(device), Transport::Recording);
        self.tell("Rehearsing a generated guide. The count-in will be excluded.");
        Ok(())
    }
    pub fn saved_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn working(&self) -> bool {
        self.job.is_some()
            || self.wave.detail.busy()
            || self.peaks.work.is_some()
            || !self.peaks.pending.is_empty()
    }
    pub fn launch_file(&mut self, path: PathBuf) {
        if path.extension().is_some_and(|x| {
            x.eq_ignore_ascii_case("nest")
                || x.eq_ignore_ascii_case("tracknest")
                || x.eq_ignore_ascii_case("looproom")
        }) {
            self.load_path(path, false)
        } else {
            self.warn("Choose a Tracknest project (.nest) or a legacy session.")
        }
    }
    pub fn notice(&self) -> &str {
        &self.alert
    }
    pub fn active(&self) -> bool {
        self.device.is_some()
    }
    pub fn selected(&self) -> &[Id] {
        &self.view.selected
    }
    pub fn scope(&self) -> Id {
        self.view.scope
    }
    pub fn focus(&self) -> Id {
        self.focus
    }
    pub fn cursor(&self) -> u64 {
        self.view.cursor
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        self.frame(ctx)
    }
    fn mark(&mut self, name: impl Into<String>, rect: Rect) {
        if self.silent {
            self.hits.insert(name.into(), rect);
        }
    }
    fn tell(&mut self, message: impl Into<String>) {
        self.alert = message.into();
        self.warning = false
    }
    fn warn(&mut self, message: impl Into<String>) {
        self.alert = message.into();
        self.warning = true
    }
    fn recording(&self) -> bool {
        self.active() && matches!(self.transport, Transport::Recording | Transport::Timing)
    }
    fn clean_selection(&mut self) {
        while self.session.p.tracks_in(self.scope()).is_none() {
            self.view = self.parents.pop().unwrap_or_default();
        }
        self.sync_range();
        let p = &self.session.p;
        if self.sound.starts_with("sample:") && !p.sampled.contains_key(&self.sound) {
            self.sound = "soft-keys".into();
        }
        self.view
            .selected
            .retain(|id| p.owner(*id).and_then(|t| p.scope_of(t.id)) == Some(self.view.scope));
        if !p.blocks.contains_key(&self.focus) {
            self.focus = 0
        }
        if !self.view.volume {
            self.view.automation_bus = None;
        }
        let gone = self
            .view
            .automation_bus
            .is_some_and(|id| self.view.scope != 0 || p.bus(id).is_none());
        if p.track(self.view.track).is_none() {
            self.view.track = 0
        }
        if gone || (self.view.automation_bus.is_none() && self.view.track == 0) {
            self.view.automation_bus = None;
            self.view.volume = false;
            self.view.level = None;
        }
        if self.grid.selected.is_some_and(|i| {
            p.blocks
                .get(&self.focus)
                .is_none_or(|b| i >= b.notes_ref().len())
        }) {
            self.grid.selected = None
        }
    }
    fn checked<T>(&mut self, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(e) => {
                self.warn(e);
                None
            }
        }
    }
    fn result(&mut self, r: Result<Id>) -> Option<Id> {
        match r {
            Ok(id) => {
                self.clean_selection();
                Some(id)
            }
            Err(e) => {
                self.warn(e);
                None
            }
        }
    }
    fn apply(&mut self, cmd: Command) -> Option<Id> {
        let live = match &cmd {
            Command::Mix { track, value } => Some(Change::Strip(*track, *value)),
            Command::Master { db, return_db } => Some(Change::Output(*db, *return_db)),
            Command::Effects(s) => Some(Change::Effects(*s)),
            _ => None,
        };
        if self.recording()
            && (live.is_none() || self.device.as_ref().is_some_and(|d| d.passage.is_some()))
        {
            self.warn("Finish recording before changing the arrangement.");
            return None;
        }
        let result = self.session.apply(cmd);
        let id = self.result(result)?;
        if let Some(d) = &self.device {
            if let Some(v) = live {
                if let Err(e) = d.set(v) {
                    self.warn(e)
                }
            } else {
                self.stop(false);
                self.tell("Edit applied. Play to hear the updated arrangement.")
            }
        }
        Some(id)
    }
    fn history(&mut self, redo: bool) {
        if self.recording() {
            return;
        }
        self.stop(false);
        self.drag = None;
        self.timeline_press = None;
        self.edge = None;
        self.cycle_drag = None;
        self.grid.gesture = None;
        self.beat.cancel();
        let changed = if redo {
            self.session.redo()
        } else {
            self.session.undo()
        };
        self.clean_selection();
        if changed && !self.warning {
            self.tell(if redo {
                "Redid the last edit."
            } else {
                "Undid the last edit."
            });
        }
    }
    fn same_target(&mut self, id: Id, now: f64) -> bool {
        let again = self
            .last_pick
            .is_some_and(|(prior, when)| prior == id && now - when <= 0.33);
        self.last_pick = if again { None } else { Some((id, now)) };
        again
    }
    fn replace_with_fork(&mut self) {
        if self.recording() {
            return;
        }
        let Some(&clip) = self.selected().first() else {
            return;
        };
        let r = self.session.isolate(clip);
        if let Some(id) = self.result(r) {
            self.stop(false);
            self.select_clip(id, false);
            self.tell(
                "Deep Copy replaced that placement on a new track. Other links are unchanged.",
            );
        }
    }
    fn select_clip(&mut self, id: Id, add: bool) {
        self.view.cycle.open = false;
        if !add {
            self.view.selected.clear()
        }
        if let Some(i) = self.view.selected.iter().position(|&v| v == id) {
            self.view.selected.remove(i);
        } else {
            self.view.selected.push(id);
            if let Some(c) = self.session.p.clip(id) {
                self.focus = c.block;
            }
            if let Some(t) = self.session.p.owner(id) {
                self.view.automation_bus = None;
                self.view.track = t.id;
                self.view.reveal = Some(t.id);
            }
        }
    }
    fn select_block(&mut self, id: Id) {
        self.focus = id;
        self.grid = Grid::default();
        if let Some(Block {
            kind: Kind::Notes { preset, notes, .. },
            ..
        }) = self.session.p.blocks.get(&id)
        {
            self.sound = preset.clone();
            let mut keys = notes.iter().map(|n| n.key).collect::<Vec<_>>();
            keys.sort_unstable();
            self.grid.top = keys
                .get(keys.len() / 2)
                .copied()
                .unwrap_or(64)
                .saturating_add(8)
                .clamp(24, 127);
        }
    }
    pub fn edit(&mut self, id: Id) {
        let Some(b) = self.session.p.blocks.get(&id) else {
            return;
        };
        if matches!(&b.kind, Kind::Group { .. }) {
            if self.scope() == id || self.recording() {
                return;
            }
            self.stop(false);
            let selected = self
                .view
                .selected
                .iter()
                .find_map(|x| self.session.p.clip(*x).filter(|c| c.block == id));
            let local_at = selected.map_or(self.view.cursor, |c| c.at);
            let mut trail = vec![];
            if let Some(c) = selected {
                if self.scope() == 0 || !self.view.trail.is_empty() {
                    trail = self.view.trail.clone();
                    trail.push(c.id);
                }
            }
            let next = View {
                scope: id,
                trail,
                at: self.view.at + local_at,
                ..View::default()
            };
            self.parents.push(std::mem::replace(&mut self.view, next));
            self.focus = 0;
            self.page = Page::Arrange;
            self.describe_group(id);
        } else {
            self.select_block(id);
            self.page = Page::Create;
            self.tell(match self.session.p.uses(id) {
                0 => "This block is in the library. Place it on a track to hear it in your song."
                    .to_string(),
                1 => "Edits update the placed block. Original recordings stay intact.".to_string(),
                n => format!(
                    "Edits update all {n} linked placements. Source recordings stay intact."
                ),
            });
        }
    }
    fn describe_group(&mut self, id: Id) {
        self.tell(match self.session.p.uses(id) {
            0 => "This group is in Blocks. Drag it into the song to place it.".to_owned(),
            1 => "This group is placed once. Blocks marked linked share their contents.".to_owned(),
            n => format!("Edits to this group update all {n} linked placements."),
        });
    }
    fn back(&mut self) {
        if self.recording() {
            return;
        }
        self.stop(false);
        if let Some(v) = self.parents.pop() {
            self.focus = self.scope();
            self.view = v;
            self.clean_selection()
        }
        self.page = Page::Arrange;
        if self.scope() == 0 {
            self.tell("Back in the song. Double-click a group to edit its tracks.");
        } else {
            self.describe_group(self.scope());
        }
    }
    fn new_pattern(&mut self) {
        let b = Block::notes(
            format!("Pattern {:02}", self.session.p.blocks.len() + 1),
            self.sound.clone(),
            BAR,
            vec![],
        );
        if let Some(id) = self.apply(Command::Create(b)) {
            self.edit(id);
            self.tell("Paint notes here. Return to Arrange and drag this pattern from Blocks.")
        }
    }
    fn put(&mut self, drag: Drag, track: Id, at: u64) {
        if self.recording() {
            return;
        }
        let scope = self.scope();
        let res = match drag {
            Drag::Block(block) => self.session.transaction(|p| {
                let name = p.blocks.get(&block).ok_or("Missing block")?.name.clone();
                let t = if track == 0 {
                    p.add_track(scope, name)?
                } else {
                    track
                };
                p.place(t, block, at)
            }),
            Drag::Clip(clip, _) if track != 0 => {
                self.session.apply(Command::Move { clip, track, at })
            }
            Drag::Clip(clip, _) => self.session.transaction(|p| {
                let (_, mut c) = p.take_clip(clip)?;
                let id = p.add_track(scope, p.blocks[&c.block].name.clone())?;
                c.at = at;
                p.track_mut(id)?.clips.push(c);
                Ok(clip)
            }),
        };
        if let Some(id) = self.result(res) {
            self.stop(false);
            self.select_clip(id, false);
            self.view.cursor = at;
            self.tell("Placed. Double-click to edit or drag to move.")
        }
    }
    fn add_at_cursor(&mut self) {
        if self.focus == 0 {
            return;
        }
        let dest = if self.session.p.scope_of(self.view.track) == Some(self.scope()) {
            self.view.track
        } else {
            0
        };
        self.put(Drag::Block(self.focus), dest, self.view.cursor);
        self.page = Page::Arrange;
    }
    fn copy_selected(&mut self, deep: bool) {
        let Some(&clip) = self.selected().first() else {
            return;
        };
        let Some(c) = self.session.p.clip(clip) else {
            return;
        };
        let at = if deep {
            c.at
        } else {
            self.view.ticks(&self.session.p, c).1
        };
        let count = self.session.p.blocks.len();
        if let Some(id) = self.apply(Command::Copy { clip, at, deep }) {
            self.select_clip(id, false);
            if deep {
                self.tell(format!("Independent copy on a new track. {} editable definitions forked. Only source audio is shared.",self.session.p.blocks.len()-count))
            } else {
                self.tell("Linked Copy placed after the original. Content edits affect both.")
            }
        }
    }
    fn group_selected(&mut self) {
        if let Some(id) = self.apply(Command::Group {
            clips: self.view.selected.clone(),
            name: self.group_name.clone(),
        }) {
            self.select_clip(id, false);
            self.tell("Group created. Double-click it to edit the nested tracks.")
        }
    }
    fn remove_selected(&mut self) {
        let commands = self
            .selected()
            .iter()
            .copied()
            .map(Command::Delete)
            .collect::<Vec<_>>();
        if !commands.is_empty() && self.apply(Command::Batch(commands)).is_some() {
            self.tell("Placements removed. Their source blocks remain in the bin.")
        }
    }

    fn split(&mut self) {
        let Some(&id) = self.selected().first() else {
            return;
        };
        let tick = self.view.cursor;
        let at_root = self.scope() == 0;
        let view = &self.view;
        let result = self.session.transaction(|p| {
            let original = p.clip(id).ok_or("Select a clip")?.clone();
            let block = &p.blocks[&original.block];
            if matches!(block.kind, Kind::Group { .. }) {
                return Err("Open the group to split its children.".into());
            }
            let total = original
                .span
                .unwrap_or_else(|| block.audio_frames(p).unwrap_or(block.length) - original.offset);
            let block_is_audio = block.is_audio();
            let offset = if block_is_audio {
                let occurrence = view.resolve(p, &original);
                p.frame(view.at + tick).saturating_sub(p.start(&occurrence))
            } else {
                tick.saturating_sub(original.at)
            };
            if offset == 0 || offset >= total {
                return Err("Put the playhead inside a clip to split it.".into());
            }
            let (t, mut left) = p.take_clip(id)?;
            let mut right = left.clone();
            right.id = p.alloc();
            right.offset += offset;
            right.span = Some(total - offset);
            right.at = tick;
            right.fade_in = 0;
            right.locks.clear();
            if block_is_audio {
                // A shared edit slices source samples identically in every
                // occurrence. Each new right half follows its own left half.
                if at_root {
                    right.locks.insert(String::new(), p.start(&left) + offset);
                } else {
                    let suffix = format!("/{id}");
                    for root in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                        let additions = root
                            .locks
                            .iter()
                            .filter_map(|(path, &frame)| {
                                let prefix = path.strip_suffix(&suffix)?;
                                Some((format!("{prefix}/{}", right.id), frame + offset))
                            })
                            .collect::<Vec<_>>();
                        root.locks.extend(additions);
                    }
                }
            }
            left.span = Some(offset);
            left.fade_out = 0;
            let clip = right.id;
            p.track_mut(t)?.clips.extend([left, right]);
            Ok(clip)
        });
        if let Some(id) = self.result(result) {
            self.stop(false);
            self.select_clip(id, false);
            self.tell("Split into two linked placements.")
        }
    }
    fn monitor_score(&self) -> Result<std::borrow::Cow<'_, Project>> {
        let song = &self.session.p;
        if self.scope() == 0 {
            return Ok(std::borrow::Cow::Borrowed(song));
        }
        let mut item = Placement::new(0, self.scope(), self.view.at);
        if let Some((&root, children)) = self.view.trail.split_first() {
            let root = song
                .clip(root)
                .ok_or("This placement changed. Go back and reopen the group.")?;
            let path = children
                .iter()
                .map(|id| format!("/{id}"))
                .collect::<String>();
            item.locks = root.child_locks(&path);
        }
        // Monitor the open definition, even if the group is only in Blocks.
        // Keep the selected occurrence's tempo and audio timing. Bypass the
        // parent strip, but retain inner strips, master and effects return.
        let mut score = formats::isolated_project(song, &item)?;
        score.master_db = song.master_db;
        Ok(std::borrow::Cow::Owned(score))
    }
    fn seek_to(&mut self, at: u64) {
        if self.recording() {
            return;
        }
        let resume = self.active() && self.transport == Transport::Song;
        self.stop(false);
        self.view.cursor = at.min(END);
        if resume && self.view.cursor < self.view.length(&self.session.p) {
            let was_marked = self.view.cycle.span.is_some() && self.view.cycle.repeat;
            if was_marked {
                self.view.cycle.repeat = false;
            }
            self.play();
            if was_marked && self.active() {
                self.tell(
                    "Playing from the new position. Press L to repeat the marked range again.",
                )
            }
        }
    }
    fn play(&mut self) {
        if self.recording() {
            return;
        }
        if self.active() {
            self.stop(true);
            return;
        }
        let marked = self.view.cycle.span.filter(|_| self.view.cycle.repeat);
        if self.silent && marked.is_none() {
            return;
        }
        let cue = std::mem::take(&mut self.cue);
        let score = match self.monitor_score() {
            Ok(score) => score,
            Err(e) => return self.warn(e),
        };
        let mut cursor = self.view.cursor;
        let result = if let Some(span) = marked {
            let window = match span.playable(&score) {
                Ok(w) => w,
                Err(e) => return self.warn(e),
            };
            cursor = score.tick(window.start).saturating_sub(self.view.at);
            if self.silent {
                self.silent_preview = Some(Box::new(score.into_owned()));
                self.silent_span = Some(window);
                return;
            }
            self.listen.path().play_marked(&score, window)
        } else {
            let mut from = score.frame(self.view.at + cursor);
            if self.scope() != 0 && cursor == 0 {
                if let Some(frame) = score.tracks[0].clips[0].locks.values().min() {
                    from = from.min(*frame);
                }
            }
            let parked = if self.scope() == 0 {
                cue.take(&self.session, from)
            } else {
                None
            };
            self.listen
                .path()
                .play_from_frame(&score, from, self.view.cycle.repeat, parked)
        };
        self.reset_at = cursor;
        self.start_audio(result, Transport::Song);
    }
    fn start_audio(&mut self, result: Result<Device>, mode: Transport) {
        match result {
            Ok(device) => {
                self.discard_pending = false;
                self.started = Instant::now();
                self.device = Some(device);
                self.transport = mode;
                self.tell(match mode {
                    Transport::Song if self.scope() != 0 => {
                        "Playing the open group. Back returns to the song."
                    }
                    Transport::Song => "Playing the arrangement",
                    Transport::Recording => {
                        "Headphones recommended. Each take stays separate from the backing."
                    }
                    Transport::Preview => "Preview only. The song is unchanged.",
                    Transport::Timing => "Timing test. Input is temporary.",
                })
            }
            Err(e) => {
                if matches!(mode, Transport::Recording | Transport::Timing) {
                    self.invalidate_input();
                }
                self.warn(e)
            }
        }
    }
    fn record(&mut self) {
        if self.silent || self.active() || self.timing.open {
            return;
        }
        let Some(endpoints) = &self.endpoint else {
            self.warn("Check devices before recording.");
            return;
        };
        let at = self.view.at + self.view.cursor;
        let res = if let Some(setup) = self.punch {
            setup.validate(self).and_then(|_| {
                self.listen.settings.record_passes(
                    &self.session,
                    setup.range,
                    endpoints,
                    self.input_route,
                )
            })
        } else {
            self.monitor_score().and_then(|score| {
                self.listen.settings.record_routed(
                    &score,
                    at,
                    self.bars,
                    endpoints,
                    self.input_route,
                )
            })
        };
        self.reset_at = self.view.cursor;
        self.start_audio(res, Transport::Recording);
    }
    fn preview(&mut self, block: Block, harmony: Option<Block>) {
        if self.recording() {
            return;
        }
        self.stop(false);
        let tick = self.view.at + self.view.cursor;
        let result: Result<Project> = (|| {
            let mut p = self.session.p.clone();
            let id = if block.id != 0 && p.blocks.contains_key(&block.id) {
                let id = block.id;
                p.blocks.insert(id, block);
                id
            } else {
                p.add(block)
            };
            p.tracks.clear();
            p.routing = Default::default();
            p.master_db = -6.;
            p.legacy = false;
            let t = p.add_track(0, "Preview")?;
            p.place(t, id, tick)?;
            if let Some(chord) = harmony {
                let id = p.add(chord);
                let t = p.add_track(0, "Harmony")?;
                p.track_mut(t)?.mix.db = -6.;
                p.place(t, id, tick)?;
            }
            p.refresh_locks(&Project::new());
            Ok(p)
        })();
        if let Some(p) = self.checked(result) {
            self.play_preview(p, tick);
        }
    }
    fn play_preview(&mut self, p: Project, tick: u64) {
        if self.silent {
            self.silent_preview = Some(Box::new(p));
            return;
        }
        self.start_audio(self.listen.path().play(&p, tick), Transport::Preview)
    }
    fn stop(&mut self, keep_take: bool) {
        let Some(mut d) = self.device.take() else {
            return;
        };
        d.finish_output();
        let issue = d.error();
        // Keep a partial capture but never carry timing or input approval
        // through a broken stream. The chosen devices remain preferences.
        if issue.is_some() {
            self.invalidate_input();
        }
        let origin = d.start;
        let passage = d.passage;
        let report = d.playback_report();
        self.listen.last = Some(report);
        if self.transport == Transport::Timing {
            // Stop, Escape and Close discard temporary input even on the last frame.
            self.reject_timing("Timing test cancelled. Temporary audio discarded.");
            return;
        }
        let take = d.stop_measured();
        self.discard_pending = false;
        self.levels = Levels::default();
        if self.transport == Transport::Recording {
            self.view.cursor = self.reset_at
        }
        match (take, passage) {
            (Ok(Some((audio, level))), Some(plan)) if keep_take => {
                if let Err(reason) = self.keep_passes(plan, &audio, level) {
                    self.held_take = Some(HeldTake { audio, reason });
                    self.warn("Passes still in memory. Save the complete recording as a WAV before leaving.");
                    return;
                }
            }
            (Ok(Some((audio, level))), _) if keep_take => {
                let name = format!("Take {:02}", self.session.p.media.len() + 1);
                let song = self.scope() == 0;
                let inserted = self.session.transaction(|p| {
                    let id = p.add_audio(name, audio.clone())?;
                    if song {
                        let source = p.blocks[&id]
                            .source()
                            .ok_or("Take missing source")?
                            .to_owned();
                        p.pending_takes.insert(
                            id,
                            TakeOrigin {
                                frame: origin,
                                source,
                            },
                        );
                    }
                    Ok(id)
                });
                match inserted {
                    Ok(id) => {
                        self.clean_selection();
                        if song
                            && issue.is_none()
                            && !level.invalid
                            && !level.clipped
                            && report.missing_frames == 0
                            && report.invalid_frames == 0
                            && self
                                .endpoint
                                .as_ref()
                                .is_some_and(|p| p.input_rate == level.rate)
                        {
                            if let Some(measured) = self.measured_delay() {
                                self.take_cues.entry(id).or_default().measured = Some(measured);
                            }
                        }
                        self.edit(id);
                        if level.invalid {
                            self.warn("Take kept. The input supplied invalid samples. Check the recording and device.");
                        } else if level.clipped {
                            self.warn("Take kept. Input reached full scale. Check for distortion and reduce the input gain before another take.");
                        } else if level.peak < 0.001 {
                            self.warn("Take kept. Little or no signal reached the recording. Check the microphone and input level.");
                        } else {
                            self.tell(format!("Dry take kept in Blocks. Peak {:.1} dBFS. Place the recording or extract a melody.",crate::render::db(level.peak)));
                        }
                    }
                    Err(reason) => {
                        self.held_take = Some(HeldTake { audio, reason });
                        self.warn(
                            "The take is still in memory. Save a separate WAV before leaving.",
                        );
                        return;
                    }
                }
            }
            (Ok(Some(_)), Some(_)) => self.tell("Passes discarded."),
            (Ok(Some(_)), _) => self.tell("Take discarded."),
            (Ok(None), _) => self.tell("Stopped."),
            (Err(e), _) if keep_take => self.warn(e),
            (Err(_), _) => self.tell("Capture cancelled."),
        }
        if let Some(e) = issue {
            self.warn(e)
        } else if report.missing_frames > 0 {
            let missed = ui::plural(report.missing_frames as usize, "frame");
            let context = if keep_take && self.transport == Transport::Recording {
                "Check take timing against the backing."
            } else {
                "Open Monitor for details."
            };
            self.warn(format!("Playback missed {missed}. {context}"))
        } else if report.invalid_frames > 0 {
            self.warn("Invalid audio was silenced during playback. Check the mix before exporting.")
        }
    }
    fn poll_audio(&mut self) {
        let Some(d) = &self.device else { return };
        if self.transport == Transport::Timing {
            self.poll_timing();
            return;
        }
        if self.transport != Transport::Preview {
            let cursor = self.session.p.tick(d.frame()).saturating_sub(self.view.at);
            if self.view.cycle.repeat && cursor < self.view.cursor && cursor < self.view.first {
                self.view.first = cursor.saturating_sub(PPQ);
            }
            self.view.cursor = cursor;
        }
        if let Some(levels) = d.levels() {
            for (id, level) in levels.tracks.iter().copied().chain([(0, levels.main)]) {
                if level.clip {
                    self.clipping.insert(id);
                }
                let v = self.held.entry(id).or_default();
                *v = v.max(level.peak[0].max(level.peak[1]))
            }
            self.levels = levels;
        }
        let timeout = if !self.recording() {
            Duration::MAX
        } else if let Some(plan) = d.passage {
            Duration::from_secs(6 + (plan.lead() + plan.duration()).div_ceil(u64::from(RATE)))
        } else {
            let (a, b) =
                device::record_range(&self.session.p, self.view.at + self.reset_at, self.bars)
                    .unwrap_or((0, RATE as u64 * 120));
            Duration::from_secs(6 + (a + b) / RATE as u64)
        };
        if d.done() || self.started.elapsed() > timeout {
            let was_song = self.transport == Transport::Song;
            let timed = self.started.elapsed() > timeout;
            self.stop(true);
            if was_song {
                self.view.cursor = self.reset_at;
                self.view.reveal_cursor = true;
            }
            if timed {
                self.invalidate_input();
            }
            if timed && self.held_take.is_none() {
                self.warn(
                    "Recording timed out. Check for partial takes and review the input device.",
                )
            }
        }
    }
    fn poll_peaks(&mut self) {
        self.peaks.poll(&self.session);
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.show(ctx)
    }
}

#[cfg(test)]
mod record_controls {
    use super::*;
    use crate::check::Rig;
    #[test]
    fn stop_button_keeps_the_partial_take_exactly_once() {
        let mut rig = Rig::new(1250., 800.);
        rig.app.page = Page::Create;
        rig.app.device = Some(Device::synthetic_recording());
        rig.app.transport = Transport::Recording;
        rig.frame(vec![]);
        rig.frame(vec![]);
        rig.press("transport-play").unwrap();
        assert!(!rig.app.active());
        assert_eq!(rig.app.session.p.media.len(), 1);
        assert_eq!(rig.app.session.p.blocks.len(), 1);
        let asset = rig.app.session.p.media.values().next().unwrap();
        assert_eq!(asset.frames, 4800);
        assert!(rig.app.session.p.tracks.is_empty());
        assert!(rig.app.session.dirty());
        assert!(rig.app.session.undo());
        assert!(rig.app.session.p.media.is_empty());
        assert!(rig.app.session.redo());
        assert_eq!(rig.app.session.p.media.len(), 1);
    }
}

#[cfg(test)]
mod vocal_flow {
    use super::*;
    use crate::{check::Rig, fixture};
    #[test]
    fn vertical_pitch_corrections_preserve_sung_timing_and_horizontal_moves_snap() {
        for (width, height, drift) in [(1366., 808., 0.), (980., 640., 1.)] {
            let mut r = Rig::new(width, height);
            let mut note = Note::new(65, 1932, 891);
            note.performance = Some([1.258, 1.838, 0.995]);
            let id = r
                .app
                .session
                .apply(Command::Create(Block::notes(
                    "Guide",
                    "reed-organ",
                    BAR,
                    vec![note],
                )))
                .unwrap();
            r.app.edit(id);
            r.frame(vec![]);
            r.frame(vec![]);
            let original = r.app.session.p.blocks[&id].notes_ref()[0].clone();
            let start = r.hit("note-0").unwrap().center();
            let piano = r.hit("piano").unwrap();
            let row = piano.height() / 17.;
            r.drag(start, start + egui::vec2(drift, -row));
            let mut corrected = original.clone();
            corrected.key = 66;
            assert_eq!(r.app.session.p.blocks[&id].notes_ref()[0], corrected);
            r.app.history(false);
            assert_eq!(r.app.session.p.blocks[&id].notes_ref()[0], original);
            r.app.history(true);
            assert_eq!(r.app.session.p.blocks[&id].notes_ref()[0], corrected);

            r.frame(vec![]);
            let start = r.hit("note-0").unwrap().center();
            let step = piano.width() * r.app.grid.zoom * r.app.grid.step as f32 / BAR as f32;
            r.drag(start, start + egui::vec2(step, row));
            let mut moved = original;
            moved.at = 2160;
            assert_eq!(r.app.session.p.blocks[&id].notes_ref()[0], moved);
        }
    }

    #[test]
    fn sampled_sound_can_be_auditioned_then_applied_without_flattening_notes() {
        let folder = crate::scratch::dir("mapped-editor");
        let path = folder.join("Glass 60.wav");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for n in 0..2400 {
            writer
                .write_sample(if n % 100 < 50 { 512i16 } else { -512 })
                .unwrap();
        }
        writer.finalize().unwrap();
        for (w, h) in [(980., 640.), (1370., 835.)] {
            let mut r = Rig::new(w, h);
            let id = r
                .app
                .session
                .apply(Command::Create(Block::notes(
                    "Bell",
                    "soft-keys",
                    BAR,
                    vec![Note::new(63, 0, PPQ)],
                )))
                .unwrap();
            r.app.edit(id);
            let prior = r.app.session.p.blocks[&id].clone();
            r.frame(vec![]);
            r.hit("load-samples").unwrap();
            r.app.import_instrument(vec![path.clone()]);
            r.await_job().unwrap();
            r.frame(vec![]);
            assert_eq!(r.app.sound, "sample:Glass");
            assert_eq!(r.app.session.p.blocks[&id], prior);
            assert_eq!(
                r.app.session.p.sampled[&r.app.sound]
                    .demo(&r.app.sound)
                    .notes_ref()
                    .len(),
                4
            );
            r.press("apply-sound").unwrap();
            let edited = r.app.session.p.blocks[&id].clone();
            assert_eq!(edited.notes_ref(), prior.notes_ref());
            assert!(matches!(&edited.kind,Kind::Notes{preset,..} if preset=="sample:Glass"));
            r.frame(vec![]);
            r.hit("chord-strum").unwrap();
            r.app.history(false);
            assert_eq!(r.app.session.p.blocks[&id], prior);
            r.app.history(false);
            assert_eq!(r.app.sound, "soft-keys");
            assert!(r.app.session.p.sampled.is_empty());
            r.app.history(true);
            r.app.history(true);
            assert_eq!(r.app.session.p.blocks[&id], edited);
        }
    }

    #[test]
    fn wav_import_to_notes_to_arrange_keeps_the_dry_performance() {
        let a = fixture::take().unwrap();
        let dir = crate::scratch::dir("vocal");
        let file = dir.join("Guide vocal.wav");
        let mut writer = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        let mut reader = a.reader().unwrap();
        for i in 0..a.frames {
            writer.write_sample(reader.get(i).unwrap()[0]).unwrap()
        }
        writer.finalize().unwrap();
        let mut r = Rig::new(1366., 808.);
        r.app
            .session
            .apply(Command::Tempo {
                at: 4 * BAR,
                bpm: 120000,
            })
            .unwrap();
        r.app.import_files(vec![file]);
        r.await_job().unwrap();
        r.frame(vec![]);
        let dry = r.app.focus();
        assert!(r.app.session.p.blocks[&dry].is_audio());
        assert!(r.app.session.p.tracks.is_empty());
        r.press("extract").unwrap();
        r.await_job().unwrap();
        r.frame(vec![]);
        let melody = r.app.focus();
        assert_ne!(dry, melody);
        let b = &r.app.session.p.blocks[&melody];
        assert_eq!(b.notes_ref().len(), 30);
        assert!(b.notes_ref().iter().all(|n| n.performance.is_some()));
        assert_eq!(b.source(), r.app.session.p.blocks[&dry].source());
        assert_eq!(r.app.session.p.media.len(), 1);
        r.press("put").unwrap();
        assert_eq!(r.app.page, Page::Arrange);
        assert_eq!(r.app.session.p.tracks[0].clips[0].block, melody);
        r.frame(vec![]);
        let point = r.hit(&format!("bin-{dry}")).unwrap().center();
        let lane = r.hit("drop-0").unwrap();
        r.drag(point, lane.left_center() + egui::vec2(3., 0.));
        assert_eq!(r.app.session.p.tracks.len(), 2);
        assert_eq!(r.app.session.p.tracks[1].clips[0].block, dry);
        assert!(!r.app.active());
    }
}

#[cfg(test)]
mod occurrence_tests {
    use super::*;
    fn grouped(audio: bool, change: u64) -> (Studio, Id, Id, Id) {
        let mut s = Studio::new();
        s.silent = true;
        s.tail = false;
        let c = s
            .session
            .transaction(|p| {
                let b = if audio {
                    p.add_audio("Vocal", Asset::mono(vec![0.21; 48000], 48000)?)?
                } else {
                    p.add(Block::notes(
                        "Keys",
                        "soft-keys",
                        BAR,
                        vec![Note::new(64, 0, PPQ)],
                    ))
                };
                let t = p.add_track(0, "Verse")?;
                p.place(t, b, 0)
            })
            .unwrap();
        s.session
            .apply(Command::Tempo {
                at: change,
                bpm: 120000,
            })
            .unwrap();
        let a = s
            .session
            .apply(Command::Group {
                clips: vec![c],
                name: "Verse".into(),
            })
            .unwrap();
        let b = s
            .session
            .apply(Command::Copy {
                clip: a,
                at: BAR,
                deep: false,
            })
            .unwrap();
        s.select_clip(b, false);
        s.edit(s.session.p.clip(b).unwrap().block);
        s.select_clip(c, false);
        (s, a, b, c)
    }
    #[test]
    fn split_at_beat_two_in_b_preserves_audio_in_a_and_b() {
        let (mut s, a, b, c) = grouped(true, BAR);
        s.view.cursor = PPQ;
        s.split();
        let right = s.selected()[0];
        let p = &s.session.p;
        assert_eq!(p.clip(c).unwrap().span, Some(24000));
        assert_eq!(p.clip(right).unwrap().offset, 24000);
        for root in [a, b] {
            let locks = &p.clip(root).unwrap().locks;
            assert_eq!(locks[&format!("/{right}")], locks[&format!("/{c}")] + 24000);
        }
        assert!(s.session.undo());
        assert_eq!(s.session.p.clip(c).unwrap().span, None);
        assert!(s.session.redo());
        assert_eq!(s.session.p.clip(right).unwrap().offset, 24000);
    }

    #[test]
    fn group_monitor_excludes_other_sections_but_keeps_the_occurrences_locks() {
        let (mut s, _, b, c) = grouped(true, BAR);
        s.session
            .apply(Command::Tempo { at: 0, bpm: 120000 })
            .unwrap();
        let expected = s.session.p.clip(b).unwrap().locks[&format!("/{c}")];
        assert_eq!(expected, 120000);
        let score = s.monitor_score().unwrap();
        assert_eq!(score.tracks.len(), 1);
        assert_eq!(score.tracks[0].clips.len(), 1);
        assert_eq!(score.master_db, s.session.p.master_db);
        let mut render = crate::render::Renderer::new(&score, 0).unwrap();
        let mut pcm = vec![[0.; 2]; 168000];
        render.fill(&mut pcm).unwrap();
        assert!(pcm[..120000].iter().all(|sample| *sample == [0.; 2]));
        assert!(pcm[120000][0] > 0.03);
        drop(score);
        s.back();
        assert_eq!(s.monitor_score().unwrap().tracks, s.session.p.tracks);
        s.view.selected.clear();
        s.view.cursor = 4 * BAR;
        s.edit(s.session.p.clip(b).unwrap().block);
        let detached = s.monitor_score().unwrap();
        assert_eq!(detached.tracks[0].clips[0].at, 4 * BAR);
        assert!(detached.tracks[0].clips[0].locks.is_empty());
    }
    #[test]
    fn seek_cannot_displace_an_armed_recording_or_get_overwritten_by_old_playback() {
        let mut s = Studio::silent();
        s.view.cursor = PPQ;
        s.transport = Transport::Recording;
        s.device = Some(Device::synthetic_recording());
        s.seek_to(2 * PPQ);
        assert_eq!(s.view.cursor, PPQ);
        assert!(s.recording());
        s.stop(true);
        s.device = Some(Device::synthetic_playing());
        s.transport = Transport::Song;
        s.seek_to(BAR);
        s.poll_audio();
        assert_eq!(s.view.cursor, BAR);
        assert!(!s.active());
        assert_eq!(s.session.p.media.len(), 1);
    }
    #[test]
    fn grouped_bounce_is_aligned_to_the_open_occurrence() {
        let (mut s, _, _, _) = grouped(false, BAR + 2 * PPQ);
        s.bounce();
        let start = Instant::now();
        while s.job.is_some() {
            s.poll_job();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
        let a = s
            .session
            .p
            .media
            .values()
            .next()
            .expect("bounce should have been added");
        assert_eq!(a.frames, 108000);
    }
}

#[cfg(test)]
mod take_safety {
    use super::*;
    use crate::check::Rig;

    fn recording() -> Rig {
        let mut r = Rig::new(980., 640.);
        r.app.page = Page::Create;
        r.app.device = Some(Device::synthetic_recording());
        r.app.transport = Transport::Recording;
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }
    #[test]
    fn close_request_stops_the_input_before_asking_to_save_the_partial_line() {
        let mut r = recording();
        r.app.request(Intent::Close);
        assert!(!r.app.active(), "close request left capture active");
        assert!(matches!(r.app.intent, Some(Intent::Close)));
        assert!(!r.app.closing && r.app.session.dirty());
        assert_eq!(r.app.session.p.media.values().next().unwrap().frames, 4800);
        for _ in 0..4 {
            r.frame(vec![]);
        }
        r.press("keep-editing").unwrap();
        assert!(!r.app.active() && r.app.intent.is_none());
        assert_eq!(r.app.session.p.blocks.len(), 1);
    }

    #[test]
    fn escape_and_space_stop_a_take_even_when_a_button_has_keyboard_focus() {
        for key in [egui::Key::Escape, egui::Key::Space] {
            let mut r = recording();
            r.ctx
                .memory_mut(|m| m.request_focus(egui::Id::new("focused action")));
            r.frame(vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert!(!r.app.active(), "{key:?} left capture active");
            assert_eq!(r.app.session.p.blocks.len(), 1);
        }
    }
    #[test]
    fn first_discard_click_cannot_destroy_the_performance() {
        let mut r = recording();
        r.press("discard-take").unwrap();
        assert!(r.app.recording());
        r.press("transport-play").unwrap();
        assert_eq!(r.app.session.p.blocks.len(), 1);
        let mut r = recording();
        r.press("discard-take").unwrap();
        r.press("confirm-discard").unwrap();
        assert!(!r.app.recording() && r.app.session.p.blocks.is_empty());
    }

    #[test]
    fn full_project_fails_before_arming_and_a_failed_insert_is_not_a_success() {
        let mut r = recording();
        for _ in 0..20_000 {
            r.app
                .session
                .p
                .add(Block::notes("Part", "soft-keys", BAR, vec![]));
        }
        r.app.session.p.validate().unwrap();
        let refused = device::record_range(&r.app.session.p, 0, 1).is_err();
        r.app.stop(true);
        assert!(
            r.app.warning && !r.app.notice().contains("Dry take kept"),
            "{}",
            r.app.notice()
        );
        assert!(refused, "a full project must refuse to arm");
        assert!(r.app.session.p.media.is_empty() && !r.app.active());
        r.frame(vec![]);
        r.frame(vec![]);
        assert!(
            r.hit("rescue-wave").is_ok(),
            "failed takes need an explicit save option"
        );
        r.app.request(Intent::Close);
        assert!(!r.app.closing);
    }

    #[test]
    fn a_held_take_survives_cancel_and_conflict_until_verified_float_wav() {
        let mut r = recording();
        // Simulate an insertion limit reached after recording was armed.
        r.app.session.p.next = u64::MAX / 2;
        r.app.stop(true);
        let dir = crate::scratch::dir("rescue");
        let target = dir.join("Dry vocal.wav");
        let expected = r.app.held_take.as_ref().unwrap().audio.hash().unwrap();
        r.app.rescue_to(Ok(None));
        assert!(r.app.held_take.is_some() && !r.app.working());
        let occupied = dir.join("Occupied.wav");
        std::fs::write(&occupied, b"Earlier file").unwrap();
        r.app.rescue_to(Ok(Some(occupied.clone())));
        r.await_job().unwrap();
        assert!(r.app.warning && r.app.held_take.is_some() && !r.app.closing);
        assert_eq!(std::fs::read(&occupied).unwrap(), b"Earlier file");
        r.app.rescue_to(Ok(Some(target.clone())));
        r.await_job().unwrap();
        assert!(
            r.app.held_take.is_none() && !r.app.active() && !r.app.warning,
            "{}",
            r.app.notice()
        );
        let saved = Asset::wav(&target).unwrap();
        assert_eq!((saved.rate, saved.channels, saved.frames), (RATE, 1, 4800));
        assert_eq!(saved.hash().unwrap(), expected);
        assert!(r.app.session.p.media.is_empty());
    }
    #[test]
    fn double_clicking_the_initial_recovery_discard_does_not_confirm() {
        let mut r = recording();
        r.app.session.p.next = u64::MAX / 2;
        r.app.stop(true);
        for _ in 0..6 {
            r.frame(vec![]);
        }
        let point = r.hit("rescue-discard").unwrap().center();
        r.click(point);
        r.click(point);
        assert!(
            r.app.held_take.is_some(),
            "first and final discard controls must not overlap"
        );
    }

    #[test]
    fn a_held_take_requires_explicit_confirmation_to_discard() {
        let mut r = recording();
        r.app.session.p.next = u64::MAX / 2;
        r.app.stop(true);
        for _ in 0..4 {
            r.frame(vec![]);
        }
        r.press("rescue-discard").unwrap();
        assert!(r.app.held_take.is_some());
        r.press("rescue-keep").unwrap();
        assert!(r.app.held_take.is_some());
        r.press("rescue-discard").unwrap();
        r.press("rescue-confirm").unwrap();
        assert!(r.app.held_take.is_none() && !r.app.active() && !r.app.closing);
    }
    #[test]
    fn input_status_is_visible_only_during_an_intentional_take() {
        let mut r = recording();
        for label in ["take-wave", "input-level", "input-peak", "simulated-input"] {
            let rect = r.hit(label).unwrap();
            assert!(
                rect.left() >= 0.
                    && rect.right() <= 980.
                    && if label == "simulated-input" {
                        rect.top() >= 610. && rect.bottom() <= 640.
                    } else {
                        rect.top() >= 100. && rect.bottom() <= 610.
                    },
                "{label} {rect:?}"
            );
        }
        r.press("transport-play").unwrap();
        r.frame(vec![]);
        assert!(r.hit("take-wave").is_err() && !r.app.active());
        assert_eq!(r.app.session.p.media.values().next().unwrap().frames, 4800);
    }
}

#[cfg(test)]
#[path = "punch_control_tests.rs"]
mod punch_controls;

#[cfg(test)]
#[path = "time_control_tests.rs"]
mod timing_controls;

#[cfg(test)]
#[path = "click_control_tests.rs"]
mod click_controls;

#[cfg(test)]
#[path = "correction_controls.rs"]
mod correction_controls;
#[cfg(test)]
#[path = "noise_control_tests.rs"]
mod noise_controls;
#[cfg(test)]
#[path = "playing_controls.rs"]
mod playing_controls;
