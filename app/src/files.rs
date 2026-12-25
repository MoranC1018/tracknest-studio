//! Native file dialogs are reachable only through explicit desktop actions.
use super::*;
fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(100)
        .collect()
}
#[cfg(windows)]
pub(super) fn pick_open(kind: &str, ext: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(kind, ext).pick_file()
}
#[cfg(any(windows, test))]
fn suggested_name(name: &str, ext: &str) -> String {
    // A song title is free text, never a path to preselect in a file dialog.
    let base = name.trim_matches([' ', '.']);
    let base = base
        .rsplit_once('.')
        .filter(|(_, suffix)| suffix.eq_ignore_ascii_case(ext))
        .map_or(base, |(left, _)| left);
    let name: String = base
        .chars()
        .take(108)
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches([' ', '.']);
    let name = if name.is_empty() { "Untitled" } else { name };
    let first = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        first.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["LPT", "COM"].iter().any(|p| {
        first.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    let prefix = if reserved { "_" } else { "" };
    format!("{prefix}{name}.{ext}")
}
#[cfg(any(windows, test))]
fn chosen_path(choice: Option<PathBuf>, ext: &str) -> Result<Option<PathBuf>> {
    let Some(mut path) = choice else {
        return Ok(None);
    };
    if path
        .extension()
        .is_none_or(|x| !x.eq_ignore_ascii_case(ext))
    {
        // Never drop the last component of a versioned title such as Song.2.
        // Windows only confirmed the exact name returned by its dialog.
        path.as_mut_os_string().push(".");
        path.as_mut_os_string().push(ext);
        if path.try_exists().map_err(err)? {
            return Err(format!("Adding .{ext} would replace another file. Choose a new name or select the exact file."));
        }
    }
    Ok(Some(path))
}
#[cfg(windows)]
pub(super) fn pick_save(name: &str, ext: &str) -> Result<Option<PathBuf>> {
    let path = rfd::FileDialog::new()
        .add_filter(ext, &[ext])
        .set_file_name(suggested_name(name, ext))
        .save_file();
    chosen_path(path, ext)
}
#[cfg(not(windows))]
pub(super) fn pick_open(_kind: &str, _ext: &[&str]) -> Option<PathBuf> {
    None
}
#[cfg(not(windows))]
pub(super) fn pick_save(_name: &str, _ext: &str) -> Result<Option<PathBuf>> {
    Ok(None)
}
impl Studio {
    pub(super) fn busy(&self) -> bool {
        self.held_take.is_some()
            || self.future_format.is_some()
            || self.waiting_save.is_some()
            || self.job.as_ref().is_some_and(|j| !j.background)
    }
    pub(super) fn launch(
        &mut self,
        title: &str,
        background: bool,
        cancellable: bool,
        work: impl FnOnce(&AtomicBool) -> Result<Outcome> + Send + 'static,
    ) {
        if self.job.is_some() {
            self.warn("Please wait for the current file operation to finish.");
            return;
        }
        let abort = Arc::new(AtomicBool::new(false));
        let signal = abort.clone();
        match thread::Builder::new()
            .name("Tracknest files".into())
            .spawn(move || work(&signal))
        {
            Ok(task) => {
                self.job = Some(Job {
                    title: title.into(),
                    abort,
                    task,
                    background,
                    cancellable,
                })
            }
            Err(e) => self.warn(e.to_string()),
        }
    }
    pub(super) fn imported(&mut self, items: Vec<(String, Asset)>) {
        let count = items.len();
        let result = self.session.transaction(|p| {
            let mut last = 0;
            for (name, a) in items {
                last = p.add_audio(name, a)?
            }
            Ok(last)
        });
        if let Some(id) = self.result(result) {
            self.edit(id);
            self.tell(format!(
                "{} added. Keep the take or extract a melody. Saving includes the original audio.",
                super::ui::plural(count, "audio block")
            ))
        }
    }
    pub(super) fn poll_job(&mut self) {
        if self.job.as_ref().is_some_and(|j| j.task.is_finished()) {
            let job = self.job.take().unwrap();
            let result = job.task.join().unwrap_or_else(|_| {
                Err(
                    "Operation stopped unexpectedly. The current session is still available."
                        .into(),
                )
            });
            match result {
                Err(e) => self.warn(e),
                Ok(Outcome::NewerProject(file)) => {
                    self.future_format = Some(file);
                    self.warn(storage::future_message(file));
                }
                Ok(Outcome::Loaded(project, path, message)) => {
                    let offline = project.offline_count();
                    self.new_document();
                    self.session = Session::from_project(project);
                    self.path = path;
                    if self.path.is_none() {
                        self.session.saved = None
                    }
                    let p = &self.session.p;
                    let recoverable = p.blocks.values().any(|b| {
                        b.noise().is_some_and(|layer| {
                            matches!(p.media[&layer.output].data, Content::Offline)
                                && b.source()
                                    .is_some_and(|k| !matches!(p.media[k].data, Content::Offline))
                        })
                    });
                    if recoverable {
                        self.warn("Cleaned audio offline. Open the block and choose Noise > Rebuild from original.")
                    } else if offline > 0 {
                        self.warn(format!(
                            "{} offline. Use File > Restore source or open a backup.",
                            super::ui::plural(offline, "source")
                        ))
                    } else {
                        self.tell(message)
                    }
                }
                Ok(Outcome::Saved(path, rev, purpose)) => {
                    self.autosave_at = Instant::now();
                    self.auto_revision = Some(rev);
                    if let SavePurpose::Manual(after) = purpose {
                        self.tell(format!("Saved {} with embedded media.", path.display()));
                        self.path = Some(path);
                        self.session.saved = Some(rev);
                        if self.session.dirty() || self.recording() {
                            self.warn("The earlier version was saved. Save your newer changes before leaving.");
                        } else if let Some(intent) = after {
                            self.perform(intent);
                        }
                    }
                }
                Ok(Outcome::Instrument(draft, revision, sound)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Instrument import cancelled.");
                    } else if revision != self.session.rev {
                        self.warn("The project changed while loading the instrument. Choose the samples again.");
                    } else {
                        let existing = self.session.p.sampled.contains_key(&sound)
                            && self.session.p.offline_count() == draft.offline_count();
                        let result = if existing {
                            Ok(0)
                        } else {
                            self.session.transaction(|p| {
                                *p = draft;
                                Ok(0)
                            })
                        };
                        if self.result(result).is_some() {
                            self.tell(format!("{} selected. Try the sound, then apply it to a pattern or extract a melody.",crate::instrument::name(&sound)));
                            self.sound = sound;
                        }
                    }
                }
                Ok(Outcome::Imported(items)) => self.imported(items),
                Ok(Outcome::Decoded(draft, revision, id, count)) => {
                    if self.session.rev != revision {
                        self.warn("The project changed during import. Import again to keep your latest edits.");
                    } else {
                        let result = self.session.transaction(|p| {
                            *p = draft;
                            Ok(id)
                        });
                        if let Some(id) = self.result(result) {
                            if crate::beats::Grid::read(&self.session.p, id).is_ok() {
                                self.open_beat(id);
                            } else {
                                self.edit(id);
                            }
                            self.tell(format!("{} added. Drag from Blocks to Arrange. Song tempo and source files are unchanged.",super::ui::plural(count,"block")));
                        }
                    }
                }
                Ok(Outcome::Timed(prepared, preview)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Time and pitch edit cancelled. Audio unchanged.");
                    } else if preview {
                        match prepared.audition(&self.session) {
                            Ok(b) => self.preview(b, None),
                            Err(e) => self.warn(e),
                        }
                    } else {
                        match prepared.command(&self.session) {
                            Ok(cmd) => {
                                self.session.end_gesture();
                                if self.apply(cmd).is_some() {
                                    self.tell("Time and pitch updated. Undo restores the previous settings. The recording is intact.")
                                }
                            }
                            Err(e) => self.warn(e),
                        }
                    }
                }
                Ok(Outcome::Comparison(project, rev, score, message)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Comparison cancelled. The source is unchanged.")
                    } else if project != self.session.p.id
                        || rev != self.session.rev
                        || self.recording()
                    {
                        self.warn("The session changed. Preview the selection again.")
                    } else {
                        self.stop(false);
                        self.play_preview(*score, 0);
                        if self.silent || self.active() {
                            self.tell(message)
                        }
                    }
                }
                Ok(Outcome::Reduced(prepared, message)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Noise reduction cancelled. Audio unchanged.")
                    } else if self.recording() {
                        self.warn("Finish recording before applying noise reduction.")
                    } else {
                        let result = prepared.apply(&mut self.session);
                        if self.result(result).is_some() {
                            self.stop(false);
                            self.tell(message);
                        }
                    }
                }
                Ok(Outcome::Wired(route, result)) => self.timing_result(route, result),
                Ok(Outcome::Located(found)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Search cancelled. Selection and audio unchanged.")
                    } else if let Some(candidate) = found {
                        self.show_candidate(candidate)
                    } else {
                        self.tell("No isolated click found here. To repair by hand, select up to 3 ms of audio.")
                    }
                }
                Ok(Outcome::RangePreview(prepared, side, region)) => {
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Preview cancelled. Audio unchanged.")
                    } else {
                        match prepared.command(&self.session) {
                            Ok(Command::Edit(b)) => {
                                let count = self.session.p.media[b.source().unwrap()].channels;
                                let cut = crate::repair::preview(&b, count, side, region, false);
                                self.preview(cut, None);
                            }
                            Ok(_) => self.warn("Select a recording to preview a repair."),
                            Err(e) => self.warn(e),
                        }
                    }
                }
                Ok(Outcome::Repaired(prepared)) => {
                    // Cancel can arrive between the final sample and delivery.
                    if job.abort.load(Ordering::Acquire) {
                        self.tell("Repair cancelled. Audio unchanged.");
                    } else {
                        let message = prepared.message.clone();
                        match prepared.command(&self.session) {
                            Ok(cmd) => {
                                self.session.end_gesture();
                                if self.apply(cmd).is_some() {
                                    self.tell(message)
                                }
                            }
                            Err(e) => self.warn(e),
                        }
                    }
                }
                Ok(Outcome::Pattern(block)) => {
                    let n = block.notes_ref().len();
                    if let Some(id) = self.apply(Command::Create(block)) {
                        self.edit(id);
                        self.tell(format!(
                            "{n} editable notes extracted. The original take stays in Blocks."
                        ))
                    }
                }
                Ok(Outcome::Measured(state, scope, reading)) => {
                    self.master_check = Some((state, scope, reading));
                    if self.current_check().is_some() {
                        self.tell("Master measured before dither. All levels are unchanged.")
                    } else {
                        self.warn(
                            "The mix changed during measurement. Check the current master again.",
                        );
                    }
                }
                Ok(Outcome::Finished(message)) => self.tell(message),
                Ok(Outcome::Rescued(path)) => {
                    self.held_take = None;
                    self.discard_pending = false;
                    self.tell(format!(
                        "Original take saved to {}. Import the WAV to use it in a new project.",
                        path.display()
                    ))
                }
                Ok(Outcome::Relink(hash, a)) => {
                    let r = self.session.transaction(|p| {
                        p.media.insert(hash.clone(), a);
                        Ok(0)
                    });
                    if self.result(r).is_some() {
                        self.peaks = Peaks::default();
                        self.wave.detail = Default::default();
                        self.path = None;
                        self.tell(
                            "Source verified and restored. Use Save As to create a repaired file.",
                        )
                    }
                }
            }
        }
        if self.job.is_none() {
            if let Some((path, purpose)) = self.waiting_save.take() {
                self.write_session(path, purpose);
            }
        }
        if !self.silent
            && self.session.dirty()
            && self.held_take.is_none()
            && self.auto_revision != Some(self.session.state)
            && self.path.is_some()
            && self.job.is_none()
            && !self.recording()
            && self.intent.is_none()
            && self.session.p.offline_count() == 0
            && self.autosave_at.elapsed() >= Duration::from_secs(60)
        {
            self.autosave_at = Instant::now();
            self.save(false, true)
        }
    }
    pub(super) fn request(&mut self, intent: Intent) {
        // A close gesture is a request to stop listening. Preserve a partial
        // take first, before showing any save or recovery question.
        if self.recording() && matches!(intent, Intent::Close) {
            self.stop(true);
        }
        if self.held_take.is_some() {
            self.warn("Save or discard the take still in memory before leaving.");
            return;
        }
        if self.busy() || self.recording() {
            self.warn("Finish the current operation before leaving.");
            return;
        }
        self.stop(true);
        if self.session.dirty() {
            self.intent = Some(intent)
        } else {
            self.perform(intent)
        }
    }
    fn new_document(&mut self) {
        // Listening belongs to this window. A song must never unmute it.
        let silent = self.silent;
        let listen = std::mem::take(&mut self.listen);
        let workspace = std::mem::take(&mut self.workspace);
        *self = Self {
            page: workspace.layout.docked,
            workspace,
            silent,
            listen,
            ..Self::new()
        };
    }
    pub(super) fn perform(&mut self, intent: Intent) {
        self.intent = None;
        if self.silent {
            return;
        }
        match intent {
            Intent::New => self.new_document(),
            Intent::Close => self.closing = true,
            Intent::Open => {
                if let Some(path) = pick_open(
                    "Tracknest session or recovery",
                    &["nest", "tracknest", "looproom", "bak", "autosave"],
                ) {
                    self.load_path(path, false)
                }
            }
            Intent::Midi => {
                if let Some(path) = pick_open("Standard MIDI", &["mid", "midi"]) {
                    self.load_path(path, true)
                }
            }
        }
    }
    pub fn load_path(&mut self, path: PathBuf, midi: bool) {
        if self.recording() {
            return;
        }
        self.launch("Opening session", false, false, move |_| {
            if midi {
                let p = formats::read_midi(&path)?;
                let msg =
                    "Imported MIDI notes and tempos. Choose instruments in Create, then Save As.";
                return Ok(Outcome::Loaded(p, None, msg.into()));
            }
            let project = match storage::read_project(&path)? {
                storage::ReadResult::Current(p) => *p,
                storage::ReadResult::Future(n) => return Ok(Outcome::NewerProject(n)),
            };
            let recovery = path
                .extension()
                .is_none_or(|v| !v.eq_ignore_ascii_case("nest"));
            let legacy = project.opened_from.is_none()
                || path.extension().is_some_and(|v| {
                    v.eq_ignore_ascii_case("tracknest") || v.eq_ignore_ascii_case("looproom")
                });
            let msg = if legacy {
                "Legacy session imported. Save As a new .nest project.".into()
            } else if recovery {
                "Recovery opened. Save As a new project.".into()
            } else if storage::pending_recovery(&project, &path) {
                concat!(
                    "An unreviewed autosave is protected. ",
                    "Open its .autosave file or Save As to resume autosaving."
                )
                .into()
            } else if let Some((_, v)) = project
                .opened_from
                .as_ref()
                .filter(|(_, n)| *n < storage::LATEST)
            {
                format!("Opened format {v}. Edits requiring a newer format will use Save As.")
            } else {
                "Project opened.".into()
            };
            Ok(Outcome::Loaded(
                project,
                (!legacy && !recovery).then_some(path),
                msg,
            ))
        })
    }
    pub(super) fn save(&mut self, as_new: bool, auto: bool) {
        let purpose = if auto {
            SavePurpose::Recovery
        } else {
            SavePurpose::Manual(None)
        };
        self.choose_save(as_new, purpose);
    }
    pub(super) fn save_first(&mut self, intent: Intent) {
        self.intent = None;
        self.choose_save(false, SavePurpose::Manual(Some(intent)));
    }
    fn choose_save(&mut self, as_new: bool, purpose: SavePurpose) {
        if self.silent || self.recording() || self.busy() {
            return;
        }
        let option = if matches!(purpose, SavePurpose::Recovery) {
            Ok(self.path.as_deref().map(storage::autosave_path))
        } else if let Some((_, to)) = self
            .path
            .as_deref()
            .and_then(|file| storage::upgrade_at(&self.session.p, file))
        {
            pick_save(&format!("{} (format {to})", self.session.p.name), "nest")
        } else if as_new || self.path.is_none() {
            pick_save(&self.session.p.name, "nest")
        } else {
            Ok(self.path.clone())
        };
        self.finish_choice(option, purpose);
    }
    fn finish_choice(&mut self, choice: Result<Option<PathBuf>>, purpose: SavePurpose) {
        let option = match choice {
            Ok(path) => path,
            Err(e) => {
                self.warn(e);
                return;
            }
        };
        let Some(path) = option else {
            if matches!(purpose, SavePurpose::Manual(Some(_))) {
                self.tell("Save cancelled. Your edits are still open.");
            }
            return;
        };
        if self.job.as_ref().is_some_and(|job| job.background) {
            if matches!(purpose, SavePurpose::Manual(_)) {
                self.waiting_save = Some((path, purpose));
                self.tell("Finishing autosave before saving your latest changes.");
            }
            return;
        }
        self.write_session(path, purpose);
    }
    fn write_session(&mut self, path: PathBuf, purpose: SavePurpose) {
        let rev = self.session.state;
        let p = self.session.p.clone();
        let auto = matches!(purpose, SavePurpose::Recovery);
        self.launch(
            if auto {
                "Autosaving"
            } else {
                "Verifying saved session"
            },
            auto,
            true,
            move |cancel| {
                storage::save_checked(&p, &path, cancel)?;
                Ok(Outcome::Saved(path, rev, purpose))
            },
        )
    }
    pub(super) fn pick_instrument(&mut self) {
        if self.silent || self.recording() || self.job.is_some() {
            return;
        }
        #[cfg(windows)]
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Select pitched WAVs, e.g. Piano 60.wav and Piano 64.wav")
            .add_filter("Keyed samples", &["wav"])
            .pick_files()
        {
            self.import_instrument(paths)
        }
    }
    pub(super) fn import_instrument(&mut self, paths: Vec<PathBuf>) {
        if self.recording() || paths.is_empty() || self.job.is_some() {
            return;
        }
        self.stop(false);
        let mut draft = self.session.p.clone();
        let rev = self.session.rev;
        self.launch("Loading sampled instrument", false, true, move |cancel| {
            let sound = crate::instrument::load(&mut draft, &paths, cancel)?;
            Ok(Outcome::Instrument(draft, rev, sound))
        });
    }
    pub(super) fn pick_audio(&mut self) {
        if self.silent || self.recording() {
            return;
        }
        #[cfg(windows)]
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter("Audio", crate::decode::EXTENSIONS)
            .add_filter("MIDI patterns", &["mid", "midi"])
            .pick_files()
        {
            self.import_files(paths);
        }
    }
    pub(super) fn pick_midi_blocks(&mut self) {
        if self.silent || self.recording() {
            return;
        }
        if let Some(path) = pick_open("MIDI patterns", &["mid", "midi"]) {
            self.import_files(vec![path]);
        }
    }
    pub(crate) fn import_files(&mut self, paths: Vec<PathBuf>) {
        if self.recording() || paths.is_empty() {
            return;
        }
        self.stop(false);
        let mut draft = self.session.p.clone();
        let revision = self.session.rev;
        self.launch("Reading blocks", false, true, move |cancel| {
            let mut count = 0;
            let mut id = 0;
            for path in paths {
                if cancel.load(Ordering::Acquire) {
                    return Err("Import cancelled".into());
                }
                if path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi")
                }) {
                    let added = crate::midi::import_blocks(&path, &mut draft, cancel)?;
                    id = *added.last().ok_or("No MIDI patterns found")?;
                    count += added.len();
                } else {
                    let a = crate::decode::read(&path, cancel)?;
                    id = draft.add_audio_checked(stem(&path), a, cancel)?;
                    count += 1;
                }
            }
            if cancel.load(Ordering::Acquire) {
                return Err("Import cancelled".into());
            }
            Ok(Outcome::Decoded(draft, revision, id, count))
        })
    }
    pub(super) fn restore(&mut self) {
        if self.silent || self.recording() {
            return;
        }
        let Some(path) = pick_open("Original audio", crate::decode::EXTENSIONS) else {
            return;
        };
        let missing = self
            .session
            .p
            .media
            .iter()
            .filter(|(_, a)| matches!(a.data, Content::Offline))
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        self.launch("Checking source identity", false, true, move |cancel| {
            let a = crate::decode::read(&path, cancel)?;
            let hash = a.hash()?;
            if !missing.contains(&hash) {
                return Err(
                    "This file does not match a missing source. No recording was replaced.".into(),
                );
            }
            Ok(Outcome::Relink(hash, a))
        })
    }

    pub(super) fn noise_compare(
        &mut self,
        plan: crate::noise::Plan,
        range: std::ops::Range<u64>,
        signal: crate::noise::Signal,
    ) {
        use crate::noise::Signal;
        let (project, rev) = (self.session.p.id, self.session.rev);
        let message = match signal {
            Signal::Original => "Original input before other edits.",
            Signal::Reduced => "Proposed reduction only. The recording is unchanged.",
            Signal::Removed => {
                "The part that would be removed. Lower the depth if you hear the melody."
            }
            Signal::Render => return,
        };
        self.launch("Preparing a noise comparison", false, true, move |stop| {
            let audio = plan.preview(range, signal, stop)?;
            let mut score = Project::new();
            score.master_db = -6.;
            let b = score.add_audio_checked("Comparison", audio, stop)?;
            let t = score.add_track(0, "Preview")?;
            score.place(t, b, 0)?;
            score.refresh_locks(&Project::new());
            Ok(Outcome::Comparison(project, rev, Box::new(score), message))
        })
    }
    pub(super) fn noise_apply(&mut self, plan: crate::noise::Plan, message: &'static str) {
        self.launch("Preparing the full recording", false, true, move |stop| {
            plan.run(stop)
                .map(|v| Outcome::Reduced(Box::new(v), message))
        })
    }
    pub(super) fn time_pitch_action(
        &mut self,
        id: Id,
        settings: crate::elastic::Settings,
        preview: bool,
    ) {
        if self.recording() {
            self.warn("Finish recording before changing time or pitch.");
            return;
        }
        let plan = match crate::elastic::Plan::new(&self.session, id, settings) {
            Ok(v) => v,
            Err(e) => {
                self.warn(e);
                return;
            }
        };
        self.launch(
            if preview {
                "Preparing a preview"
            } else {
                "Preparing time and pitch"
            },
            false,
            true,
            move |cancel| {
                plan.run(cancel)
                    .map(|prepared| Outcome::Timed(prepared, preview))
            },
        )
    }
    pub(super) fn find_click(
        &mut self,
        id: Id,
        side: Option<usize>,
        range: std::ops::Range<u64>,
        skip_first_left: bool,
    ) {
        let Some(search) = self.checked(crate::repair::ClickSearch::new(
            &self.session,
            id,
            side,
            range,
        )) else {
            return;
        };
        self.launch("Looking for an isolated click", false, true, move |stop| {
            search.resume(stop, skip_first_left).map(Outcome::Located)
        })
    }
    pub(super) fn preview_click(
        &mut self,
        id: Id,
        side: Option<usize>,
        range: std::ops::Range<u64>,
        context: std::ops::Range<u64>,
    ) {
        use crate::repair::{Action, Plan};
        let Some(plan) = self.checked(Plan::new(&self.session, id, side, range, Action::HealClick))
        else {
            return;
        };
        self.launch(
            "Preparing a click repair preview",
            false,
            true,
            move |stop| {
                plan.run(stop)
                    .map(|x| Outcome::RangePreview(x, side, context))
            },
        )
    }
    pub(super) fn correct_phrase(
        &mut self,
        plan: crate::correction::Plan,
        preview: Option<std::ops::Range<u64>>,
        side: Option<usize>,
    ) {
        self.launch(
            "Preparing the selected phrase",
            false,
            true,
            move |cancel| {
                let edit = plan.run(cancel)?;
                Ok(match preview {
                    Some(range) => Outcome::RangePreview(edit, side, range),
                    None => Outcome::Repaired(edit),
                })
            },
        );
    }
    pub(super) fn repair_input(
        &mut self,
        id: Id,
        side: Option<usize>,
        selection: std::ops::Range<u64>,
        what: crate::repair::Action,
    ) {
        use crate::repair::{Action, Plan};
        let plan = match Plan::new(&self.session, id, side, selection, what) {
            Ok(v) => v,
            Err(e) => {
                self.warn(e);
                return;
            }
        };
        let title = match what {
            Action::HealClick => "Repairing the selected click",
            Action::Reverse => "Reversing source range",
            Action::Normalize(_) => "Measuring sample peak",
            Action::RemoveDc => "Measuring DC offset",
            Action::ResetInput => "Restoring source samples",
        };
        self.launch(title, false, true, move |cancel| {
            plan.run(cancel).map(Outcome::Repaired)
        });
    }
    pub(super) fn extract(&mut self) {
        let Some(block) = self.session.p.blocks.get(&self.focus) else {
            return;
        };
        if !block.is_audio() {
            return;
        }
        let id = block.id;
        let mut name = block.name.clone();
        name.push_str(" melody");
        let at = self.view.at + self.view.cursor;
        let p = self.session.p.clone();
        let sound = self.sound.clone();
        let step = if self.grid.snap_pitch {
            self.grid.step
        } else {
            1
        };
        self.launch("Listening for one melody", false, true, move |cancel| {
            let mut block = capture::analyse_block(&p, id, at, &sound, step, cancel)?;
            if cancel.load(Ordering::Acquire) {
                return Err("Analysis cancelled. Original audio kept.".into());
            }
            block.name = name;
            Ok(Outcome::Pattern(block))
        })
    }
    pub(super) fn bounce(&mut self) {
        let Some(c) = self
            .selected()
            .first()
            .and_then(|id| self.session.p.clip(*id))
            .cloned()
        else {
            return;
        };
        let p = self.session.p.clone();
        let c = self.view.resolve(&p, &c);
        let name = format!("{} bounce", p.blocks[&c.block].name);
        let tail = if self.tail { p.tail_frames() } else { 0 };
        self.launch("Bouncing to a new audio block", false, false, move |_| {
            let a = formats::bounce(&p, &c, tail)?;
            Ok(Outcome::Imported(vec![(name, a)]))
        })
    }
    pub(super) fn save_held_take(&mut self) {
        if self.silent || self.job.is_some() || self.held_take.is_none() {
            return;
        }
        let result = pick_save("Recovered take", "wav");
        self.rescue_to(result)
    }
    pub(super) fn rescue_to(&mut self, path: Result<Option<PathBuf>>) {
        self.discard_pending = false;
        let Some(held) = self.held_take.as_ref() else {
            return;
        };
        let audio = held.audio.clone();
        match path {
            Err(e) => self.warn(e),
            Ok(None) => self.warn("Save cancelled. The take is still in memory."),
            Ok(Some(path)) => self.launch("Verifying original take", false, true, move |cancel| {
                formats::rescue_wave(&audio, &path, cancel)?;
                Ok(Outcome::Rescued(path))
            }),
        }
    }
    pub(super) fn check_master(&mut self) {
        if self.recording() {
            return;
        }
        let p = self.session.p.clone();
        let state = self.session.state;
        let scope = self.master_scope();
        self.launch("Checking master", false, true, move |cancel| {
            let reading = match scope {
                (Some(span), tail) => formats::measure_range(&p, span, tail, cancel)?,
                (None, tail) => formats::measure_master(&p, tail, cancel)?,
            };
            Ok(Outcome::Measured(state, scope, reading))
        });
    }
    pub(crate) fn current_check(&self) -> Option<formats::MasterCheck> {
        self.master_check
            .as_ref()
            .filter(|(state, scope, _)| {
                *state == self.session.state && *scope == self.master_scope()
            })
            .map(|(_, _, m)| m.clone())
    }
    pub(super) fn export(&mut self) {
        if self.silent || self.recording() {
            return;
        }
        let mut name = self.session.p.name.clone();
        if self.delivery.range.is_some() && self.render_mode != ExportKind::Midi {
            name.push_str(" - excerpt");
        }
        let file = match self.render_mode.extension() {
            Some(ext) => match pick_save(&name, ext) {
                Ok(path) => path,
                Err(e) => {
                    self.warn(e);
                    return;
                }
            },
            None => {
                let label = self.folder_name.trim();
                if label.is_empty()
                    || label == "."
                    || label == ".."
                    || label.ends_with('.')
                    || label.contains(['/', '\\', ':', '<', '>', '|', '?', '*', '"'])
                {
                    self.warn("Choose a simple name for the new folder.");
                    return;
                }
                #[cfg(windows)]
                let folder = rfd::FileDialog::new()
                    .set_title("Choose the parent folder")
                    .pick_folder();
                #[cfg(not(windows))]
                let folder: Option<PathBuf> = None;
                folder.map(|f| f.join(label))
            }
        };
        let Some(path) = file else { return };
        self.export_to(path)
    }
    /// Shared with the interaction checks after a destination is chosen.
    pub(crate) fn export_to(&mut self, path: PathBuf) {
        if self.recording() {
            return;
        }
        let mode = self.render_mode;
        let literal_keys = self.delivery.literal_keys;
        let (items, span, tail) = match mode {
            ExportKind::Audio(o @ (Output::Blocks | Output::Explode)) => {
                let selection = match self.item_scope(o) {
                    Ok(s) => s,
                    Err(e) => {
                        self.warn(e);
                        return;
                    }
                };
                (
                    selection,
                    None,
                    if self.tail {
                        self.session.p.tail_frames()
                    } else {
                        0
                    },
                )
            }
            ExportKind::Audio(_) => {
                let (span, tail) = self.master_scope();
                (None, span, tail)
            }
            ExportKind::Midi => (None, None, 0),
        };
        let p = self.session.p.clone();
        self.launch(
            "Rendering locally",
            false,
            mode != ExportKind::Midi,
            move |cancel| {
                let summary = match mode {
                    ExportKind::Midi => {
                        if literal_keys {
                            formats::write_midi(&p, &path)?;
                        } else {
                            crate::midi::write_drum_midi(&p, &path)?;
                        }
                        format!("MIDI notes and tempo exported to {}", path.display())
                    }
                    ExportKind::Audio(output) => {
                        let result = if let Some((paths, unmute)) = items {
                            formats::export_selected(
                                &p, &path, output, &paths, unmute, tail, cancel,
                            )?
                        } else if let Some(w) = span {
                            formats::export_range(&p, &path, output, w, tail, cancel)?
                        } else {
                            formats::export(&p, &path, output, tail, cancel)?
                        };
                        format!(
                            "{} file(s) written to {} · sample peak {:.1} dBFS",
                            result.files,
                            path.display(),
                            crate::render::db(result.peak)
                        )
                    }
                };
                Ok(Outcome::Finished(summary))
            },
        )
    }
}

