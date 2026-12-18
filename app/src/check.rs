//! Headless interaction driver for the same egui tree and edit actions as the desktop.
use crate::{
    accept, device, fixture,
    formats::{self, Output},
    project::*,
    raster::Raster,
    render::{db, Renderer},
    storage,
    studio::{theme, Page, Studio},
};
use eframe::egui::{
    vec2, Context, Event, FullOutput, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput,
    Rect,
};
use std::{fs, path::Path, sync::atomic::AtomicBool};
#[path = "beat_gate.rs"]
mod beat_gate;
#[path = "bus_gate.rs"]
mod bus_gate;
#[path = "click_gate.rs"]
mod click_gate;
#[path = "comp_gate.rs"]
mod comp_gate;
#[cfg(test)]
#[path = "draft_control_tests.rs"]
mod draft_control_tests;
#[path = "draft_gate.rs"]
mod draft_gate;
#[path = "edge_gate.rs"]
mod edge_gate;
#[path = "find_gate.rs"]
mod find_gate;
#[path = "monitor_gate.rs"]
mod monitor_gate;
#[path = "motion_gate.rs"]
mod motion_gate;
#[path = "noise_gate.rs"]
mod noise_gate;
#[cfg(test)]
pub(crate) use comp_gate::{key, type_in};
#[path = "elastic_gate.rs"]
mod elastic_gate;
#[path = "excerpt_gate.rs"]
mod excerpt_gate;
#[path = "precision_gate.rs"]
mod precision_gate;
#[path = "punch_gate.rs"]
mod punch_gate;
#[path = "range_gate.rs"]
mod range_gate;
#[path = "repair_gate.rs"]
mod repair_gate;
#[path = "sections.rs"]
mod sections;
#[path = "stereo_gate.rs"]
mod stereo_gate;
#[path = "take_gate.rs"]
mod take_gate;
#[path = "timing_gate.rs"]
mod timing_gate;
#[path = "volume_gate.rs"]
mod volume_gate;
fn settle(r: &mut Rig) -> Result<()> {
    for _ in 0..2 {
        r.frame(vec![]);
        r.await_job()?;
    }
    r.frame(vec![]);
    need(
        !r.app.active(),
        "A rehearsal must not use an audio endpoint",
    )
}
fn press(r: &mut Rig, name: &str, change: bool) -> Result<()> {
    let rev = r.app.session.rev;
    r.press(name)?;
    settle(r)?;
    need(
        r.app.session.rev == rev + u64::from(change),
        &format!("{name} failed: {}", r.app.notice()),
    )
}
pub(crate) fn pick_sound(r: &mut Rig, sound: &str) -> Result<()> {
    press(r, "instrument-picker", false)?;
    // Allow for family headings and embedded instruments above the bank.
    let rows = looproom_instruments::PRESETS.len() + r.app.session.p.sampled.len();
    let mut previous = None;
    for _ in 0..=rows {
        let bounds = r.hit("instrument-list")?;
        let target = r.hit(&format!("sound-{sound}"))?.center();
        if bounds.shrink(3.).contains(target) {
            r.click(target);
            return settle(r);
        }
        if previous == Some(target.y) {
            break;
        }
        previous = Some(target.y);
        r.wheel(
            bounds.center(),
            if target.y > bounds.center().y {
                -4.
            } else {
                4.
            },
        );
        for _ in 0..24 {
            r.frame(vec![]);
        }
    }
    Err(format!("Instrument {sound} was outside the picker"))
}
fn choose_instrument(r: &mut Rig, sound: &str) -> Result<()> {
    pick_sound(r, sound)?;
    press(r, "apply-sound", true)
}
/// The source remains available on a muted, independently editable track.
fn place_pair(
    s: &mut crate::commands::Session,
    id: Id,
    at: u64,
    original: &str,
) -> Result<([Id; 3], Block)> {
    use crate::commands::Command;
    let main = s.apply(Command::Track {
        scope: 0,
        name: "Duet".into(),
    })?;
    let a = s.apply(Command::Place {
        track: main,
        block: id,
        at,
    })?;
    let b = s.apply(Command::Copy {
        clip: a,
        deep: false,
        at: BAR + at,
    })?;
    let c = s.apply(Command::Copy {
        clip: a,
        deep: true,
        at,
    })?;
    let other = s.p.owner(c).ok_or("Missing independent clip")?.id;
    let dry_id = s.p.clip(c).ok_or("Missing untouched clip")?.block;
    let mut dry = s.p.blocks[&dry_id].clone();
    dry.name = original.into();
    s.apply(Command::Edit(dry.clone()))?;
    s.apply(Command::TrackName {
        track: other,
        name: "Before repair".into(),
    })?;
    s.apply(Command::Mix {
        track: other,
        value: Mix {
            mute: true,
            db: -12.,
            ..Default::default()
        },
    })?;
    s.apply(Command::Mix {
        track: main,
        value: Mix {
            send: 0.1,
            db: -3.,
            ..Default::default()
        },
    })?;

    Ok(([a, b, c], dry))
}
fn print_pair(r: &mut Rig, p: &Project, folder: &Path, frames: usize) -> Result<(usize, f32)> {
    press(r, "page-Export", false)?;
    press(r, "export-tail", false)?;
    for (control, name) in [
        ("export-float", "Mix.wav"),
        ("export-wav", "Delivery.wav"),
        ("export-flac", "Delivery.flac"),
    ] {
        press(r, control, false)?;
        excerpt_gate::deliver(r, folder, name)?;
    }
    let heard = device::rehearse(p, RATE, 217)?;
    need(
        heard.len() == frames
            && excerpt_gate::wave(&folder.join("Mix.wav"))? == heard.as_flattened(),
        "Master differs from playback",
    )?;
    let stems = folder.join("Stems");
    let n = formats::export(p, &stems, Output::Stems, 0, &AtomicBool::new(false))?.files;
    let stem = accept::reconstruction(p, &stems, 0)?;

    Ok((n, stem))
}
pub struct Rig {
    pub ctx: Context,
    pub app: Studio,
    screen: Rect,
    time: f64,
    raster: Raster,
}
fn need(test: bool, why: &str) -> Result<()> {
    if test {
        Ok(())
    } else {
        Err(why.to_owned())
    }
}
impl Rig {
    pub fn new(w: f32, h: f32) -> Self {
        let ctx = Context::default();
        theme(&ctx);
        Self {
            ctx,
            app: Studio::silent(),
            screen: Rect::from_min_size(Pos2::ZERO, vec2(w, h)),
            time: 0.,
            raster: Raster::default(),
        }
    }
    pub fn drop_files(&mut self, paths: Vec<std::path::PathBuf>) -> Result<()> {
        self.input(
            vec![],
            paths
                .into_iter()
                .map(|path| eframe::egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                })
                .collect(),
        );
        self.await_job()?;
        self.frame(vec![]);
        Ok(())
    }
    pub fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.input(events, vec![])
    }
    fn input(
        &mut self,
        events: Vec<Event>,
        dropped_files: Vec<eframe::egui::DroppedFile>,
    ) -> FullOutput {
        self.time += 1. / 60.;
        let result = self.ctx.run(
            RawInput {
                screen_rect: Some(self.screen),
                time: Some(self.time),
                modifiers: events
                    .iter()
                    .rev()
                    .find_map(|e| match e {
                        Event::Key { modifiers, .. } | Event::PointerButton { modifiers, .. } => {
                            Some(*modifiers)
                        }
                        _ => None,
                    })
                    .unwrap_or_default(),
                events,
                dropped_files,
                ..Default::default()
            },
            |ctx| self.app.show(ctx),
        );
        self.raster.update(&result.textures_delta);
        result
    }
    pub fn hit(&self, name: &str) -> Result<Rect> {
        self.app
            .hits
            .get(name)
            .copied()
            .ok_or_else(|| format!("Missing {name} in {:?}", self.app.page))
    }
    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            },
        ]);
    }
    pub fn click(&mut self, pos: Pos2) {
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }
    pub fn press(&mut self, key: &str) -> Result<()> {
        let p = self.hit(key)?.center();
        self.time += 0.45;
        self.click(p);
        Ok(())
    }
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.time += 0.45;
        self.button(from, true);
        for i in 1..=6 {
            self.frame(vec![Event::PointerMoved(
                from + (to - from) * i as f32 / 6.,
            )]);
        }
        self.button(to, false);
        self.frame(vec![]);
    }
    pub fn wheel(&mut self, pos: Pos2, dy: f32) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0., dy),
                modifiers: Modifiers::default(),
            },
        ]);
        self.frame(vec![]);
    }
    pub fn double(&mut self, key: &str) -> Result<()> {
        let pos = self.hit(key)?.center();
        self.time += 0.45;
        self.click(pos);
        self.click(pos);
        Ok(())
    }
    pub fn await_job(&mut self) -> Result<()> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while self.app.working() {
            if std::time::Instant::now() > deadline {
                return Err("Desktop worker timed out".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.frame(vec![]);
        }
        Ok(())
    }
    pub fn screenshot(&mut self, path: &Path) -> Result<()> {
        self.frame(vec![Event::PointerGone]);
        self.await_job()?;
        self.capture_frame(path)
    }
    /// Immediate viewports share an atlas. A nested pass can consume the parent font delta.
    pub(crate) fn capture_viewport(
        &mut self,
        size: eframe::egui::Vec2,
        frame: FullOutput,
        path: &Path,
    ) -> Result<()> {
        if !self.ctx.embed_viewports() {
            self.raster.update(&frame.textures_delta);
            self.raster.update(&eframe::egui::TexturesDelta {
                set: vec![(
                    eframe::egui::TextureId::default(),
                    eframe::egui::epaint::ImageDelta::full(
                        self.ctx.fonts(|f| f.image()),
                        eframe::egui::TextureOptions::LINEAR,
                    ),
                )],
                free: vec![],
            });
        }
        let shapes = self.ctx.tessellate(frame.shapes, frame.pixels_per_point);
        self.raster.save(size, shapes, path)
    }
    /// Preserve a held drag for a preview check. Sending PointerGone here
    /// would correctly cancel the draft before it could be inspected.
    pub(crate) fn capture_frame(&mut self, path: &Path) -> Result<()> {
        let out = self.frame(vec![]);
        self.capture_viewport(self.screen.size(), out, path)
    }
    pub fn verify_gestures(&mut self) -> Result<()> {
        self.frame(vec![]);
        self.frame(vec![]);
        need(
            !self.app.active()
                && self.app.page == Page::Arrange
                && self.app.session.p.blocks.is_empty()
                && self.app.session.p.tracks.is_empty(),
            "Launch was not a silent blank session",
        )?;
        self.press("new-pattern")?;
        need(
            self.app.page == Page::Create,
            "Create button did not open the pattern editor",
        )?;
        let block = self.app.focus();
        let canvas = self.hit("piano")?;
        let point = canvas.left_center() + vec2(canvas.width() / 32., 3.);
        self.click(point);
        need(
            self.app.session.p.blocks[&block].notes_ref().len() == 1,
            "Painting did not create a note",
        )?;
        let note = self.hit("note-0")?.center();
        self.wheel(note, 1.);
        need(
            self.app.session.p.blocks[&block].notes_ref()[0].len == 480,
            "Wheel did not lengthen the note",
        )?;
        self.press("page-Arrange")?;
        let bin = self.hit(&format!("bin-{block}"))?.center();
        let lane = self.hit("drop-0")?;
        self.drag(bin, lane.left_center() + vec2(3., 0.));
        let clip = self
            .app
            .session
            .p
            .tracks
            .first()
            .and_then(|t| t.clips.first())
            .ok_or("Block drop did not create a track")?
            .id;
        self.double(&format!("clip-{clip}"))?;
        need(
            self.app.page == Page::Create && self.app.focus() == block,
            "Double-click did not open the notes",
        )?;
        self.press("page-Arrange")?;
        self.press("group")?;
        let g = *self
            .app
            .selected()
            .first()
            .ok_or("Group was not selected")?;
        let target = self
            .app
            .session
            .p
            .clip(g)
            .ok_or("Group has no placement")?
            .block;
        if self.app.session.p.tracks_in(target).is_none() {
            return Err(format!("Group click left a non-group selected. Selected {g}, block {target}, button {:?}, notice {}",self.hit("group"),self.app.notice()));
        }
        let p = self.hit(&format!("clip-{g}"))?.center();
        self.double(&format!("clip-{g}"))?;
        if self.app.scope() == 0 {
            return Err(format!("Double click at {p:?} left scope 0, page {:?}, selected {:?}, current box {:?}, notice {}",self.app.page,self.app.selected(),self.hit(&format!("clip-{g}")),self.app.notice()));
        }
        need(
            self.app.scope() != 0,
            "Group did not open as a nested arrangement",
        )?;
        self.press("back")?;
        need(
            self.app.scope() == 0 && self.app.selected() == [g],
            "Breadcrumb did not restore the song selection",
        )?;
        self.press("Linked Copy")?;
        let linked = *self
            .app
            .selected()
            .first()
            .ok_or("Linked copy was not selected")?;
        let root = self.app.session.p.clip(g).ok_or("Original was lost")?.block;
        need(
            linked != g && self.app.session.p.clip(linked).map(|c| c.block) == Some(root),
            "Linked Copy lost shared identity",
        )?;
        self.press("Deep Copy")?;
        let isolated = *self
            .app
            .selected()
            .first()
            .ok_or("Deep copy was not selected")?;
        need(
            self.app
                .session
                .p
                .clip(isolated)
                .is_some_and(|c| c.block != root),
            "Deep Copy did not fork the group",
        )?;
        self.press("page-Mixer")?;
        let t = self.app.session.p.tracks[0].id;
        self.press(&format!("mute-{t}"))?;
        need(
            self.app.session.p.track(t).unwrap().mix.mute,
            "Mute click did not reach the mix",
        )?;
        self.press("page-Export")?;
        need(
            self.app.page == Page::Export && !self.app.active(),
            "Export navigation started audio",
        )?;
        Ok(())
    }
}

