//! Single in-process edit surface. Untrusted callers never choose their grant.
use crate::project::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Track {
        scope: Id,
        name: String,
    },
    TrackName {
        track: Id,
        name: String,
    },
    Name(String),
    Tempo {
        at: u64,
        bpm: u32,
    },
    RemoveTempo(u64),
    /// Move the whole song forward explicitly, including all absolute
    /// starts. Preserve the original first tempo at the end of the intro.
    OpeningBars {
        bars: u64,
    },
    Key {
        tonic: u8,
        minor: bool,
    },
    Create(Block),
    Beat(crate::beats::Edit),
    ClipEdge(crate::edges::Edit),
    Region(crate::regions::Edit),
    CompDraft(crate::comp_drafts::Edit),
    Comp(crate::comp::Comp),
    Edit(Block),
    Channels {
        block: Id,
        action: crate::channels::Action,
    },
    Place {
        track: Id,
        block: Id,
        at: u64,
    },
    /// Add an audio placement on a new song track. Both positions are
    /// project frames. A nonzero trim explicitly omits part of the start.
    PlaceAudio {
        block: Id,
        frame: u64,
        trim: u64,
    },
    /// Change only the absolute start of a song-level audio placement.
    AudioStart {
        clip: Id,
        frame: u64,
    },
    Move {
        clip: Id,
        track: Id,
        at: u64,
    },
    Copy {
        clip: Id,
        deep: bool,
        at: u64,
    },
    Adjust(Placement),
    Delete(Id),
    Replace {
        clip: Id,
        block: Id,
    },
    Group {
        clips: Vec<Id>,
        name: String,
    },
    Automate {
        strip: Id,
        parameter: crate::automation::Parameter,
        #[serde(with = "crate::automation::values")]
        curve: crate::automation::Curve,
    },
    Volume {
        track: Id,
        value: crate::automation::Volume,
    },
    Mix {
        track: Id,
        value: Mix,
    },
    Effects(crate::effects::Settings),
    Master {
        db: f32,
        return_db: f32,
    },
    /// Insert a stereo bus between song strips and their common destination.
    Bus {
        name: String,
        inputs: Vec<Id>,
    },
    /// None routes to the master. Only top-level tracks and buses can be routed.
    Route {
        strip: Id,
        bus: Option<Id>,
    },
    RemoveBus(Id),
    RemoveTrack(Id),
    Batch(Vec<Command>),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub version: u32,
    pub project: Id,
    pub revision: u64,
    pub request: Id,
    pub command: Command,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    View,
    Edit,
}