#[cfg(test)]
impl crate::check::Rig {
    /// Exercise the desktop Save shortcut on a known test project. Do not
    /// open a picker or depend on unrelated background waveform work.
    pub(crate) fn save_known_path_shortcut(&mut self) {
        assert!(self.app.silent && self.app.path.is_some() && !self.app.active());
        assert!(!self.file_job_pending());
        self.app.silent = false;
        crate::check::key(self, egui::Key::S, egui::Modifiers::COMMAND);
        self.app.silent = true;
    }
    pub(crate) fn file_job_pending(&self) -> bool {
        self.app.job.is_some() || self.app.waiting_save.is_some()
    }
}

#[cfg(test)]
mod format_checks {
    use super::*;

    #[test]
    fn dropping_midi_creates_unplaced_patterns_and_never_replaces_the_singers_tempo() {
        let mut p = Project::new();
        p.tempos[0].bpm = 150000;
        p.tempos.push(Tempo {
            at: PPQ * 2,
            bpm: 75000,
        });
        for (name, key) in [("Pulse", 36), ("Answer", 62)] {
            let b = p.add(Block::notes(
                name,
                "soft-keys",
                BAR,
                vec![Note::new(key, PPQ, PPQ)],
            ));
            let t = p.add_track(0, name).unwrap();
            p.place(t, b, 0).unwrap();
        }
        let dir = crate::scratch::dir("midi-blocks");
        let path = dir.join("Song.mid");
        formats::write_midi(&p, &path).unwrap();
        let mut rig = crate::check::Rig::new(1280., 770.);
        rig.app
            .session
            .apply(Command::Tempo { at: 0, bpm: 101000 })
            .unwrap();
        let vocal = rig
            .app
            .session
            .transaction(|p| {
                let block = p.add_audio("Dry line", Asset::mono(vec![0.25; 48000], RATE)?)?;
                let t = p.add_track(0, "Dry voice")?;
                p.place(t, block, BAR)
            })
            .unwrap();
        let before = rig.app.session.p.clone();
        let hash = before.blocks[&before.clip(vocal).unwrap().block]
            .source()
            .unwrap()
            .to_owned();
        rig.drop_files(vec![path]).unwrap();
        let song = &rig.app.session.p;
        assert_eq!(song.blocks.len(), 3, "{}", rig.app.notice());
        assert_eq!(song.id, before.id);
        assert_eq!(song.tracks, before.tracks);
        assert_eq!(song.tempos, before.tempos);
        assert_eq!(song.media[&hash].frames, 48000);
        assert_eq!(
            song.blocks
                .values()
                .filter(|b| song.uses(b.id) == 0)
                .count(),
            2
        );
        for b in song.blocks.values().filter(|b| !b.is_audio()) {
            assert_eq!(b.notes_ref()[0].at, PPQ);
        }
        let new_id = rig.app.focus();
        assert!(rig.app.session.undo());
        assert_eq!(rig.app.session.p.blocks, before.blocks);
        assert!(rig.app.session.redo());
        assert!(rig.app.session.p.blocks.contains_key(&new_id));
        let target = dir.join("Voice and backing.nest");
        storage::save(&rig.app.session.p, &target).unwrap();
        let p = storage::open(&target).unwrap();
        assert_eq!(p.blocks, rig.app.session.p.blocks);
        assert_eq!(p.tempos, before.tempos);
    }
    #[test]
    fn save_after_undo_marks_the_restored_content_clean_and_keeps_redo() {
        let mut rig = crate::check::Rig::new(1200., 720.);
        let dir = crate::scratch::dir("save-after-undo");
        let path = dir.join("Vocal project.nest");
        rig.app.path = Some(path.clone());
        rig.app
            .session
            .apply(Command::Name("First take".into()))
            .unwrap();
        rig.app
            .session
            .apply(Command::Name("Double".into()))
            .unwrap();
        rig.app.session.undo();
        // A specified project path skips the chooser. No audio action is issued.
        rig.app.silent = false;
        rig.app.save(false, false);
        rig.app.silent = true;
        rig.await_job().unwrap();
        assert!(!rig.app.session.dirty(), "{}", rig.app.notice());
        assert_eq!(storage::open(&path).unwrap().name, "First take");
        assert!(rig.app.session.redo() && rig.app.session.dirty());
        assert!(rig.app.session.undo() && !rig.app.session.dirty());
        rig.app
            .session
            .apply(Command::Name("Replacement".into()))
            .unwrap();
        assert!(rig.app.session.dirty() && !rig.app.session.can_redo());
        assert_eq!(storage::open(&path).unwrap().name, "First take");
    }