pub fn verify(dir: &Path) -> Result<()> {
    fs::create_dir(dir).map_err(|e| format!("Choose a fresh verification directory. {e}"))?;
    let result = verify_new(dir);
    if let Err(e) = &result {
        let _ = fs::write(dir.join("FAILED.txt"), e);
    }
    result
}
fn verify_new(dir: &Path) -> Result<()> {
    let mut rig = Rig::new(1366., 808.);
    rig.screenshot(&dir.join("Blank.png"))?;
    rig.verify_gestures()?;
    let mut blank = Rig::new(980., 640.);
    blank.screenshot(&dir.join("Compact.png"))?;
    let mut tabs = 0;
    while blank.hit("focus-blank-pattern").is_err() && tabs < 50 {
        for pressed in [true, false] {
            blank.frame(vec![Event::Key {
                key: eframe::egui::Key::Tab,
                physical_key: Some(eframe::egui::Key::Tab),
                pressed,
                repeat: false,
                modifiers: Modifiers::default(),
            }]);
        }
        tabs += 1;
        blank.frame(vec![]);
    }
    blank.hit("focus-blank-pattern")?;
    blank.screenshot(&dir.join("Keyboard focus.png"))?;
    for pressed in [true, false] {
        blank.frame(vec![Event::Key {
            key: eframe::egui::Key::Enter,
            physical_key: Some(eframe::egui::Key::Enter),
            pressed,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
    }
    need(
        blank.app.page == Page::Create
            && blank.app.session.p.blocks.len() == 1
            && !blank.app.active(),
        "Keyboard creation failed",
    )?;
    blank.screenshot(&dir.join("Compact pattern.png"))?;
    let mut blank = Rig::new(980., 640.);
    blank.frame(vec![]);
    blank.frame(vec![]);
    blank.press("blank-record")?;
    need(
        !blank.app.active() && blank.app.page == Page::Create,
        "Record preparation opened a stream",
    )?;
    blank.screenshot(&dir.join("Capture.png"))?;
    let partial_take = voice_gate(dir)?;
    let channels = stereo_gate::verify(&dir.join("Stereo"))?;
    let precision = precision_gate::verify(&dir.join("Precision"))?;
    let restored = repair_gate::verify(&dir.join("Repairs"))?;
    let levels = volume_gate::verify(&dir.join("Automation"))?;
    let recording = take_gate::verify(&dir.join("Recording"))?;
    let wired = timing_gate::verify(&dir.join("Timing"))?;
    let comp = comp_gate::verify(&dir.join("Comp"))?;
    let drafts = draft_gate::verify(&dir.join("Drafts"))?;
    let punch = punch_gate::verify(&dir.join("Punch"))?;
    let time_pitch = elastic_gate::verify(&dir.join("Time pitch"))?;
    let click = click_gate::verify(&dir.join("Clicks"))?;
    let reduction = noise_gate::verify(&dir.join("Noise"))?;
    let buses = bus_gate::verify(&dir.join("Buses"))?;
    let search = find_gate::verify(&dir.join("Find"))?;
    let motion = motion_gate::verify(&dir.join("Motion"))?;
    let monitor = monitor_gate::verify(&dir.join("Monitor"), &dir.join("Motion"))?;
    let drums = beat_gate::verify(&dir.join("Drums"))?;
    let edges = edge_gate::verify(&dir.join("Edges"))?;
    let ranges = range_gate::verify(&dir.join("Ranges"))?;
    let excerpts = excerpt_gate::verify(&dir.join("Excerpts"), &dir.join("Punch"))?;
    let project = fixture::ode()?;
    let pitch: Vec<u8> = project
        .blocks
        .values()
        .find(|b| b.name == "Joy melody")
        .ok_or("Melody missing")?
        .notes_ref()
        .iter()
        .map(|n| n.key)
        .collect();
    need(
        pitch
            == [
                64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62, 64, 64, 65, 67, 67, 65,
                64, 62, 60, 60, 62, 64, 62, 60, 60,
            ],
        "Synthetic melody changed",
    )?;
    let path = dir.join("Ode to Joy.nest");
    storage::save(&project, &path)?;
    let p = storage::open(&path)?;
    need(
        p.blocks == project.blocks && p.tracks == project.tracks && p.offline_count() == 0,
        "Save and reopen changed the song",
    )?;
    let mut screen = Rig::new(1470., 886.);
    screen.app.launch_file(path.clone());
    screen.await_job()?;
    need(
        screen.app.saved_path() == Some(path.as_path()),
        "The sample did not open via the launch path",
    )?;
    screen.frame(vec![]);
    screen.frame(vec![]);
    screen.press("fit")?;
    screen.screenshot(&dir.join("Arrange.png"))?;
    screen.press("file-menu")?;
    screen.hit("midi-session")?;
    screen.hit("midi-blocks")?;
    for _ in 0..15 {
        screen.frame(vec![]);
    }
    screen.screenshot(&dir.join("File menu.png"))?;
    screen.press("file-menu")?;
    let melody = p
        .blocks
        .values()
        .find(|b| b.name == "Joy melody")
        .unwrap()
        .id;
    let dry = p
        .blocks
        .values()
        .find(|b| b.name == "Original synthetic take")
        .unwrap()
        .id;
    screen.app.edit(dry);
    screen.frame(vec![]);
    screen.frame(vec![]);
    screen.screenshot(&dir.join("Dry.png"))?;
    screen.app.edit(melody);
    screen.screenshot(&dir.join("Create.png"))?;
    screen.app.page = Page::Mixer;
    screen.screenshot(&dir.join("Mixer.png"))?;
    screen.app.page = Page::Export;
    screen.frame(vec![]);
    screen.frame(vec![]);
    screen.press("export-flac")?;
    screen.press("export-tail")?;
    screen.press("check-master")?;
    screen.await_job()?;
    let reading = screen
        .app
        .current_check()
        .ok_or("Missing master measurement")?;
    need(
        reading.frames == 864000
            && reading.lufs.is_some()
            && reading.true_dbtp.is_some()
            && !screen.app.active(),
        "The no-tail master measurement did not follow the arrangement",
    )?;
    screen.screenshot(&dir.join("Export.png"))?;
    let monitored = device::rehearse(&p, RATE, 257)?;
    let mut r = Renderer::new(&p, 0)?;
    need(
        monitored.len() == 864000 && r.end == 864000,
        "Wrong song length",
    )?;
    for &s in &monitored {
        need(s == r.next_frame()?, "Monitor and offline renderer differ")?
    }
    let cancel = AtomicBool::new(false);
    let wave = dir.join("Ode to Joy.wav");
    let stats = formats::export(&p, &wave, Output::Master, 0, &cancel)?;
    let flac = formats::export(&p, &dir.join("Ode to Joy.flac"), Output::Flac, 0, &cancel)?;
    need(
        stats.frames == flac.frames && stats.peak == flac.peak,
        "Integer master renders diverged",
    )?;
    let reader = hound::WavReader::open(&wave).map_err(err)?;
    need(
        reader.duration() == 864000 && reader.spec().bits_per_sample == 24 && stats.peak < 0.92,
        "Incorrect WAV or insufficient headroom",
    )?;
    let stems = dir.join("Stems");
    let aligned = formats::export(&p, &stems, Output::Stems, 0, &cancel)?;
    let difference = accept::reconstruction(&p, &stems, 0)?;
    let blocks = formats::export(&p, &dir.join("Blocks"), Output::Blocks, 0, &cancel)?;
    let midi = dir.join("Ode to Joy.mid");
    formats::write_midi(&p, &midi)?;
    let imported = formats::read_midi(&midi)?;
    need(
        imported.tempos == p.tempos && imported.blocks.values().any(|b| b.notes_ref().len() == 30),
        "MIDI did not retain melody and tempo",
    )?;
    let verse_dir = dir.join("Verses");
    fs::create_dir(&verse_dir).map_err(err)?;
    let verses = accept::verses(&verse_dir)?;
    let section_dir = dir.join("Sections");
    fs::create_dir(&section_dir).map_err(err)?;
    let sections = sections::arrange(&section_dir)?;
    for name in ["Group loop.png", "Three sections.png"] {
        fs::rename(section_dir.join(name), dir.join(name)).map_err(err)?;
    }
    let report = serde_json::json!({"application":"Tracknest","version":env!("CARGO_PKG_VERSION"),"test":"synthetic capture, no audio devices","notes":pitch,"bpm":[96,120],"frames":stats.frames,"rate":RATE,"peak_dbfs":db(stats.peak),"master_check":reading,"flac_frames":flac.frames,"monitor_matches":true,"stems_including_return":aligned.files,"max_stem_error":difference,"blocks":blocks.files,"verses":verses,"sections":sections,"partial_take":partial_take,"channel_repair":channels,"sample_edits":precision,"source_repair":restored,"automation":levels,"recorded_pair":recording,"wired_return":wired,"take_comp":comp,"comp_drafts":drafts,"punch":punch,"excerpts":excerpts,"time_pitch":time_pitch,"click_repair":click,"noise_reduction":reduction,"bus_mix":buses,"commands":search,"mix_automation":motion,"listening":monitor,"drum_grid":drums,"clip_edges":edges,"rehearsal":ranges,"gestures":"pass","keyboard":{"tab_count":tabs,"enter":"created empty editable pattern"},"hardware":"not tested"});
    fs::write(
        dir.join("report.json"),
        serde_json::to_vec_pretty(&report).map_err(err)?,
    )
    .map_err(err)
}

/// Verify the same context and loader that receive an Explorer file argument.
/// End before eframe's first native presentation to avoid stealing focus.
pub fn native_open(ctx: &Context, app: &mut Studio, path: &Path) -> Result<()> {
    let mut output = ctx.run(RawInput::default(), |ctx| app.show(ctx));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.working() {
        if std::time::Instant::now() > deadline {
            return Err("The desktop loader timed out".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
        output = ctx.run(RawInput::default(), |ctx| app.show(ctx));
    }
    need(
        !output.shapes.is_empty() && app.page == Page::Arrange && !app.active(),
        "The native context did not produce a silent Arrange screen",
    )?;
    let p = storage::open(path)?;
    need(
        p.id == app.session.p.id
            && app.session.p.tracks == p.tracks
            && app.session.p.blocks == p.blocks
            && app.session.p.tempos == p.tempos,
        "The native load did not retain track and block identity",
    )?;
    need(
        app.saved_path() == Some(path),
        "The canonical project path was lost",
    )?;
    Ok(())
}
/// Both silent checks open a blank window model, import via the real
/// worker, press Place at cursor and round trip the placement in history.
fn diagnostic_song(file: &Path, report: &Path) -> Result<Rig> {
    if report.try_exists().map_err(err)?
        || !report
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a new JSON report file".into());
    }
    let mut rig = Rig::new(1366., 808.);
    rig.frame(vec![]);
    rig.app.import_files(vec![file.to_path_buf()]);
    rig.await_job()?;
    rig.frame(vec![]);
    rig.frame(vec![]);
    let p = &rig.app.session.p;
    need(
        p.blocks.len() == 1 && p.media.len() == 1 && p.tracks.is_empty(),
        rig.app.notice(),
    )?;
    let block = rig.app.focus();
    need(
        p.blocks[&block].is_audio() && !rig.app.active(),
        "Import must retain editable audio with devices off",
    )?;
    rig.press("put")?;
    let p = &rig.app.session.p;
    need(
        p.tracks.len() == 1 && p.tracks[0].clips.len() == 1 && p.tracks[0].clips[0].block == block,
        "Imported audio did not reach the timeline",
    )?;
    need(
        rig.app.session.undo()
            && rig.app.session.p.tracks.is_empty()
            && rig.app.session.redo()
            && rig.app.session.p.tracks.len() == 1,
        "Placement undo or redo failed",
    )?;
    need(!rig.app.active(), "Unexpected audio activity")?;
    Ok(rig)
}
fn write_diagnostic(report: &Path, data: &serde_json::Value) -> Result<()> {
    use std::io::Write;
    let content = serde_json::to_vec_pretty(data).map_err(err)?;
    let mut f = fs::File::create_new(report).map_err(err)?;
    f.write_all(&content)
        .and_then(|_| f.sync_all())
        .map_err(err)
}

/// Explicit diagnostic for user-supplied files. Produces no audio, screenshots,
/// filenames, or source fingerprints. Never opens a playback or input device.
pub fn verify_import(file: &Path, report: &Path) -> Result<()> {
    let rig = diagnostic_song(file, report)?;
    let p = &rig.app.session.p;
    let asset = p.media.values().next().ok_or("No imported source")?;
    let (frames, rate, channels) = (asset.frames, asset.rate, asset.channels);
    let cache = matches!(asset.data, Content::Indexed { .. });
    let mut render = Renderer::new(p, 0)?;
    let end = render.end;
    let mut peak = 0f32;
    let preview_frames = end.min(12 * RATE as u64);
    for _ in 0..preview_frames {
        for sample in render.next_frame()? {
            if !sample.is_finite() {
                return Err("Non-finite output".into());
            }
            peak = peak.max(sample.abs());
        }
    }
    let data = serde_json::json!({
        "version":1,"frames":frames,"sample_rate":rate,"channels":channels,
        "seconds":frames as f64/rate as f64,"paged":cache,
        "arrangement_frames":end,"arrangement_rate":RATE,
        "audited_frames":preview_frames,"audit_peak_dbfs":db(peak),
        "devices_opened":false,"undo_redo":true,"placement":"Place at cursor"
    });
    write_diagnostic(report, &data)
}
/// Timed software delivery is a separate measurement from import or listening.
/// Save a complete result even on a comparison failure. The command's exit
/// status also reports the failure, so a dropped sample cannot pass quietly.
pub fn verify_playback(file: &Path, report: &Path) -> Result<()> {
    let rig = diagnostic_song(file, report)?;
    let p = &rig.app.session.p;
    let asset = p.media.values().next().ok_or("Missing source")?;
    let summary = device::paced::run(p, &AtomicBool::new(false))?;
    let mut data = serde_json::to_value(&summary).map_err(err)?;
    data["version"] = 1.into();
    data["clocked"] = true.into();
    data["devices_opened"] = false.into();
    data["undo_redo"] = true.into();
    data["source_rate"] = asset.rate.into();
    data["source_frames"] = asset.frames.into();
    write_diagnostic(report, &data)?;
    need(
        summary.stream_matches_offline,
        "Playback differed from offline output",
    )
}
#[cfg(test)]
#[path = "playback_diagnostics.rs"]
mod playback_diagnostics;
#[cfg(test)]
mod import_diagnostics {
    use super::*;

    #[test]
    fn diagnostic_uses_the_file_worker_and_only_writes_an_anonymous_report() {
        let dir = crate::scratch::dir("import-check");
        let file = dir.join("Private name.wav");
        let mut out = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 1,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..44100 {
            out.write_sample(if i % 2 == 0 { 10000_i16 } else { 12000_i16 })
                .unwrap();
        }
        out.finalize().unwrap();
        let before = fs::read(&file).unwrap();
        let report = dir.join("Audio report.json");
        verify_import(&file, &report).unwrap();
        let contents = fs::read_to_string(&report).unwrap();
        assert!(!contents.contains("Private name"));
        let data: serde_json::Value = serde_json::from_str(&contents).unwrap();
        assert_eq!(data["frames"], 44100);
        assert_eq!(data["arrangement_frames"], 48000);
        assert_eq!(data["devices_opened"], false);
        assert_eq!(data["undo_redo"], true);
        assert!(verify_import(&file, &report).is_err());
        assert_eq!(fs::read_to_string(&report).unwrap(), contents);
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    }

    #[test]
    fn failed_multi_file_import_is_atomic_and_does_not_open_devices() {
        let mut app = Studio::silent();
        let original = app.session.p.id;
        let dir = crate::scratch::dir("damaged");
        let file = dir.join("Valid.wav");
        let mut w = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..1024 {
            w.write_sample(1024_i16).unwrap();
        }
        w.finalize().unwrap();
        let bad = dir.join("Broken.mp3");
        fs::write(&bad, b"broken input").unwrap();
        app.import_files(vec![file, bad]);
        let mut rig = Rig::new(980., 640.);
        rig.app = app;
        rig.await_job().unwrap();
        assert!(!rig.app.active());
        assert_eq!(rig.app.session.p.id, original);
        assert!(rig.app.session.p.media.is_empty() && rig.app.session.p.blocks.is_empty());
        assert!(!rig.app.session.can_undo());
    }
}

/// Exercise the same preparation, stop, transcription and drag controls as a
/// musician. The only substitution is an original, preallocated input stream.
fn voice_gate(dir: &Path) -> Result<serde_json::Value> {
    let mut r = Rig::new(1240., 744.);
    r.frame(vec![]);
    r.frame(vec![]);
    r.press("blank-record")?;
    need(
        !r.app.active() && r.app.session.p.blocks.is_empty(),
        "Preparation must not start a device",
    )?;
    let guide = fixture::take()?;
    let frames = 324_000;
    let mut source = guide.mono_region(0, frames)?;
    // Test phrasing and note dynamics too. Vary the pressure and syllable
    // shape, preserving the known pitches and the tiny performance offsets.
    let accents = [
        0.77, 0.55, 0.84, 1.06, 0.72, 0.60, 0.89, 0.49, 0.72, 0.53, 1.02,
    ];
    for (i, x) in source.iter_mut().enumerate() {
        let n = i / 30000;
        let phase = (i % 30000) as f32 / 30000.;
        let attack = (phase * 12.).min(1.0);
        let release = (1. - phase).powf(0.86);
        let tone = 1. + 0.058 * (i as f32 * 0.000872).sin() + 0.074 * (i as f32 * 0.00213).cos();
        *x *= accents[n] * tone * (0.22 + 0.96 * attack * release);
    }
    let expected = Asset::mono(source.clone(), RATE)?.hash()?;
    r.app.inject_dry_fixture(&source)?;
    r.frame(vec![]);
    r.frame(vec![]);
    for key in ["input-level", "input-peak", "take-wave", "simulated-input"] {
        r.hit(key)?;
    }
    r.screenshot(&dir.join("Input meter.png"))?;
    r.press("discard-take")?;
    r.hit("confirm-discard")?;
    r.press("transport-play")?;
    r.await_job()?;
    need(
        !r.app.active()
            && r.app.session.p.blocks.len() == 1
            && r.app.session.p.media.len() == 1
            && r.app.session.p.tracks.is_empty(),
        "Stopped take must be available as one unplaced block",
    )?;
    let dry = r.app.focus();
    need(
        r.app.session.p.blocks[&dry].source() == Some(expected.as_str()),
        "Count-in or different samples in the dry take",
    )?;
    r.screenshot(&dir.join("Kept take.png"))?;
    r.press("extract")?;
    r.await_job()?;
    r.frame(vec![]);
    let notes = r.app.focus();
    let pitches: Vec<_> = r.app.session.p.blocks[&notes]
        .notes_ref()
        .iter()
        .map(|n| n.key)
        .collect();
    need(
        pitches == [64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62],
        "Partial guide pitches differ",
    )?;
    let velocities: Vec<f32> = r.app.session.p.blocks[&notes]
        .notes_ref()
        .iter()
        .map(|n| n.velocity)
        .collect();
    let spread = velocities.iter().copied().fold(0.0f32, f32::max)
        - velocities.iter().copied().fold(1.0f32, f32::min);
    need(
        spread > 0.04,
        "The rehearsal must exercise an expressive guide with changing levels",
    )?;
    r.press("page-Arrange")?;
    for id in [dry, notes] {
        let block = r.hit(&format!("bin-{id}"))?.center();
        let lane = r.hit("drop-0")?;
        r.drag(block, lane.left_center() + vec2(3., 0.));
        r.frame(vec![]);
    }
    need(
        r.app.session.p.tracks.len() == 2 && r.app.session.p.media.len() == 1,
        "Dry take and notes should share one source across two tracks",
    )?;
    need(
        r.app.session.undo() && r.app.session.p.tracks.len() == 1 && r.app.session.redo(),
        "Take placement history failed",
    )?;
    r.press("fit")?;
    for pressed in [true, false] {
        r.frame(vec![Event::Key {
            key: eframe::egui::Key::N,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers {
                ctrl: true,
                command: true,
                ..Modifiers::NONE
            },
        }]);
    }
    for _ in 0..15 {
        r.frame(vec![]);
    }
    r.hit("save-first")?;
    r.screenshot(&dir.join("Save first.png"))?;
    r.press("keep-editing")?;
    let path = dir.join("Partial take.nest");
    storage::save(&r.app.session.p, &path)?;
    let mut reopened = Rig::new(980., 640.);
    reopened.app.launch_file(path.clone());
    reopened.await_job()?;
    let p = &reopened.app.session.p;
    need(
        reopened.app.saved_path() == Some(path.as_path())
            && !reopened.app.active()
            && p.blocks == r.app.session.p.blocks
            && p.tracks == r.app.session.p.tracks
            && p.media.len() == 1,
        "The dry/notes layout changed during reopen",
    )?;
    need(
        p.media
            .get(&expected)
            .is_some_and(|a| a.frames == frames && a.hash().as_ref() == Ok(&expected)),
        "Reopened dry samples differ",
    )?;
    Ok(
        serde_json::json!({"source":"synthesized guide","hardware":false,"velocity_spread":spread,"frames":frames,"rate":RATE,"notes":pitches,"tracks":2,"source_count":1,"source_hash":expected,"reopened":true,"undo_redo":true,"single_discard_kept":true}),
    )
}

#[cfg(test)]
mod voice_gate_checks {
    use super::*;
    #[test]
    fn synthetic_take_reaches_two_tracks_through_the_real_edit_controls() {
        let dir = crate::scratch::dir("voice-gate");
        println!("Voice check at {}", dir.display());
        assert_eq!(voice_gate(&dir).unwrap()["frames"], 324000);
    }
}

#[cfg(test)]
mod mark_checks {
    use super::*;

    #[test]
    fn compact_toolbar_draws_lavender_bird_and_three_strokes_directly_on_bar() {
        let dir = crate::scratch::dir("mark");
        let mut rig = Rig::new(980., 640.);
        rig.frame(vec![]);
        let path = dir.join("Compact.png");
        rig.screenshot(&path).unwrap();
        let view = image::open(&path).unwrap().into_rgb8();
        let rect = rig.hit("header-glyph").unwrap();
        assert_eq!(rect.size(), eframe::egui::vec2(32., 32.));
        let x0 = rect.left().round() as u32;
        let y0 = rect.top().round() as u32;
        let at = |x: u32, y: u32| view.get_pixel(x0 + x - 13, y0 + y - 12).0;
        let bar = at(46, 25);
        let mark = [223, 218, 252];
        assert_eq!(at(29, 16), bar, "The header still contains a tile");
        assert_eq!(at(29, 40), bar);
        assert_eq!(
            at(33, 28),
            mark,
            "Takeoff C should use the lavender foreground"
        );
        let strong: Vec<_> = (12..44).filter(|y| at(19, *y)[0] >= 128).collect();
        let strokes = strong
            .iter()
            .filter(|y| !strong.contains(&(*y - 1)))
            .count();
        assert_eq!(strokes, 3, "Each trailing stroke should be legible");
    }
}