pub struct Session {
    pub p: Project,
    pub rev: u64,
    pub saved: Option<u64>,
    // Undo restores a content state, not an old command revision. A stale
    // automation call remains stale even when the title becomes clean again.
    pub(crate) state: u64,
    undo: VecDeque<(Project, u64)>,
    gesture: Option<bool>,
    redo: Vec<(Project, u64)>,
    receipts: VecDeque<(Id, Vec<u8>, Id)>,
}
impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}
impl Session {
    pub fn new() -> Self {
        Self::from_project(Project::new())
    }
    pub fn from_project(p: Project) -> Self {
        Self {
            p,
            rev: 0,
            saved: Some(0),
            state: 0,
            undo: VecDeque::new(),
            gesture: None,
            redo: vec![],
            receipts: VecDeque::new(),
        }
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.state)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub(crate) fn begin_gesture(&mut self) {
        self.gesture = Some(false)
    }
    pub(crate) fn end_gesture(&mut self) {
        self.gesture = None
    }
    pub fn undo(&mut self) -> bool {
        self.end_gesture();
        let Some((mut old, state)) = self.undo.pop_back() else {
            return false;
        };
        old.next = old.next.max(self.p.next);
        self.redo.push((
            std::mem::replace(&mut self.p, old),
            std::mem::replace(&mut self.state, state),
        ));
        self.rev += 1;
        true
    }
    pub fn redo(&mut self) -> bool {
        self.end_gesture();
        let Some((mut future, state)) = self.redo.pop() else {
            return false;
        };
        future.next = future.next.max(self.p.next);
        self.undo.push_back((
            std::mem::replace(&mut self.p, future),
            std::mem::replace(&mut self.state, state),
        ));
        self.rev += 1;
        true
    }
    pub fn dispatch(&mut self, r: &Request, grant: Grant) -> Result<Id> {
        if r.version != 1 || r.project != self.p.id || grant != Grant::Edit {
            return Err("Unsupported command, wrong project or insufficient grant".into());
        }
        let bytes = serde_json::to_vec(&r).map_err(err)?;
        if bytes.len() > 1024 * 1024 {
            return Err("Command too large".into());
        }
        if let Some((_, prior, id)) = self.receipts.iter().find(|x| x.0 == r.request) {
            return if *prior == bytes {
                Ok(*id)
            } else {
                Err("Request ID conflict".into())
            };
        }
        if r.revision != self.rev {
            return Err(format!("Revision conflict, current {}", self.rev));
        }
        let id = self.apply(r.command.clone())?;
        if self.receipts.len() >= 64 {
            self.receipts.pop_front();
        }
        self.receipts.push_back((r.request, bytes, id));
        Ok(id)
    }
    pub fn apply(&mut self, cmd: Command) -> Result<Id> {
        self.transaction(|p| execute(p, cmd, 0))
    }
    pub fn transaction(&mut self, edit: impl FnOnce(&mut Project) -> Result<Id>) -> Result<Id> {
        let mut draft = self.p.clone();
        let selected = edit(&mut draft)?;
        draft.validate()?;
        if !draft.pending_takes.is_empty() {
            let placed = draft
                .all_tracks()
                .flat_map(|t| t.clips.iter().map(|c| c.block))
                .collect::<BTreeSet<_>>();
            draft.pending_takes.retain(|id, _| !placed.contains(id));
        }
        draft.refresh_locks(&self.p);
        crate::storage::check_capacity(&draft)?;
        if self.gesture == Some(true) {
            self.p = draft;
        } else {
            if self.undo.len() >= 64 {
                self.undo.pop_front();
            }
            self.undo
                .push_back((std::mem::replace(&mut self.p, draft), self.state));
            if let Some(changed) = self.gesture.as_mut() {
                *changed = true
            }
        }
        self.redo.clear();
        self.rev += 1;
        self.state = self.rev;
        Ok(selected)
    }
}