    #[test]
    fn compact_export_switches_real_file_filters_and_file_menu_keeps_midi_actions_distinct() {
        let mut r = crate::check::Rig::new(980., 640.);
        r.frame(vec![]);
        r.frame(vec![]);
        r.press("file-menu").unwrap();
        let a = r.hit("midi-session").unwrap();
        let b = r.hit("midi-blocks").unwrap();
        assert!(!a.intersects(b) && b.top() > a.bottom());
        r.press("midi-blocks").unwrap();
        assert!(r.app.session.p.blocks.is_empty() && !r.app.active());
        r.press("page-Export").unwrap();
        for (name, ext) in [
            ("export-flac", Some("flac")),
            ("export-stems", None),
            ("export-wav", Some("wav")),
            ("export-parts", None),
            ("export-midi", Some("mid")),
            ("export-blocks", None),
            ("export-float", Some("wav")),
            ("export-flac", Some("flac")),
        ] {
            let button = r.hit(name).unwrap();
            assert!(
                button.bottom() < 610. && button.left() > 0. && button.right() < 980.,
                "{name} {button:?}"
            );
            r.press(name).unwrap();
            assert_eq!(r.app.render_mode.extension(), ext, "{name}");
            assert!(r.hit("export-destination").unwrap().bottom() < 610.);
        }
        assert_eq!(r.app.render_mode, ExportKind::Audio(Output::Flac));
        assert!(!r.app.active());
    }
    fn correlate(a: &[f32], b: &[f32], mark: usize) -> (i32, f64) {
        let left = mark - 96;
        let end = mark + 544;
        let unit = &a[left..end];
        let energy = unit.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
        let mut best = (0, -1.);
        for lag in -2304..=2304 {
            let start = (left as i32 + lag) as usize;
            let other = &b[start..start + unit.len()];
            let mut dot = 0.;
            let mut e = 0.;
            for (&x, &y) in unit.iter().zip(other) {
                dot += f64::from(x) * f64::from(y);
                e += f64::from(y) * f64::from(y);
            }
            if e > 1e-9 {
                let score = dot / (e * energy).sqrt();
                if score > best.1 {
                    best = (lag, score);
                }
            }
        }
        best
    }

