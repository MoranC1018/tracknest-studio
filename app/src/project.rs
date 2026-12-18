//! Persistent musical identities are independent of track order and file paths.
pub use crate::playing::Playing;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
pub type Id = u64;
pub type Result<T> = std::result::Result<T, String>;
pub const PPQ: u64 = 960;
pub const BAR: u64 = 4 * PPQ;
pub const RATE: u32 = 48_000;
pub const END: u64 = BAR * 60_000;
pub const MAX_BLOCKS: usize = 20_000;
pub fn err(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Tempo {
    pub at: u64,
    pub bpm: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: Id,
    pub key: u8,
    pub at: u64,
    pub len: u64,
    pub velocity: f32,
    pub performance: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Playing::empty")]
    pub playing: Playing,
}
impl Note {
    pub fn new(key: u8, at: u64, len: u64) -> Self {
        Self {
            id: 0,
            key,
            at,
            len,
            velocity: 0.8,
            performance: None,
            playing: Playing::default(),
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Mix {
    pub db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub send: f32,
    #[serde(default, skip_serializing_if = "crate::effects::zero")]
    pub reverb: f32,
    #[serde(
        default,
        skip_serializing_if = "crate::effects::ChorusSettings::unchanged"
    )]
    pub chorus: crate::effects::ChorusSettings,
    #[serde(default, skip_serializing_if = "crate::effects::disabled")]
    pub eq_bypass: bool,
    #[serde(default, skip_serializing_if = "crate::effects::disabled")]
    pub compress_first: bool,
    pub polarity: bool,
    pub eq: [f32; 3],
    pub compression: bool,
    pub threshold: f32,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            db: 0.,
            pan: 0.,
            mute: false,
            solo: false,
            send: 0.,
            reverb: 0.,
            chorus: Default::default(),
            eq_bypass: false,
            compress_first: false,
            polarity: false,
            eq: [0.; 3],
            compression: false,
            threshold: -18.,
        }
    }
}
impl Mix {
    pub(crate) fn valid(&self) -> bool {
        (-90.0..=12.0).contains(&self.db)
            && (-1.0..=1.0).contains(&self.pan)
            && (0.0..=1.0).contains(&self.send)
            && (0.0..=1.0).contains(&self.reverb)
            && self.chorus.valid()
            && self.eq.iter().all(|v| (-18.0..=18.0).contains(v))
            && (-60.0..=0.0).contains(&self.threshold)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: Id,
    pub name: String,
    pub mix: Mix,
    #[serde(default, skip_serializing_if = "crate::automation::Volume::empty")]
    pub volume: crate::automation::Volume,
    #[serde(default, skip_serializing_if = "crate::automation::Motion::empty")]
    pub motion: crate::automation::Motion,
    pub clips: Vec<Placement>,
}
impl Track {
    pub fn new(id: Id, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            mix: Mix::default(),
            volume: Default::default(),
            motion: Default::default(),
            clips: vec![],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Placement {
    pub id: Id,
    pub block: Id,
    pub at: u64,
    /// Slice offset and length in project frames for audio, ticks for patterns.
    pub offset: u64,
    pub span: Option<u64>,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub fade_in: u32,
    pub fade_out: u32,
    #[serde(default, skip_serializing_if = "Playing::empty")]
    pub playing: Playing,
    /// Absolute frame locks keyed by the child placement path. Root audio uses the empty string.
    #[serde(default)]
    pub locks: BTreeMap<String, u64>,
}
impl Placement {
    pub fn child_locks(&self, prefix: &str) -> BTreeMap<String, u64> {
        self.locks
            .range(prefix.to_owned()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .filter_map(|(k, &v)| {
                k.strip_prefix(prefix)
                    .filter(|s| s.is_empty() || s.starts_with('/'))
                    .map(|s| (s.to_owned(), v))
            })
            .collect()
    }
    pub fn child(&self, c: &Placement) -> Placement {
        let mut result = c.clone();
        result.at += self.at;
        result.locks = self.child_locks(&format!("/{}", c.id));
        result
    }
    pub fn new(id: Id, block: Id, at: u64) -> Self {
        Self {
            id,
            block,
            at,
            offset: 0,
            span: None,
            gain: 0.,
            pan: 0.,
            mute: false,
            fade_in: 0,
            fade_out: 0,
            playing: Playing::default(),
            locks: BTreeMap::new(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum Kind {
    Notes {
        preset: String,
        #[serde(default, skip_serializing_if = "crate::instrument::straight")]
        strum_ms: i16,
        #[serde(default, skip_serializing_if = "Playing::empty")]
        playing: Playing,
        notes: Vec<Note>,
        source: Option<String>,
    },
    Audio {
        source: String,
        from: u64,
        to: u64,
        speed: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        elastic: Option<Arc<crate::elastic::Map>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reduction: Option<Arc<crate::noise::Layer>>,
        #[serde(default, skip_serializing_if = "crate::channels::Route::neutral")]
        channels: Arc<crate::channels::Route>,
    },
    Group {
        tracks: Vec<Track>,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Block {
    pub id: Id,
    pub name: String,
    pub length: u64,
    pub kind: Kind,
}
pub(crate) fn playback_frames(from: u64, to: u64, rate: u32, speed: f32, stretch: f64) -> u64 {
    let frames = (to.saturating_sub(from) as f64 * RATE as f64 * stretch
        / (rate as f64 * speed as f64))
        .round() as u64;
    // A final input sample at a high device rate can cover less than a
    // project frame. A nonempty slice must stay playable.
    frames.max(u64::from(to > from))
}
impl Block {
    pub fn notes(
        name: impl Into<String>,
        preset: impl Into<String>,
        length: u64,
        notes: Vec<Note>,
    ) -> Self {
        Self {
            id: 0,
            name: name.into(),
            length,
            kind: Kind::Notes {
                preset: preset.into(),
                strum_ms: 0,
                playing: Playing::default(),
                notes,
                source: None,
            },
        }
    }
    pub fn notes_ref(&self) -> &[Note] {
        match &self.kind {
            Kind::Notes { notes, .. } => notes,
            _ => &[],
        }
    }
    pub fn notes_mut(&mut self) -> Option<&mut Vec<Note>> {
        match &mut self.kind {
            Kind::Notes { notes, .. } => Some(notes),
            _ => None,
        }
    }
    pub fn is_audio(&self) -> bool {
        matches!(&self.kind, Kind::Audio { .. })
    }
    pub fn audio_frames(&self, p: &Project) -> Option<u64> {
        if let Kind::Audio {
            source,
            from,
            to,
            speed,
            ..
        } = &self.kind
        {
            let rate = p.media.get(source)?.rate;
            return Some(playback_frames(
                *from,
                *to,
                rate,
                *speed,
                self.time_pitch().length,
            ));
        }
        None
    }
    pub fn source(&self) -> Option<&str> {
        match &self.kind {
            Kind::Audio { source, .. } => Some(source),
            Kind::Notes { source, .. } => source.as_deref(),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Default)]
pub enum Content {
    #[default]
    Offline,
    Pcm(Arc<Vec<[f32; 2]>>),
    Indexed {
        file: Arc<std::fs::File>,
        offset: u64,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub frames: u64,
    pub rate: u32,
    pub channels: u16,
    #[serde(skip)]
    pub data: Content,
}
/// Original position of an unplaced song take, independent of device and tempo.
/// A new placement assumes responsibility for the time when it is added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TakeOrigin {
    pub frame: u64,
    pub source: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) regions: Vec<crate::regions::Region>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) comp_drafts: Vec<Arc<crate::comp_drafts::Saved>>,
    #[serde(default, skip_serializing_if = "crate::bus::Routing::empty")]
    pub(crate) routing: crate::bus::Routing,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) pending_takes: BTreeMap<Id, TakeOrigin>,
    pub id: Id,
    pub next: Id,
    pub name: String,
    pub tempos: Vec<Tempo>,
    pub blocks: BTreeMap<Id, Block>,
    pub tracks: Vec<Track>,
    pub media: BTreeMap<String, Asset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) sampled: BTreeMap<String, Arc<crate::instrument::Instrument>>,
    pub master_db: f32,
    pub return_db: f32,
    #[serde(default, skip_serializing_if = "crate::effects::Settings::unchanged")]
    pub effects: crate::effects::Settings,
    pub tonic: u8,
    pub minor: bool,
    #[serde(default)]
    pub legacy: bool,
    /// Only a recovery that this saved session already superseded may be rotated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) superseded_recovery: Option<[u8; 32]>,
    /// The actual native file we opened. Never serialize an absolute source path.
    #[serde(skip)]
    pub(crate) opened_from: Option<(std::path::PathBuf, u8)>,
    /// Shared across undo snapshots and save workers, separate for each open session.
    #[serde(skip)]
    pub(crate) revisions: Arc<std::sync::Mutex<BTreeMap<std::path::PathBuf, [u8; 32]>>>,
}
impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}
/// A clock tick can span many new sessions on Windows. Randomize the process
/// origin and reserve distinct nonzero IDs even across simultaneous creators.
/// Stored IDs are loaded as written. Identity is not a permission token.
fn new_project_id() -> Id {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock,
    };
    static NEXT: LazyLock<AtomicU64> = LazyLock::new(|| {
        let seed = RandomState::new().hash_one((std::process::id(), std::time::SystemTime::now()));
        AtomicU64::new(seed)
    });
    loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        if id != 0 {
            return id;
        }
    }
}
impl Project {
    pub fn new() -> Self {
        Self {
            id: new_project_id(),
            regions: vec![],
            comp_drafts: vec![],
            routing: Default::default(),
            next: 1,
            name: "Untitled".into(),
            tempos: vec![Tempo { at: 0, bpm: 96_000 }],
            blocks: BTreeMap::new(),
            tracks: vec![],
            media: BTreeMap::new(),
            sampled: BTreeMap::new(),
            master_db: -6.,
            return_db: -6.,
            effects: Default::default(),
            tonic: 0,
            minor: false,
            legacy: false,
            superseded_recovery: None,
            pending_takes: BTreeMap::new(),
            opened_from: None,
            revisions: Default::default(),
        }
    }
    pub fn alloc(&mut self) -> Id {
        let n = self.next;
        self.next = self.next.saturating_add(1);
        n
    }
    pub fn bpm(&self, tick: u64) -> f32 {
        self.tempos[self
            .tempos
            .partition_point(|p| p.at <= tick)
            .saturating_sub(1)]
        .bpm as f32
            / 1000.
    }
    pub fn frame(&self, tick: u64) -> u64 {
        let mut sum = 0.;
        for (i, p) in self.tempos.iter().enumerate() {
            if tick <= p.at {
                break;
            }
            let end = self.tempos.get(i + 1).map_or(tick, |n| n.at.min(tick));
            sum += (end - p.at) as f64 * (RATE as f64 * 60_000.) / (p.bpm as f64 * PPQ as f64);
        }
        sum.round() as u64
    }
    pub fn tick(&self, frame: u64) -> u64 {
        let mut rest = frame as f64;
        for (i, p) in self.tempos.iter().enumerate() {
            let fpt = RATE as f64 * 60_000. / (p.bpm as f64 * PPQ as f64);
            if let Some(next) = self.tempos.get(i + 1) {
                let len = (next.at - p.at) as f64 * fpt;
                if rest >= len {
                    rest -= len;
                    continue;
                }
            }
            return p.at.saturating_add((rest / fpt).round() as u64);
        }
        0
    }
    pub fn tracks_in(&self, scope: Id) -> Option<&[Track]> {
        if scope == 0 {
            return Some(&self.tracks);
        }
        match &self.blocks.get(&scope)?.kind {
            Kind::Group { tracks } => Some(tracks),
            _ => None,
        }
    }
    pub fn tracks_in_mut(&mut self, scope: Id) -> Result<&mut Vec<Track>> {
        if scope == 0 {
            return Ok(&mut self.tracks);
        }
        match &mut self.blocks.get_mut(&scope).ok_or("Unknown group")?.kind {
            Kind::Group { tracks } => Ok(tracks),
            _ => Err("Expected a group".into()),
        }
    }
    pub fn all_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().chain(
            self.blocks
                .values()
                .filter_map(|b| {
                    if let Kind::Group { tracks } = &b.kind {
                        Some(tracks)
                    } else {
                        None
                    }
                })
                .flatten(),
        )
    }
    pub fn scope_of(&self, track: Id) -> Option<Id> {
        if self.tracks.iter().any(|t| t.id == track) {
            return Some(0);
        }
        self.blocks.values().find_map(|b| match &b.kind {
            Kind::Group { tracks } if tracks.iter().any(|t| t.id == track) => Some(b.id),
            _ => None,
        })
    }
    pub fn track(&self, id: Id) -> Option<&Track> {
        self.all_tracks().find(|t| t.id == id)
    }
    pub fn track_mut(&mut self, id: Id) -> Result<&mut Track> {
        let scope = self.scope_of(id).ok_or("Unknown track")?;
        self.tracks_in_mut(scope)?
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| "Unknown track".into())
    }
    pub fn owner(&self, id: Id) -> Option<&Track> {
        self.all_tracks()
            .find(|t| t.clips.iter().any(|c| c.id == id))
    }
    pub fn clip(&self, id: Id) -> Option<&Placement> {
        self.owner(id)?.clips.iter().find(|c| c.id == id)
    }
    pub fn start(&self, c: &Placement) -> u64 {
        c.locks.get("").copied().unwrap_or_else(|| self.frame(c.at))
    }
    /// Resolve a child against its actual song occurrence, including the
    /// root instance's audio locks. A detached group has a musical origin only.
    pub fn resolve(&self, c: &Placement, at: u64, trail: &[Id]) -> Placement {
        let mut out = c.clone();
        out.at += at;
        if let Some((&root, branch)) = trail.split_first() {
            out.locks.clear();
            if let Some(parent) = self.clip(root) {
                let mut prefix = String::new();
                for id in branch.iter().chain([&c.id]) {
                    prefix.push('/');
                    prefix.push_str(&id.to_string());
                }
                out.locks = parent.child_locks(&prefix);
            }
        }
        out
    }
    /// The defined duration is a minimum for a group. Edits can extend its
    /// song occurrence, including time-locked audio crossing tempo boundaries.
    pub(crate) fn end_frame(
        &self,
        c: &Placement,
        at: u64,
        locks: &BTreeMap<String, u64>,
        path: &str,
    ) -> u64 {
        let b = &self.blocks[&c.block];
        if let Some(frames) = b.audio_frames(self) {
            let start = locks.get(path).copied().unwrap_or_else(|| self.frame(at));
            return start + c.span.unwrap_or(frames.saturating_sub(c.offset));
        }
        let mut end = self.frame(at + c.span.unwrap_or(b.length.saturating_sub(c.offset)));
        if let Kind::Group { tracks } = &b.kind {
            for child in tracks.iter().flat_map(|t| &t.clips) {
                end = end.max(self.end_frame(
                    child,
                    at + child.at,
                    locks,
                    &format!("{path}/{}", child.id),
                ));
            }
        }
        end
    }
    /// Last exclusive arrangement frame before an optional effect tail.
    /// Includes silent and muted placements so aligned files keep their length.
    pub fn song_frames(&self) -> u64 {
        self.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| self.end_frame(c, c.at, &c.locks, ""))
            .max()
            .unwrap_or(0)
    }
    pub fn visible_ticks(&self, c: &Placement) -> (u64, u64) {
        let b = &self.blocks[&c.block];
        let start = if b.is_audio() {
            self.tick(self.start(c))
        } else {
            c.at
        };
        let frame = self.end_frame(c, c.at, &c.locks, "");
        let end = self.tick(frame);
        let ceil = end + u64::from(self.frame(end) < frame);
        (start, ceil.max(start + 1))
    }
    pub fn length(&self, scope: Id) -> u64 {
        self.length_in(scope, 0, &[])
    }
    pub fn length_in(&self, scope: Id, at: u64, trail: &[Id]) -> u64 {
        let max = self
            .tracks_in(scope)
            .unwrap_or_default()
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| {
                self.visible_ticks(&self.resolve(c, at, trail))
                    .1
                    .saturating_sub(at)
            })
            .max()
            .unwrap_or(0);
        max.max(self.blocks.get(&scope).map_or(0, |b| b.length))
    }
    pub fn uses(&self, id: Id) -> usize {
        self.usage().get(&id).copied().unwrap_or(0)
    }
    /// Count audible song placements, including children of repeated groups.
    pub fn usage(&self) -> BTreeMap<Id, usize> {
        let mut counts = BTreeMap::new();
        let mut scopes = vec![0];
        while let Some(scope) = scopes.pop() {
            for c in self
                .tracks_in(scope)
                .unwrap_or_default()
                .iter()
                .flat_map(|t| &t.clips)
            {
                *counts.entry(c.block).or_insert(0) += 1;
                if self.tracks_in(c.block).is_some() {
                    scopes.push(c.block);
                }
            }
        }
        counts
    }
    pub fn validate(&self) -> Result<()> {
        let mut seen = HashSet::new();
        let mut check = |id: Id| -> Result<()> {
            if id == 0 || id >= self.next || !seen.insert(id) {
                return Err("Missing or repeated object ID".into());
            }
            Ok(())
        };
        if self.id == 0
            || self.next > u64::MAX / 2
            || self.name.len() > 512
            || self.tonic > 11
            || self.tempos.first().map(|t| t.at) != Some(0)
            || self.tempos.len() > 4096
            || self.tempos.windows(2).any(|p| p[0].at >= p[1].at)
            || self
                .tempos
                .iter()
                .any(|p| p.at > END || !(20_000..=400_000).contains(&p.bpm))
            || !(-90.0..=12.0).contains(&self.master_db)
            || !(-90.0..=12.0).contains(&self.return_db)
            || self.blocks.len() > MAX_BLOCKS
            || self.tracks.len() > 256
        {
            return Err("Invalid title, tempo, level or project size".into());
        }
        if !self.effects.valid() {
            return Err("Invalid delay or reverb setting.".into());
        }
        if self.regions.len() > crate::regions::MAX_REGIONS {
            return Err("Too many named ranges.".into());
        }
        for region in &self.regions {
            check(region.id)?;
            region.check()?;
        }
        self.check_comp_drafts(&mut check)?;
        for (id, origin) in &self.pending_takes {
            if origin.frame > u64::from(RATE) * 86400 * 64
                || !self
                    .blocks
                    .get(id)
                    .is_some_and(|b| b.is_audio() && b.source() == Some(&origin.source))
            {
                return Err("The recorded take time or source is invalid.".into());
            }
        }
        for (k, a) in &self.media {
            if k.len() != 64
                || !k.bytes().all(|c| c.is_ascii_hexdigit())
                || !(8000..=192000).contains(&a.rate)
                || a.frames == 0
                || a.frames > u64::from(a.rate) * 86400
                || !(1..=2).contains(&a.channels)
            {
                return Err("Invalid media descriptor".into());
            }
        }
        for (id, map) in &self.sampled {
            map.check(self, id)?;
        }
        for (&k, b) in &self.blocks {
            check(k)?;
            if k != b.id
                || b.length == 0
                || b.length > END
                || b.name.len() > 512
                || b.source().is_some_and(|s| !self.media.contains_key(s))
            {
                return Err("Invalid block or missing source".into());
            }
            match &b.kind {
                Kind::Notes {
                    notes,
                    preset,
                    strum_ms,
                    playing,
                    ..
                } => {
                    if !playing.valid() {
                        return Err("Invalid pattern performance settings".into());
                    }
                    if !(-120..=120).contains(strum_ms) {
                        return Err("Chord spread must be between -120 and 120 ms.".into());
                    }
                    if looproom_instruments::preset(preset).is_none()
                        && !self.sampled.contains_key(preset)
                        && !matches!(
                            preset.as_str(),
                            "classic-lead"
                                | "classic-bass"
                                | "classic-keys"
                                | "classic-pluck"
                                | "classic-kit"
                        )
                    {
                        return Err("Unknown instrument preset".into());
                    }
                    if notes.len() > 250_000 {
                        return Err("Pattern is too dense".into());
                    }
                    for n in notes {
                        check(n.id)?;
                        if !n.playing.valid() {
                            return Err("Invalid note performance settings".into());
                        }
                        if n.key > 127
                            || n.len == 0
                            || n.at.saturating_add(n.len) > b.length
                            || !(0.0..=1.0).contains(&n.velocity)
                            || n.performance
                                .is_some_and(|p| p.iter().any(|v| !v.is_finite()))
                        {
                            return Err("Invalid note bounds or velocity".into());
                        }
                    }
                }
                Kind::Audio {
                    source,
                    from,
                    to,
                    speed,
                    elastic,
                    reduction,
                    channels,
                } => {
                    if let Some(noise) = reduction {
                        noise.validate(self, source)?;
                    }
                    if let Some(map) = elastic {
                        map.validate(source, &self.media[source])?;
                    }
                    channels.validate_source(&self.media[source], Some(source))?;
                    if from >= to
                        || *to > self.media[source].frames
                        || !(0.25..=4.0).contains(speed)
                    {
                        return Err("Invalid audio region".into());
                    }
                }
                Kind::Group { tracks } => {
                    if tracks.len() > 128 {
                        return Err("Group track limit reached".into());
                    }
                }
            }
        }
        self.check_routing(&mut check)?;
        for t in self.all_tracks() {
            check(t.id)?;
            t.motion.check()?;
            if !t.volume.valid() {
                return Err("Track volume needs up to 4096 ordered positions and levels between silence and 400%.".into());
            }
            if !t.mix.valid() || t.name.len() > 512 || t.clips.len() > 100_000 {
                return Err("Invalid track settings".into());
            }
            for c in &t.clips {
                check(c.id)?;
                let b = self
                    .blocks
                    .get(&c.block)
                    .ok_or("Missing block definition")?;
                let limit = b.audio_frames(self).unwrap_or(b.length);
                if !c.playing.valid()
                    || (!c.playing.empty() && !matches!(b.kind, Kind::Notes { .. }))
                {
                    return Err("Invalid clip performance settings".into());
                }
                if c.at > END
                    || c.offset >= limit
                    || c.span == Some(0)
                    || c.span.is_some_and(|s| s > limit - c.offset)
                    || !(-90.0..=24.0).contains(&c.gain)
                    || !(-1.0..=1.0).contains(&c.pan)
                    || c.locks.values().any(|v| *v > u64::from(RATE) * 86400 * 64)
                {
                    return Err("Clip exceeds its source or has invalid settings".into());
                }
            }
        }
        fn visit(
            p: &Project,
            id: Id,
            stack: &mut Vec<Id>,
            memo: &mut BTreeMap<Id, (usize, usize)>,
        ) -> Result<(usize, usize)> {
            if let Some(&v) = memo.get(&id) {
                return Ok(v);
            }
            if stack.contains(&id) || stack.len() >= 12 {
                return Err("A group cannot contain itself or exceed 12 levels".into());
            }
            stack.push(id);
            let mut count = 1;
            let mut depth = 1;
            if let Some(tracks) = p.tracks_in(id) {
                for c in tracks.iter().flat_map(|t| &t.clips) {
                    let (n, d) = visit(p, c.block, stack, memo)?;
                    count += n;
                    depth = depth.max(d + 1);
                    if count > 100_000 || depth > 12 {
                        return Err("Expanded arrangement is too large".into());
                    }
                }
            }
            stack.pop();
            memo.insert(id, (count, depth));
            Ok((count, depth))
        }
        let mut memo = BTreeMap::new();
        let mut stack = vec![];
        visit(self, 0, &mut stack, &mut memo)?;
        for &id in self.blocks.keys() {
            visit(self, id, &mut stack, &mut memo)?;
        }
        Ok(())
    }
    /// Locks are occurrence-specific even when several placements use the same group.
    fn audio_positions(&self, c: &Placement) -> BTreeMap<String, u64> {
        fn descend(p: &Project, id: Id, tick: u64, path: String, out: &mut BTreeMap<String, u64>) {
            let Some(b) = p.blocks.get(&id) else { return };
            match &b.kind {
                Kind::Audio { .. } => {
                    out.insert(path, tick);
                }
                Kind::Group { tracks } => {
                    for child in tracks.iter().flat_map(|t| &t.clips) {
                        descend(
                            p,
                            child.block,
                            tick + child.at,
                            format!("{path}/{}", child.id),
                            out,
                        );
                    }
                }
                _ => {}
            }
        }
        let mut out = BTreeMap::new();
        descend(self, c.block, c.at, String::new(), &mut out);
        out
    }
    pub fn refresh_locks(&mut self, old: &Project) {
        let mut changes = vec![];
        let prev: BTreeMap<_, _> = old
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| (c.id, c))
            .collect();
        for (ti, t) in self.tracks.iter().enumerate() {
            for (ci, c) in t.clips.iter().enumerate() {
                let previous = prev.get(&c.id).filter(|x| x.block == c.block);
                let old_positions = previous.map(|x| old.audio_positions(x)).unwrap_or_default();
                let mut locks = BTreeMap::new();
                for (path, at) in self.audio_positions(c) {
                    let prior = previous
                        .and_then(|x| x.locks.get(&path))
                        .copied()
                        .filter(|_| old_positions.get(&path) == Some(&at));
                    // A leading trim explicitly shifts each existing occurrence,
                    // including nested paths. Moves clear their locks, Adjust
                    // ignores user-supplied locks, and tempo edits keep prior time.
                    let exact = c.locks.get(&path).copied().filter(|frame| {
                        old.id == self.id
                            && previous.is_some_and(|x| {
                                (path.is_empty() || x.locks.contains_key(&path))
                                    && x.locks.get(&path) != Some(frame)
                            })
                    });
                    let anchor = exact
                        .or(prior)
                        .or_else(|| {
                            if !old_positions.contains_key(&path)
                                && (old.id == self.id || !path.is_empty())
                            {
                                c.locks.get(&path).copied()
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| self.frame(at));
                    locks.insert(path, anchor);
                }
                changes.push((ti, ci, locks));
            }
        }
        for (t, c, l) in changes {
            self.tracks[t].clips[c].locks = l;
        }
    }
    pub fn stamp(&mut self, block: &mut Block) {
        block.id = self.alloc();
        if let Some(notes) = block.notes_mut() {
            for n in notes {
                n.id = self.alloc()
            }
        }
    }
    pub fn fork(&mut self, block: Id, ids: &mut BTreeMap<Id, Id>) -> Result<Id> {
        if let Some(id) = ids.get(&block) {
            return Ok(*id);
        }
        let mut b = self
            .blocks
            .get(&block)
            .ok_or("Unknown source block")?
            .clone();
        self.stamp(&mut b);
        ids.insert(block, b.id);
        if let Kind::Group { tracks } = &mut b.kind {
            for t in tracks {
                t.id = self.alloc();
                for c in &mut t.clips {
                    let original = c.id;
                    c.id = self.alloc();
                    ids.insert(original, c.id);
                    c.block = self.fork(c.block, ids)?;
                    c.locks.clear()
                }
            }
        }
        let id = b.id;
        self.blocks.insert(id, b);
        Ok(id)
    }
}

#[cfg(test)]
mod project_identity_tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn parallel_new_projects_never_share_an_identity_or_depend_on_clock_resolution() {
        let barrier = Arc::new(Barrier::new(8));
        let writers = (0..8)
            .map(|_| {
                let start = barrier.clone();
                std::thread::spawn(move || {
                    start.wait();
                    (0..2048).map(|_| Project::new().id).collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        let ids = writers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<HashSet<_>>();
        assert!(!ids.contains(&0));
        assert_eq!(
            ids.len(),
            8 * 2048,
            "new sessions need different IDs even within one clock tick"
        );
    }
}