impl Project {
    pub fn add_track(&mut self, scope: Id, name: impl Into<String>) -> Result<Id> {
        let id = self.alloc();
        self.tracks_in_mut(scope)?.push(Track::new(id, name));
        Ok(id)
    }
    pub fn add(&mut self, mut b: Block) -> Id {
        self.stamp(&mut b);
        let id = b.id;
        self.blocks.insert(id, b);
        id
    }
    pub fn place(&mut self, track: Id, block: Id, at: u64) -> Result<Id> {
        if !self.blocks.contains_key(&block) {
            return Err("Unknown block".into());
        }
        let id = self.alloc();
        self.track_mut(track)?
            .clips
            .push(Placement::new(id, block, at));
        Ok(id)
    }
    pub fn take_clip(&mut self, id: Id) -> Result<(Id, Placement)> {
        let t = self.owner(id).ok_or("Unknown clip")?.id;
        let track = self.track_mut(t)?;
        let index = track
            .clips
            .iter()
            .position(|c| c.id == id)
            .ok_or("Unknown clip")?;
        Ok((t, track.clips.remove(index)))
    }
}
fn execute(p: &mut Project, cmd: Command, depth: u8) -> Result<Id> {
    use Command::*;
    match cmd {
        Track { scope, name } => p.add_track(scope, name),
        TrackName { track, name } => {
            if let Some(bus) = p.bus_mut(track) {
                bus.name = name;
            } else {
                p.track_mut(track)?.name = name;
            }
            Ok(track)
        }
        Name(name) => {
            p.name = name;
            Ok(0)
        }
        Key { tonic, minor } => {
            p.tonic = tonic;
            p.minor = minor;
            Ok(0)
        }
        Tempo { at, bpm } => {
            if !(20_000..=400_000).contains(&bpm) {
                return Err("Tempo must be 20 to 400 BPM".into());
            }
            match p.tempos.binary_search_by_key(&at, |v| v.at) {
                Ok(i) => p.tempos[i].bpm = bpm,
                Err(i) => p.tempos.insert(i, crate::project::Tempo { at, bpm }),
            }
            Ok(0)
        }
        OpeningBars { bars } => crate::opening::insert(p, bars),
        RemoveTempo(at) => {
            if at == 0 {
                return Err("The initial tempo is required".into());
            }
            p.tempos.retain(|t| t.at != at);
            Ok(0)
        }
        Create(b) => Ok(p.add(b)),
        Beat(edit) => edit.apply(p),
        ClipEdge(edit) => edit.apply(p),
        Region(edit) => edit.apply(p),
        CompDraft(edit) => edit.apply(p),
        Comp(edit) => edit.apply(p),
        Channels { block, action } => crate::channels::derive(p, block, action),
        Edit(mut b) => {
            let id = b.id;
            let orig = p.blocks.get(&id).ok_or("Unknown block")?;
            if std::mem::discriminant(&orig.kind) != std::mem::discriminant(&b.kind) {
                return Err("Use Replace to change the block type".into());
            }
            if let Kind::Group { tracks } = &b.kind {
                if Some(tracks.as_slice()) != p.tracks_in(id) {
                    return Err("Edit group contents with track commands".into());
                }
            }
            if let Some(notes) = b.notes_mut() {
                for n in notes {
                    if n.id == 0 {
                        n.id = p.alloc()
                    }
                }
            }
            p.blocks.insert(id, b);
            Ok(id)
        }
        Place { track, block, at } => p.place(track, block, at),
        PlaceAudio { block, frame, trim } => {
            let source = p.blocks.get(&block).ok_or("Missing recording")?;
            let length = source.audio_frames(p).ok_or("Select an audio block")?;
            if frame > p.frame(END) || trim >= length {
                return Err(
                    "Choose a start within the song and leave at least one frame of audio.".into(),
                );
            }
            let track = p.add_track(0, source.name.clone())?;
            let id = p.place(track, block, p.tick(frame))?;
            let c = &mut p.track_mut(track)?.clips[0];
            c.offset = trim;
            c.locks.insert(String::new(), frame);
            Ok(id)
        }
        AudioStart { clip, frame } => {
            if frame > p.frame(END) {
                return Err("Start exceeds the timeline.".into());
            }
            let at = p.tick(frame);
            let c=p.tracks.iter_mut().flat_map(|t|&mut t.clips).find(|c|c.id==clip)
                .ok_or("Set exact timing on a song track. A shared group can have several start times.")?;
            if !p.blocks.get(&c.block).is_some_and(Block::is_audio) {
                return Err("Select an audio clip.".into());
            }
            c.at = at;
            c.locks.insert(String::new(), frame);
            Ok(clip)
        }
        Delete(id) => {
            p.take_clip(id)?;
            Ok(0)
        }
        Replace { clip, block } => {
            let (track, old) = p.take_clip(clip)?;
            let mut c = Placement::new(clip, block, old.at);
            c.gain = old.gain;
            c.pan = old.pan;
            c.mute = old.mute;
            if p.blocks.get(&old.block).is_some_and(Block::is_audio)
                && p.blocks.get(&block).is_some_and(Block::is_audio)
            {
                c.locks = old.locks;
            }
            p.track_mut(track)?.clips.push(c);
            Ok(clip)
        }
        Adjust(mut c) => {
            let (track, prior) = p.take_clip(c.id)?;
            if c.block != prior.block {
                return Err("Use Replace to change source".into());
            }
            c.locks = if prior.at == c.at {
                prior.locks
            } else {
                BTreeMap::new()
            };
            let id = c.id;
            p.track_mut(track)?.clips.push(c);
            Ok(id)
        }
        Move { clip, track, at } => {
            let (prev, mut c) = p.take_clip(clip)?;
            if p.scope_of(prev) != p.scope_of(track) {
                return Err("Move within the same arrangement".into());
            }
            if c.at != at {
                c.locks.clear();
            }
            c.at = at;
            p.track_mut(track)?.clips.push(c);
            Ok(clip)
        }
        Copy { clip, at, deep } => {
            let mut c = p.clip(clip).ok_or("Select a clip first")?.clone();
            let original = p.owner(clip).ok_or("Missing track")?.id;
            let mut ids = BTreeMap::new();
            let dest = if deep {
                let scope = p.scope_of(original).ok_or("Unknown track")?;
                let old_track = p.track(original).ok_or("Missing track")?;
                let mix = old_track.mix;
                let volume = old_track.volume.clone();
                let motion = old_track.motion.clone();
                c.block = p.fork(c.block, &mut ids)?;
                let b = p.blocks.get_mut(&c.block).ok_or("Missing copy")?;
                b.name.push_str(" copy");
                let name = b.name.clone();
                let dst = p.add_track(scope, name)?;
                let target = p.track_mut(dst)?;
                target.mix = mix;
                target.volume = volume;
                target.motion = motion;
                p.inherit_output(original, dst);
                dst
            } else {
                original
            };
            c.id = p.alloc();
            ids.insert(clip, c.id);
            if c.at == at {
                copy_anchors(p, &mut c, clip, &ids)
            } else {
                c.locks.clear();
            }
            c.at = at;
            let id = c.id;
            p.track_mut(dest)?.clips.push(c);
            Ok(id)
        }
        Automate {
            strip,
            parameter,
            curve,
        } => {
            if let Some(bus) = p.bus_mut(strip) {
                parameter.set(&mut bus.volume, &mut bus.motion, curve);
            } else {
                let track = p.track_mut(strip)?;
                parameter.set(&mut track.volume, &mut track.motion, curve);
            }
            Ok(strip)
        }
        Volume { track, value } => {
            p.track_mut(track)?.volume = value;
            Ok(track)
        }
        Mix { track, value } => {
            if let Some(bus) = p.bus_mut(track) {
                bus.mix = value;
            } else {
                p.track_mut(track)?.mix = value;
            }
            Ok(track)
        }
        Effects(settings) => {
            p.effects = settings;
            Ok(0)
        }
        Master { db, return_db } => {
            p.master_db = db;
            p.return_db = return_db;
            Ok(0)
        }
        Bus { name, inputs } => p.new_bus(name, inputs),
        Route { strip, bus } => p.route_to(strip, bus),
        RemoveBus(id) => p.remove_bus(id),
        RemoveTrack(id) => {
            let scope = p.scope_of(id).ok_or("Unknown track")?;
            p.tracks_in_mut(scope)?.retain(|t| t.id != id);
            p.disconnect(id);
            Ok(0)
        }
        Batch(commands) => {
            if depth > 0 || commands.is_empty() || commands.len() > 1024 {
                return Err("Provide 1 to 1024 non-nested edits".into());
            }
            // Absolute frame edits must observe earlier moves in the batch,
            // and a later move must intentionally reset its occurrence anchor.
            // Refresh inside the draft only. History still gets a single edit.
            let exact = commands.len() > 1
                && commands.iter().any(|command| {
                    matches!(
                        command,
                        Region(_)
                            | Tempo { .. }
                            | RemoveTempo(_)
                            | OpeningBars { .. }
                            | Comp(_)
                            | CompDraft(_)
                            | ClipEdge(crate::edges::Edit {
                                change: crate::edges::Change::AudioIn(_),
                                ..
                            })
                    )
                });
            let mut id = 0;
            for c in commands {
                let previous = exact.then(|| p.clone());
                id = execute(p, c, depth + 1)?;
                p.validate()?;
                if let Some(previous) = previous {
                    p.refresh_locks(&previous);
                }
            }
            Ok(id)
        }
        Group { clips, name } => group(p, clips, name),
    }
}
/// Copy only the occurrence paths rooted at the placement being forked.
/// Repeated groups carry different frame anchors for the same shared child.
fn copy_anchors(p: &mut Project, c: &mut Placement, original: Id, ids: &BTreeMap<Id, Id>) {
    let remap = |path: &str, require_original: bool| -> Option<String> {
        let mut seen = !require_original;
        let mut mapped = String::new();
        for segment in path.split('/').skip(1) {
            let id = segment.parse::<Id>().ok()?;
            seen |= id == original;
            mapped.push('/');
            mapped.push_str(&ids.get(&id).copied().unwrap_or(id).to_string());
        }
        seen.then_some(mapped)
    };
    c.locks = c
        .locks
        .iter()
        .filter_map(|(path, &frame)| Some((remap(path, false)?, frame)))
        .collect();
    for root in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
        let extra = root
            .locks
            .iter()
            .filter_map(|(path, &frame)| Some((remap(path, true)?, frame)))
            .collect::<Vec<_>>();
        root.locks.extend(extra);
    }
}
fn group(p: &mut Project, clips: Vec<Id>, name: String) -> Result<Id> {
    let ids: BTreeSet<_> = clips.into_iter().collect();
    let first = ids
        .first()
        .and_then(|&id| p.owner(id))
        .ok_or("Select one or more clips")?
        .id;
    let scope = p.scope_of(first).ok_or("Missing parent")?;
    let mut start = u64::MAX;
    let mut end = 0;
    let mut rows = vec![];
    let mut chosen = 0usize;
    let mut locks = BTreeMap::new();
    for t in p.tracks_in(scope).ok_or("Unknown group")? {
        let mut row = Track::new(0, t.name.clone());
        row.mix = t.mix;
        row.volume = t.volume.clone();
        row.motion = t.motion.clone();
        for c in t.clips.iter().filter(|c| ids.contains(&c.id)) {
            chosen += 1;
            let (a, b) = p.visible_ticks(c);
            start = start.min(a);
            end = end.max(b);
            let mut child = c.clone();
            child.at = a;
            for (path, frame) in &c.locks {
                locks.insert(format!("/{}{path}", c.id), *frame);
            }
            child.locks.clear();
            row.clips.push(child);
        }
        if !row.clips.is_empty() {
            if p.output(first) != p.output(t.id) {
                return Err("These tracks use different outputs. Route them together before grouping, or group them separately.".into());
            }
            rows.push(row)
        }
    }
    if chosen != ids.len() {
        return Err("Select clips from the same arrangement".into());
    }
    for row in &mut rows {
        row.id = p.alloc();
        row.volume = row.volume.region(start, end);
        row.motion = row.motion.region(start, end);
        for c in &mut row.clips {
            c.at -= start;
        }
    }
    for t in p.tracks_in_mut(scope)? {
        t.clips.retain(|c| !ids.contains(&c.id))
    }
    let block = p.add(Block {
        id: 0,
        name: name.clone(),
        length: end - start,
        kind: Kind::Group { tracks: rows },
    });
    let track = p.add_track(scope, name)?;
    let id = p.place(track, block, start)?;
    p.inherit_output(first, track);
    if scope == 0 {
        p.track_mut(track)?.clips[0].locks = locks;
    } else {
        // Child IDs are unique, but each occurrence of their containing
        // definition has its own absolute sample positions on a song root.
        // Insert the wrapper into every affected path before refreshing locks.
        for root in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            root.locks = std::mem::take(&mut root.locks)
                .into_iter()
                .map(|(mut path, frame)| {
                    let mut offset = 0;
                    for part in path.split('/').skip(1) {
                        if part.parse::<Id>().is_ok_and(|k| ids.contains(&k)) {
                            path.insert_str(offset, &format!("/{id}"));
                            break;
                        }
                        offset += part.len() + 1;
                    }
                    (path, frame)
                })
                .collect();
        }
    }
    Ok(id)
}

/// Compose Deep Copy and removal of the previous placement atomically.
/// The source definition and every other shared placement are retained.
impl Session {
    pub fn isolate(&mut self, clip: Id) -> Result<Id> {
        self.transaction(|p| {
            let at = p.clip(clip).ok_or("Unknown placement")?.at;
            let fork = execute(
                p,
                Command::Copy {
                    clip,
                    at,
                    deep: true,
                },
                0,
            )?;
            execute(p, Command::Delete(clip), 0)?;
            Ok(fork)
        })
    }
}