    #[test]
    #[ignore = "Requires FFmpeg with libmp3lame and private synthetic scratch space"]
    fn cue_alignment_after_gapless_mp3_save_and_stem_export() {
        let dir = PathBuf::from(std::env::var_os("TRACKNEST_FORMATCHK").unwrap());
        let wav = dir.join("Cues.wav");
        let mp3 = dir.join("Cues.mp3");
        let mut writer = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        let marks = [12000usize, 468000usize];
        for i in 0..480000usize {
            let mut s = 0.;
            for &start in &marks {
                if (start..start + 480).contains(&i) {
                    let t = (i - start) as f64 / 480.;
                    let phase = std::f64::consts::TAU * (4. * t + 45. * t * t);
                    s = 0.62 * phase.sin() * (std::f64::consts::PI * t).sin().powi(2);
                }
            }
            writer.write_sample((s * 8388607.) as i32).unwrap();
        }
        writer.finalize().unwrap();
        let result = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(&wav)
            .args([
                "-codec:a",
                "libmp3lame",
                "-q:a",
                "2",
                "-write_xing",
                "1",
                "-n",
            ])
            .arg(&mp3)
            .status()
            .unwrap();
        assert!(result.success() && fs_has_xing(&mp3));
        let mut rig = crate::check::Rig::new(1366., 768.);
        rig.app.import_files(vec![wav, mp3]);
        rig.await_job().unwrap();
        let s = &mut rig.app.session;
        let blocks = s.p.blocks.keys().copied().collect::<Vec<_>>();
        assert_eq!(blocks.len(), 2);
        let mut ids = vec![];
        for (i, b) in blocks.into_iter().enumerate() {
            let t = s
                .apply(Command::Track {
                    scope: 0,
                    name: format!("Cues {i}"),
                })
                .unwrap();
            ids.push(t);
            s.apply(Command::Place {
                track: t,
                block: b,
                at: BAR + 2 * PPQ,
            })
            .unwrap();
        }
        s.apply(Command::Tempo {
            at: BAR,
            bpm: 120000,
        })
        .unwrap();
        let file = dir.join("Alignment.nest");
        storage::save(&s.p, &file).unwrap();
        let p = storage::open(&file).unwrap();
        let stems = dir.join("Aligned");
        let stats = formats::export(&p, &stems, Output::Stems, 0, &AtomicBool::new(false)).unwrap();
        assert_eq!(stats.frames, 660000);
        let read = |i: usize| {
            let path = stems.join(format!("track-{:03}-{}.wav", i + 1, ids[i]));
            hound::WavReader::open(path)
                .unwrap()
                .into_samples::<f32>()
                .step_by(2)
                .map(|f| f.unwrap())
                .collect::<Vec<_>>()
        };
        let a = read(0);
        let b = read(1);
        let early = correlate(&a, &b, 180000 + marks[0]);
        let late = correlate(&a, &b, 180000 + marks[1]);
        let drift = late.0 - early.0;
        eprintln!("Gapless VBR MP3 vs WAV in reopened stems. Early {early:?}, late {late:?}, drift {drift} frames.");
        assert!(early.1 > 0.95 && late.1 > 0.95);
        assert!(early.0.abs() <= 1 && late.0.abs() <= 1 && drift.abs() <= 1);
        // Verify the oracle also detects a known constant shift and accumulating drift.
        let mut delayed = b.clone();
        delayed.rotate_right(37);
        delayed[400000..].rotate_right(11);
        assert_eq!(correlate(&a, &delayed, 192000).0, 37);
        assert_eq!(correlate(&a, &delayed, 648000).0, 48);
    }
    fn fs_has_xing(path: &Path) -> bool {
        std::fs::read(path)
            .unwrap()
            .windows(4)
            .any(|w| w == b"Xing")
    }
    #[test]
    #[ignore = "Requires only the original tones generated by packaging/check-audio.ps1"]
    fn native_import_reads_standard_formats() {
        let dir = PathBuf::from(std::env::var_os("TRACKNEST_FORMATCHK").unwrap());
        for ext in ["wav", "mp3", "flac", "ogg", "aiff", "m4a"] {
            let mut app = Studio::silent();
            app.import_files(vec![dir.join(format!("Reference tone.{ext}"))]);
            let start = Instant::now();
            while app.working() {
                app.poll_job();
                assert!(start.elapsed() < Duration::from_secs(15));
                std::thread::yield_now();
            }
            assert!(!app.active() && app.session.p.tracks.is_empty());
            assert_eq!(
                app.session.p.blocks.len(),
                1,
                "{ext} import failed: {}",
                app.notice()
            );
            let a = app.session.p.media.values().next().unwrap();
            assert_eq!((a.rate, a.channels), (44100, 2));
            assert_eq!(a.frames, 44100, "{ext} must trim decoder padding");
            let mut reader = a.reader().unwrap();
            let mut peak = [0f32; 2];
            let mut crossings = [0usize; 2];
            let mut previous = [0f32; 2];
            for i in 3000..36075 {
                let sample = reader.get(i).unwrap();
                for ch in 0..2 {
                    peak[ch] = peak[ch].max(sample[ch].abs());
                    if previous[ch] < 0. && sample[ch] >= 0. {
                        crossings[ch] += 1;
                    }
                }
                previous = sample;
            }
            assert!(
                crossings[0].abs_diff(330) < 4 && crossings[1].abs_diff(495) < 4,
                "{ext}: {crossings:?}"
            );
            assert!(
                (peak[0] - 0.4).abs() < 0.07 && (peak[1] - 0.2).abs() < 0.04,
                "{ext} gains {peak:?}"
            );
            let doc = dir.join(format!("{ext}.nest"));
            storage::save(&app.session.p, &doc).unwrap();
            let p = storage::open(&doc).unwrap();
            assert_eq!(p.offline_count(), 0);
            assert_eq!(p.blocks, app.session.p.blocks);
            eprintln!("Verified {ext} / {} frames / 44.1 kHz stereo / {crossings:?} crossings / {peak:?} peaks",a.frames);
        }
    }
}

#[cfg(test)]
mod master_checks {
    use super::*;
    use crate::check::Rig;
    fn signal(len: usize, value: impl Fn(usize) -> f32) -> Project {
        let mut p = Project::new();
        p.master_db = 0.;
        let source = Asset::pcm((0..len).map(|i| [value(i); 2]).collect(), RATE, 2).unwrap();
        let b = p.add_audio("Synthetic stereo line", source).unwrap();
        let track = p.add_track(0, "Original").unwrap();
        p.place(track, b, 0).unwrap();
        p.refresh_locks(&Project::new());
        p
    }

    #[test]
    fn one_khz_stereo_tone_is_minus_23_lufs_while_intersample_overs_are_visible() {
        let cancel = AtomicBool::new(false);
        let amp = 10.0f32.powf(-23. / 20.);
        let p = signal(48000 * 3, |i| {
            amp * (std::f32::consts::TAU * (i % 48) as f32 / 48.).sin()
        });
        let a = formats::measure_master(&p, 0, &cancel).unwrap();
        assert_eq!(a.frames, 144000);
        assert!((a.lufs.unwrap() + 23.).abs() < 0.1, "{a:?}");
        assert!((a.sample_dbfs.unwrap() + 23.).abs() < 0.002, "{a:?}");
        assert!((a.true_dbtp.unwrap() + 23.).abs() < 0.15, "{a:?}");
        let p = signal(48007, |i| if i % 4 < 2 { 0.8 } else { -0.8 });
        let b = formats::measure_master(&p, 0, &cancel).unwrap();
        assert!(
            b.sample_dbfs.unwrap() < -1.9 && b.true_dbtp.unwrap() > 0.2,
            "{b:?}"
        );
        let last = signal(2501, |i| if i == 2500 { 0.81 } else { 0. });
        let c = formats::measure_master(&last, 0, &cancel).unwrap();
        assert!(c.lufs.is_none() && c.true_dbtp.unwrap() >= c.sample_dbfs.unwrap());
        let quiet = signal(48000, |_| 0.);
        let d = formats::measure_master(&quiet, 0, &cancel).unwrap();
        assert!(d.lufs.is_none() && d.sample_dbfs.is_none() && d.true_dbtp.is_none());
        assert!(formats::measure_master(&quiet, 0, &AtomicBool::new(true))
            .unwrap_err()
            .contains("cancelled"));
    }

    #[test]
    fn waveform_finds_a_single_late_stereo_peak_and_jumps_to_the_matching_song_tick() {
        let mut r = Rig::new(980., 640.);
        let mut p = signal(120073, |i| {
            if i == 105008 {
                -1.2
            } else if i == 51997 {
                1.1
            } else {
                0.
            }
        });
        p.tempos.push(Tempo {
            at: 2 * PPQ,
            bpm: 120000,
        });
        assert_eq!(p.frame(2 * PPQ), 60000);
        assert!(p.tick(51997) < 2 * PPQ && p.tick(105008) > 2 * PPQ);
        let tick = p.tick(105008);
        let tracks = p.tracks.clone();
        r.app.session = Session::from_project(p);
        r.frame(vec![]);
        r.frame(vec![]);
        r.press("page-Export").unwrap();
        r.press("export-flac").unwrap();
        r.press("export-tail").unwrap();
        r.press("check-master").unwrap();
        r.await_job().unwrap();
        let m = r.app.current_check().unwrap();
        assert_eq!(m.peak_frame, Some(105008));
        assert_eq!(m.first_clip, Some(51997));
        assert!(m.overview.len() <= 2048);
        let i = 105008 * m.overview.len() / 120073;
        assert!(m.overview[i][0] < -1.1);
        assert!(r.hit("export-destination").unwrap().bottom() < 610.);
        let wave = r.hit("master-waveform").unwrap();
        assert!(wave.height() >= 44.);
        r.press("master-peak").unwrap();
        assert_eq!(r.app.page, Page::Arrange);
        assert_eq!(r.app.cursor(), tick);
        assert_eq!(r.app.session.p.tracks, tracks);
        assert!(!r.app.session.dirty() && !r.app.active());
        r.press("page-Export").unwrap();
        r.press("master-first-clip").unwrap();
        assert_eq!(r.app.cursor(), r.app.session.p.tick(51997));
        r.press("page-Export").unwrap();
        r.press("master-waveform").unwrap();
        assert!(r.app.cursor().abs_diff(r.app.session.p.tick(60036)) < 5);
    }

    #[test]
    fn compact_check_measures_the_selected_tail_refreshes_and_never_opens_audio_or_edits() {
        let mut r = Rig::new(980., 640.);
        r.app.session =
            Session::from_project(signal(48000, |i| if i % 49 < 11 { 0.6 } else { -0.2 }));
        let before = r.app.session.p.clone();
        r.frame(vec![]);
        r.frame(vec![]);
        r.press("page-Export").unwrap();
        r.press("export-flac").unwrap();
        assert!(r.app.current_check().is_none());
        r.press("check-master").unwrap();
        r.await_job().unwrap();
        let m = r.app.current_check().unwrap();
        assert_eq!(m.frames, 144000);
        assert!(!r.app.active() && !r.app.session.dirty());
        assert_eq!(r.app.session.p.tracks, before.tracks);
        assert_eq!(r.app.session.p.master_db, before.master_db);
        assert!(r.hit("export-destination").unwrap().bottom() < 610.);
        r.press("export-tail").unwrap();
        assert!(r.app.current_check().is_none());
        r.press("check-master").unwrap();
        r.await_job().unwrap();
        assert_eq!(r.app.current_check().unwrap().frames, 48000);
        r.app
            .session
            .apply(Command::Master {
                db: -5.,
                return_db: -6.,
            })
            .unwrap();
        assert!(r.app.current_check().is_none());
        r.app.session.undo();
        assert_eq!(r.app.current_check().unwrap().frames, 48000);
        r.press("export-stems").unwrap();
        assert!(r.hit("check-master").is_err());
        assert!(!r.app.active());
    }
}

#[cfg(test)]
mod leave_tests {
    use super::*;
    use crate::check::Rig;
    use egui::{Event, Key, Modifiers};

    #[test]
    fn suggestion_is_a_safe_basename_and_preserves_dots_and_unicode() {
        assert_eq!(suggested_name("Verse 2.1", "nest"), "Verse 2.1.nest");
        assert_eq!(suggested_name("  Night.夏.NEST ", "nest"), "Night.夏.nest");
        assert_eq!(suggested_name("CON.notes", "wav"), "_CON.notes.wav");
        assert_eq!(suggested_name("lpt²", "flac"), "_lpt².flac");
        assert_eq!(suggested_name(" .. ", "nest"), "Untitled.nest");
        let input = "C:\\Mix/2026:*?<>|\"play\0";
        let name = suggested_name(input, "mid");
        assert!(!name.contains(['\\', '/', ':', '*', '?', '<', '>', '|', '"', '\0']));
        assert!(name.ends_with(".mid") && name.contains("play"));
        assert!(
            suggested_name(&"🌱".repeat(300), "nest")
                .encode_utf16()
                .count()
                < 255
        );
    }
    #[test]
    fn preserve_dotted_names_and_refuse_an_unconfirmed_collision() {
        let dir = crate::scratch::dir("names");
        let dotted = dir.join("Song.2");
        let target = dir.join("Song.2.nest");
        assert_eq!(
            chosen_path(Some(dotted.clone()), "nest").unwrap().unwrap(),
            target
        );
        std::fs::write(&target, b"Original").unwrap();
        assert!(chosen_path(Some(dotted), "nest").is_err());
        assert_eq!(std::fs::read(target).unwrap(), b"Original");
        let path = dir.join("Take.WAV");
        assert_eq!(chosen_path(Some(path.clone()), "wav").unwrap(), Some(path));
    }
    #[test]
    fn cancelled_or_conflicting_save_never_resumes_the_previous_action() {
        let (_temp, mut r, path) = current(Intent::New);
        let before = std::fs::read(&path).unwrap();
        let original_id = r.app.session.p.id;
        for choice in [chosen_path(None, "nest"), Err("File name conflict".into())] {
            r.app.intent = None;
            r.app
                .finish_choice(choice, SavePurpose::Manual(Some(Intent::New)));
            r.frame(vec![]);
            assert!(r.app.session.dirty() && !r.app.closing && !r.app.working());
            assert_eq!(r.app.session.p.id, original_id);
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        assert!(r.app.warning && r.app.notice().contains("conflict"));
    }

    #[test]
    fn a_newer_edit_after_the_worker_snapshot_keeps_the_window_open() {
        let (_temp, mut r, path) = current(Intent::Close);
        r.app.intent = None;
        r.app
            .write_session(path.clone(), SavePurpose::Manual(Some(Intent::Close)));
        r.app
            .session
            .apply(Command::Name("After the snapshot".into()))
            .unwrap();
        r.app.silent = false;
        r.await_job().unwrap();
        assert!(r.app.session.dirty() && !r.app.closing && r.app.warning);
        assert_eq!(r.app.session.p.name, "After the snapshot");
        assert_eq!(storage::open(&path).unwrap().name, "Keep this take");
    }

    fn current(intent: Intent) -> (crate::scratch::Scratch, Rig, PathBuf) {
        let mut r = Rig::new(980., 640.);
        let dir = crate::scratch::dir("leave");
        let path = dir.join("My chorus 2.nest");
        storage::save(&r.app.session.p, &path).unwrap();
        r.app.path = Some(path.clone());
        r.app
            .session
            .apply(Command::Name("Keep this take".into()))
            .unwrap();
        r.app.request(intent);
        for _ in 0..4 {
            r.frame(vec![]);
        }
        assert!(r.app.intent.is_some() && !r.app.active());
        (dir, r, path)
    }

    fn save_first(r: &mut Rig) {
        // The tested foreground branch has a known path and cannot open a dialog.
        assert!(r.app.path.is_some() && matches!(r.app.intent, Some(Intent::New | Intent::Close)));
        let target = r.hit("save-first").unwrap().center();
        r.app.silent = false;
        r.click(target);
        r.await_job().unwrap();
        r.app.silent = true;
    }

    #[test]
    fn save_first_finishes_the_requested_new_session_or_close_only_after_verification() {
        for intent in [Intent::New, Intent::Close] {
            let (_temp, mut r, path) = current(intent);
            let before = r.app.session.p.id;
            save_first(&mut r);
            let saved = storage::open(&path).unwrap();
            assert_eq!(saved.id, before);
            assert_eq!(saved.name, "Keep this take");
            assert_eq!(
                storage::open(&storage::backup_path(&path)).unwrap().id,
                before
            );
            assert!(r.app.intent.is_none() && !r.app.active());
            if matches!(intent, Intent::New) {
                assert_ne!(
                    r.app.session.p.id, before,
                    "New was dropped after Save first"
                );
                assert!(r.app.path.is_none() && !r.app.session.dirty());
            } else {
                assert!(r.app.closing, "Close was dropped after Save first");
            }
        }
    }

    #[test]
    fn escape_keeps_the_current_take_without_writing_or_discarding_it() {
        let (_temp, mut r, path) = current(Intent::Close);
        let original = std::fs::read(&path).unwrap();
        r.frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(r.app.intent.is_none(), "Escape should keep editing");
        assert!(r.app.session.dirty() && !r.app.closing && !r.app.working());
        assert_eq!(r.app.session.p.name, "Keep this take");
        assert_eq!(std::fs::read(path).unwrap(), original);
    }

    #[test]
    fn a_stale_save_must_never_continue_or_destroy_the_other_window() {
        let (_temp, mut r, path) = current(Intent::Close);
        let mut other = storage::open(&path).unwrap();
        other.name = "Other window".into();
        storage::save(&other, &path).unwrap();
        let newer = std::fs::read(&path).unwrap();
        let backup = std::fs::read(storage::backup_path(&path)).unwrap();
        save_first(&mut r);
        assert!(!r.app.closing && r.app.session.dirty() && r.app.warning);
        assert!(r.app.notice().contains("Save As"));
        assert_eq!(r.app.session.p.name, "Keep this take");
        assert_eq!(std::fs::read(&path).unwrap(), newer);
        assert_eq!(std::fs::read(storage::backup_path(&path)).unwrap(), backup);
    }

    #[test]
    fn a_manual_save_queued_behind_autosave_keeps_the_latest_draft() {
        let (_temp, mut r, path) = current(Intent::Close);
        r.app.intent = None;
        r.app.silent = false;
        r.app.save(false, true);
        assert!(r.app.job.as_ref().unwrap().background);
        r.app
            .session
            .apply(Command::Name("Later edit".into()))
            .unwrap();
        r.app.save(false, false);
        r.await_job().unwrap();
        r.app.silent = true;
        assert_eq!(storage::open(&path).unwrap().name, "Later edit");
        assert_eq!(
            storage::open(&storage::autosave_path(&path)).unwrap().name,
            "Keep this take"
        );
        assert!(!r.app.session.dirty() && !r.app.closing);
    }
}

#[cfg(test)]
mod late_repair {
    use super::*;
    use crate::repair::Action;
    #[test]
    fn a_late_cancel_or_an_intervening_change_discards_a_prepared_repair() {
        for cancel in [false, true] {
            let mut s = Studio::silent();
            let id = s
                .session
                .p
                .add_audio("Take", Asset::mono(vec![0.1; 2400], RATE).unwrap())
                .unwrap();
            let before = s.session.p.blocks[&id].clone();
            s.repair_input(id, Some(0), 0..2400, Action::Reverse);
            let job = s.job.as_ref().unwrap();
            let time = Instant::now();
            while !job.task.is_finished() {
                assert!(time.elapsed() < Duration::from_secs(5));
                thread::yield_now();
            }
            if cancel {
                job.abort.store(true, Ordering::Release);
            } else {
                s.session.apply(Command::Name("New state".into())).unwrap();
            }
            let rev = s.session.rev;
            s.poll_job();
            assert!(s.job.is_none());
            assert_eq!(s.session.rev, rev);
            assert_eq!(s.session.p.blocks[&id], before);
            assert!(s
                .notice()
                .contains(if cancel { "cancelled" } else { "changed" }));
        }
    }
}
