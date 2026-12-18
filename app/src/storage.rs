//! Versions TRACKN02 through TRACKN26 use an eight-byte magic, u64 manifest length, SHA-256, UTF-8 manifest,
//! then native-rate little-endian PCM by sorted asset hash. No external paths.
use crate::{project::*, song};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
const MANIFEST_LIMIT: u64 = 32 * 1024 * 1024;
// Keep the save worker and the editing transaction on the same size limit.
// Stop the JSON encoder before it can allocate an arbitrarily large buffer.
struct Limited<W> {
    inner: W,
    remaining: usize,
}
impl<W: Write> Write for Limited<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.len() > self.remaining {
            return Err(std::io::Error::other("Project metadata exceeds 32 MiB. Use linked placements or fewer independent edits."));
        }
        let n = self.inner.write(buf)?;
        self.remaining -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
fn encode_manifest(p: &Project, out: impl Write, limit: usize) -> Result<()> {
    serde_json::to_writer(
        Limited {
            inner: out,
            remaining: limit,
        },
        p,
    )
    .map_err(err)
}

/// Most edits are far below the limit. Bound the serialized fields by their
/// collection lengths, worst-case JSON escaping and generous fixed fields.
/// Near the boundary, count the actual encoding without building a copy.
pub(crate) fn check_capacity(p: &Project) -> Result<()> {
    // A later save may have to reference a superseded recovery hash, and
    // undo preserves the largest allocated ID even if its edit is undone.
    const AVAILABLE: usize = MANIFEST_LIMIT as usize - 192;
    if manifest_bound(p) > AVAILABLE {
        encode_manifest(p, std::io::sink(), AVAILABLE)?;
    }
    Ok(())
}

fn manifest_bound(p: &Project) -> usize {
    use crate::automation::{Curve, Motion};
    let strip = |name: &str, volume: &Curve, motion: &Motion| {
        // Includes one optional output route and a static mixer strip.
        2048 + 6 * name.len()
            + 96 * (volume.points.len() + motion.pan.points.len() + motion.delay.points.len())
    };
    let mut bytes = 8192 + p.tempos.len() * 128 + p.pending_takes.len() * 256 + p.media.len() * 256;
    bytes += p.sampled.values().map(|s| s.bound()).sum::<usize>();
    for item in p.comp_drafts() {
        bytes += item.maximum_bytes();
    }
    for r in p.regions() {
        bytes += 256 + 6 * r.name.len();
    }
    for bus in p.buses() {
        bytes += strip(&bus.name, &bus.volume, &bus.motion);
    }
    for b in p.blocks.values() {
        bytes += 2048 + 6 * b.name.len();
        match &b.kind {
            Kind::Notes { notes, .. } => bytes += notes.len() * 384,
            Kind::Group { .. } => {}
            Kind::Audio {
                elastic,
                channels,
                reduction,
                ..
            } => {
                if reduction.is_some() {
                    bytes += 1024;
                }
                if let Some(map) = elastic {
                    bytes += map.maximum_bytes();
                }
                for input in &channels.inputs {
                    bytes += input.envelope.len() * 192
                        + input.curve.len() * 96
                        + input.repairs.maximum_bytes()
                        + input.corrections.maximum_bytes();
                }
            }
        }
    }
    for t in p.all_tracks() {
        bytes += strip(&t.name, &t.volume, &t.motion) + t.clips.len() * 512;
        for key in t.clips.iter().flat_map(|c| c.locks.keys()) {
            bytes += 32 + 6 * key.len();
        }
    }
    bytes
}

const MAGIC: &[u8; 8] = b"TRACKN02";
// Route-aware files must not be opened by a reader that silently drops
// unknown JSON fields. Untouched version 2 material retains its original format.
const CHANNELS: &[u8; 8] = b"TRACKN03";
const CURVES: &[u8; 8] = b"TRACKN04";
const REPAIRS: &[u8; 8] = b"TRACKN05";
const LEVELS: &[u8; 8] = b"TRACKN06";
const TAKE_TIMES: &[u8; 8] = b"TRACKN07";
const TIME_PITCH: &[u8; 8] = b"TRACKN08";
const REDUCTION: &[u8; 8] = b"TRACKN09";
const BUSES: &[u8; 8] = b"TRACKN10";
const MIX_MOVES: &[u8; 8] = b"TRACKN11";
const REGIONS: &[u8; 8] = b"TRACKN12";
const COMP_DRAFTS: &[u8; 8] = b"TRACKN13";
const PLAYED: &[u8; 8] = b"TRACKN14";
const SPACE: &[u8; 8] = b"TRACKN15";
const LOCAL: &[u8; 8] = b"TRACKN16";
const PLAYING: &[u8; 8] = b"TRACKN17";
const STRUCK: &[u8; 8] = b"TRACKN18";
const CHORUS: &[u8; 8] = b"TRACKN19";
const PAIRED: &[u8; 8] = b"TRACKN20";
const STEREO_VOICES: &[u8; 8] = b"TRACKN21";
const LIVE_VOICES: &[u8; 8] = b"TRACKN22";
const RING: &[u8; 8] = b"TRACKN23";
const DRUM_BODY: &[u8; 8] = b"TRACKN24";
const STRING_CONTACT: &[u8; 8] = b"TRACKN25";
const ANALOGUE: &[u8; 8] = b"TRACKN26";
const fn number(header: &[u8; 8]) -> u8 {
    (header[6] - b'0') * 10 + header[7] - b'0'
}
pub const LATEST: u8 = number(ANALOGUE);

/// A file declaring an unknown schema cannot be decoded even as a partial
/// project. Stop before reading its manifest or adopting its save path.
pub(crate) enum ReadResult {
    Current(Box<Project>),
    Future(u8),
}

pub(crate) fn future_message(file: u8) -> String {
    format!("File format {file}. This Tracknest supports up to {LATEST}. Opening here could lose edits or media. The file is unchanged.")
}

pub fn required_version(p: &Project) -> u8 {
    number(format_for(p))
}
pub(crate) fn upgrade_at(p: &Project, path: &Path) -> Option<(u8, u8)> {
    let (original, previous) = p.opened_from.as_ref()?;
    if *original != std::path::absolute(path).ok()? {
        return None;
    }
    let needed = required_version(p);
    (needed > *previous).then_some((*previous, needed))
}

fn format_for(p: &Project) -> &'static [u8; 8] {
    if p.blocks.values().any(|b| {
        matches!(&b.kind, Kind::Notes { preset, .. }
            if looproom_instruments::preset(preset).is_some_and(|s| s.uses_analogue()))
    }) {
        return ANALOGUE;
    }
    // Preserve explicit zeroes and dormant settings when changing instruments.
    let any_touch = |has: fn(&Playing) -> bool| {
        p.blocks.values().any(|b| {
            matches!(&b.kind, Kind::Notes { playing, notes, .. }
                if has(playing) || notes.iter().any(|n| has(&n.playing)))
        }) || p
            .all_tracks()
            .any(|t| t.clips.iter().any(|c| has(&c.playing)))
    };
    if any_touch(|v| v.string_contact.is_some()) {
        return STRING_CONTACT;
    }
    if any_touch(|v| v.drum_body.is_some()) {
        return DRUM_BODY;
    }
    if any_touch(|v| v.octave_ring.is_some()) {
        return RING;
    }
    if p.blocks.values().any(|b| {
        matches!(&b.kind,Kind::Notes { preset, .. }
            if looproom_instruments::preset(preset).is_some_and(|s|s.uses_live_models()))
    }) {
        return LIVE_VOICES;
    }
    if p.blocks.values().any(|b| {
        matches!(&b.kind, Kind::Notes { preset, .. }
            if looproom_instruments::preset(preset).is_some_and(|s| s.stereo()))
    }) {
        return STEREO_VOICES;
    }
    if p.blocks
        .values()
        .any(|b| matches!(&b.kind, Kind::Notes { preset, .. } if preset == "paired-strings"))
    {
        return PAIRED;
    }
    if p.chorus_settings().next().is_some() {
        return CHORUS;
    }
    if p.blocks.values().any(|b| {
        matches!(&b.kind, Kind::Notes { preset, .. }
            if looproom_instruments::preset(preset).is_some_and(|s| s.uses_struck_kit()))
    }) {
        return STRUCK;
    }
    if p.blocks.values().any(|b| {
        matches!(&b.kind, Kind::Notes{playing,notes,..}
        if !playing.empty() || notes.iter().any(|n|!n.playing.empty()))
    }) || p
        .all_tracks()
        .any(|t| t.clips.iter().any(|c| !c.playing.empty()))
    {
        return PLAYING;
    }
    if p.blocks
        .values()
        .filter_map(Block::route)
        .any(|route| route.corrected())
    {
        return LOCAL;
    }
    if p.custom_effects() {
        return SPACE;
    }
    if !p.sampled.is_empty()
        || p.blocks
            .values()
            .any(|b| matches!(&b.kind, Kind::Notes { strum_ms, preset, .. }
                if *strum_ms != 0 || looproom_instruments::preset(preset).is_some_and(|s| s.uses_resonators())))
    {
        return PLAYED;
    }
    if !p.comp_drafts().is_empty() {
        return COMP_DRAFTS;
    }
    if !p.regions().is_empty() {
        return REGIONS;
    }
    if p.all_tracks().any(|t| !t.motion.empty())
        || p.buses()
            .iter()
            .any(|b| !b.volume.empty() || !b.motion.empty())
    {
        return MIX_MOVES;
    }
    if !p.routing.empty() {
        return BUSES;
    }
    if p.blocks.values().any(|b| b.noise().is_some()) {
        return REDUCTION;
    }
    if p.blocks.values().any(|b| {
        matches!(
            b.kind,
            Kind::Audio {
                elastic: Some(_),
                ..
            }
        )
    }) {
        return TIME_PITCH;
    }
    if !p.pending_takes.is_empty() {
        return TAKE_TIMES;
    }
    if p.all_tracks().any(|t| !t.volume.empty()) {
        return LEVELS;
    }
    let mut version = MAGIC;
    for route in p.blocks.values().filter_map(Block::route) {
        if route.repaired() {
            return REPAIRS;
        }
        if route.inputs.iter().any(|input| !input.curve.is_empty()) {
            version = CURVES;
        } else if version == MAGIC && !route.neutral() {
            version = CHANNELS;
        }
    }
    version
}
fn recognized(magic: &[u8]) -> bool {
    magic == MAGIC
        || magic == CHANNELS
        || magic == CURVES
        || magic == REPAIRS
        || magic == LEVELS
        || magic == TAKE_TIMES
        || magic == TIME_PITCH
        || magic == REDUCTION
        || magic == BUSES
        || magic == MIX_MOVES
        || magic == REGIONS
        || magic == COMP_DRAFTS
        || magic == PLAYED
        || magic == SPACE
        || magic == LOCAL
        || magic == PLAYING
        || magic == STRUCK
        || magic == CHORUS
        || magic == PAIRED
        || magic == STEREO_VOICES
        || magic == LIVE_VOICES
        || magic == RING
        || magic == DRUM_BODY
        || magic == STRING_CONTACT
        || magic == ANALOGUE
}
pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("nest.bak")
}
pub fn autosave_path(path: &Path) -> PathBuf {
    path.with_extension("nest.autosave")
}
pub fn stage_path(dest: &Path) -> PathBuf {
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(
        ".Tracknest-{}-{}-{seq}.tmp",
        std::process::id(),
        Project::new().id
    ))
}
/// One writer per document, including its companion autosave. The Windows kernel
/// retires the lock even if the writer crashes before returning.
struct WriterGuard {
    _file: File,
    #[cfg(not(windows))]
    path: PathBuf,
}
impl WriterGuard {
    fn acquire(document: &Path) -> Result<Self> {
        let mut name = document.as_os_str().to_owned();
        name.push(".writing");
        let path = PathBuf::from(name);
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0).custom_flags(0x0400_0000); // FILE_FLAG_DELETE_ON_CLOSE
        }
        let file=options.open(&path).map_err(|e|format!("Could not lock this project for saving ({e}). Use Save As or wait for the other writer."))?;
        Ok(Self {
            _file: file,
            #[cfg(not(windows))]
            path,
        })
    }
}
#[cfg(not(windows))]
impl Drop for WriterGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn read_handle(path: &Path) -> Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Read and delete sharing allow atomic replacements. Excluding write
        // sharing makes validated PCM pages stable for the handle's lifetime.
        opts.share_mode(1 | 4);
    }
    opts.open(path).map_err(err)
}

fn revision(p: &Project, path: &Path) -> Result<Option<[u8; 32]>> {
    Ok(p.revisions
        .lock()
        .map_err(|_| "Session history unavailable")?
        .get(path)
        .copied())
}
fn remember(p: &Project, path: PathBuf, stamp: [u8; 32]) -> Result<()> {
    p.revisions
        .lock()
        .map_err(|_| "Session history unavailable")?
        .insert(path, stamp);
    Ok(())
}
fn check_revision(path: &Path, expected: Option<[u8; 32]>) -> Result<()> {
    let conflict="This file changed, moved or belongs to another session. Choose Save As to preserve both versions.";
    if let Some(stamp) = expected {
        let mut head = [0; 48];
        read_handle(path)
            .and_then(|mut f| f.read_exact(&mut head).map_err(err))
            .map_err(|_| conflict)?;
        if !recognized(&head[..8]) || head[16..] != stamp {
            return Err(conflict.into());
        }
    } else if path.try_exists().map_err(err)? {
        return Err(conflict.into());
    }
    Ok(())
}

/// A hard link publishes a fully synced file atomically and never replaces a
/// new occupant at the chosen name. Refuse unsupported filesystems safely.
fn publish_new(tmp: &Path, dest: &Path) -> Result<()> {
    fs::hard_link(tmp, dest).map_err(|e| {
        format!(
            "Cannot reserve the new file safely ({e}). Choose an unused name on an NTFS volume."
        )
    })?;
    let _ = fs::remove_file(tmp);
    Ok(())
}

/// Stage only our own new file. A failed operation never removes another writer's output.
pub fn staged(
    dest: &Path,
    write: impl FnOnce(File) -> Result<()>,
    check: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    stage_mode(dest, dest.try_exists().map_err(err)?, write, check)
}
/// A rescue copy must never replace an existing file, including one created
/// while the field recording is being checked.
pub(crate) fn stage_new(
    dest: &Path,
    write: impl FnOnce(File) -> Result<()>,
    verify: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    if dest.try_exists().map_err(err)? {
        return Err(
            "That name is already in use. Choose a new name to keep both recordings.".into(),
        );
    }
    stage_mode(dest, false, write, verify)
}
fn stage_mode(
    dest: &Path,
    replace: bool,
    write: impl FnOnce(File) -> Result<()>,
    check: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let tmp = stage_path(dest);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(err)?;
    let result = (|| {
        write(file)?;
        File::options()
            .write(true)
            .open(&tmp)
            .and_then(|f| f.sync_all())
            .map_err(err)?;
        check(&tmp)?;
        if replace {
            fs::rename(&tmp, dest).map_err(err)
        } else {
            publish_new(&tmp, dest)
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn save(p: &Project, path: &Path) -> Result<()> {
    save_checked(p, path, &AtomicBool::new(false))
}
pub fn save_checked(p: &Project, path: &Path, cancel: &AtomicBool) -> Result<()> {
    let valid = path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("nest"))
        || path.file_name().is_some_and(|x| {
            x.to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".nest.autosave")
        });
    if !valid {
        return Err("Choose a new .nest file. Legacy sessions are import-only.".into());
    }
    p.validate()?;
    if p.offline_count() > 0 {
        return Err("Restore offline media before saving. Your previous file is unchanged.".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Save cancelled".into());
    }
    let dest = std::path::absolute(path).map_err(err)?;
    let path = dest.as_path();
    let is_auto = path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("autosave"));
    let doc = if is_auto {
        path.with_extension("")
    } else {
        dest.clone()
    };
    if let Some((from, to)) = upgrade_at(p, path) {
        return Err(format!("The opened file uses format {from}. These edits need format {to}. Choose Save As with a different name to keep both versions."));
    }
    let _guard = WriterGuard::acquire(&doc)?;
    let stamp = revision(p, path)?;
    let document_stamp = revision(p, &doc)?;
    if is_auto {
        check_revision(&doc, document_stamp)?;
        if document_stamp.is_none() {
            return Err("Save the project before autosaving.".into());
        }
        if stamp.is_none() && path.try_exists().map_err(err)? {
            return Err("A recovery file is waiting. Open it, or Save As a different project to resume autosaving.".into());
        }
    }
    check_revision(path, stamp)?;
    let exists = stamp.is_some();
    let _previous = if exists {
        let prior = open(path)?;
        if prior.id != p.id || prior.offline_count() != 0 || revision(&prior, path)? != stamp {
            return Err("The existing project differs or needs recovery. Choose Save As.".into());
        }
        Some(prior)
    } else {
        None
    };
    let mut snapshot = p.clone();
    snapshot.superseded_recovery = if is_auto {
        None
    } else {
        revision(p, &autosave_path(path))?
    };
    let mut manifest = Vec::new();
    encode_manifest(&snapshot, &mut manifest, MANIFEST_LIMIT as usize)?;
    stage_mode(
        path,
        exists,
        |file| {
            let mut w = BufWriter::new(file);
            w.write_all(format_for(&snapshot)).map_err(err)?;
            w.write_all(&(manifest.len() as u64).to_le_bytes())
                .map_err(err)?;
            w.write_all(&Sha256::digest(&manifest)).map_err(err)?;
            w.write_all(&manifest).map_err(err)?;
            for (hash, a) in &p.media {
                if a.stream(&mut w, cancel)? != *hash {
                    return Err("Media changed during save".into());
                }
            }
            w.flush().map_err(err)
        },
        |tmp| {
            let check = open(tmp)?;
            if check.id != p.id || check.offline_count() != 0 {
                return Err("Save validation failed".into());
            }
            if cancel.load(Ordering::Acquire) {
                return Err("Save cancelled".into());
            }
            check_revision(path, stamp)?;
            if exists && !is_auto {
                let backup = backup_path(path);
                if backup == path {
                    return Err("Recover this backup with Save As".into());
                }
                let backup_stamp = if backup.try_exists().map_err(err)? {
                    let previous = open(&backup)?;
                    if previous.id != p.id || previous.offline_count() != 0 {
                        return Err("An unrelated backup already exists. Use Save As.".into());
                    }
                    revision(&previous, &backup)?
                } else {
                    None
                };
                stage_mode(
                    &backup,
                    backup_stamp.is_some(),
                    |mut f| {
                        let mut src = File::open(path).map_err(err)?;
                        std::io::copy(&mut src, &mut f).map_err(err)?;
                        check_revision(&backup, backup_stamp)
                    },
                    |b| {
                        let prior = open(b)?;
                        if prior.id != p.id
                            || prior.offline_count() != 0
                            || revision(&prior, b)? != stamp
                        {
                            return Err("The previous copy could not be verified".into());
                        }
                        Ok(())
                    },
                )?;
            }
            if cancel.load(Ordering::Acquire) {
                return Err("Save cancelled".into());
            }
            if is_auto {
                check_revision(&doc, document_stamp)?;
            }
            check_revision(path, stamp)
        },
    )?;
    remember(p, dest, Sha256::digest(&manifest).into())
}
pub fn open(path: &Path) -> Result<Project> {
    match read_project(path)? {
        ReadResult::Current(p) => Ok(*p),
        ReadResult::Future(n) => Err(future_message(n)),
    }
}
pub(crate) fn read_project(path: &Path) -> Result<ReadResult> {
    let mut f = read_handle(path)?;
    let size = f.metadata().map_err(err)?.len();
    let mut magic = [0; 8];
    if size < 8 {
        return Err("This file has no Tracknest header. It may belong to another application. The file is unchanged.".into());
    }
    f.read_exact(&mut magic).map_err(err)?;
    if magic.starts_with(b"TRACKN")
        && magic[6..].iter().all(u8::is_ascii_digit)
        && number(&magic) > LATEST
    {
        return Ok(ReadResult::Future(number(&magic)));
    }
    read_body(path, f, size, magic).map(|p| ReadResult::Current(Box::new(p)))
}
fn read_body(path: &Path, mut f: File, size: u64, magic: [u8; 8]) -> Result<Project> {
    if &magic == b"LOOPRM01" {
        if size > song::MAX_BYTES {
            return Err("Legacy project exceeds 128 MiB".into());
        }
        let mut bytes = magic.to_vec();
        f.take(song::MAX_BYTES)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        return migrate(song::Song::decode(&bytes)?);
    }
    if !recognized(&magic) && &magic != b"LOOPRM02" {
        return Err("This file has no recognized Tracknest header. It may belong to another application or require a newer version. The file is unchanged.".into());
    }
    let mut len = [0u8; 8];
    f.read_exact(&mut len).map_err(err)?;
    let len = u64::from_le_bytes(len);
    if len > MANIFEST_LIMIT || len + 48 > size {
        return Err("Invalid or truncated project header".into());
    }
    let mut expected = [0u8; 32];
    f.read_exact(&mut expected).map_err(err)?;
    let mut body = vec![0; len as usize];
    f.read_exact(&mut body).map_err(err)?;
    if Sha256::digest(&body)[..] != expected {
        return Err("The session data is corrupt. Open a backup.".into());
    }
    let mut p: Project = serde_json::from_slice(&body).map_err(err)?;
    p.validate()?;
    let needed = format_for(&p);
    // The legacy v2 prefix differs, but it has exactly the native v2
    // feature set. Keep the original header for the read-only import path.
    let supported = if &magic == b"LOOPRM02" { MAGIC } else { &magic };
    if supported < needed {
        return Err(
            "The project header does not match the edits in this project. Open an intact backup."
                .into(),
        );
    }
    let file = Arc::new(f);
    let mut offset = 48 + len;
    for (key, a) in &mut p.media {
        let end = offset
            .checked_add(a.bytes())
            .ok_or("Invalid media length")?;
        if end <= size {
            a.data = Content::Indexed {
                file: file.clone(),
                offset,
            };
            if a.hash().as_ref() != Ok(key) {
                a.data = Content::Offline
            }
        }
        offset = end;
    }
    if offset < size {
        return Err("Unexpected data after the project".into());
    }
    if recognized(&magic) {
        let absolute = std::path::absolute(path).map_err(err)?;
        if absolute
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("nest"))
        {
            if let Some(recovery) = p.superseded_recovery {
                let auto = autosave_path(&absolute);
                if check_revision(&auto, Some(recovery)).is_ok() {
                    remember(&p, auto, recovery)?;
                }
            }
        }
        p.opened_from = Some((absolute.clone(), number(&magic)));
        remember(&p, absolute, expected)?;
    }
    Ok(p)
}
pub fn pending_recovery(p: &Project, path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let side = autosave_path(&path);
    side.exists() && revision(p, &side).is_ok_and(|stamp| check_revision(&side, stamp).is_err())
}
pub fn migrate(old: song::Song) -> Result<Project> {
    if !old.valid() {
        return Err("Invalid legacy project".into());
    }
    let mut p = Project::new();
    p.name = old.title.clone();
    p.tonic = old.tonic;
    p.minor = old.minor;
    p.legacy = true;
    p.master_db = 0.;
    p.tempos[0].bpm = old.bpm as u32 * 1000;
    for (i, name) in song::LANES.iter().enumerate() {
        let t = p.add_track(0, *name)?;
        let v = &mut p.track_mut(t)?.mix;
        v.mute = old.mute[i] || old.levels[i] == 0.;
        v.db = (20. * old.levels[i].log10()).max(-90.);
    }
    let presets = [
        "classic-lead",
        "classic-bass",
        "classic-keys",
        "classic-pluck",
    ];
    let mut start = 0;
    for part in &old.parts {
        for lane in 0..4 {
            let hum = if let Some(hum) = part.source.get(lane).and_then(Option::as_ref) {
                let audio = p.add_audio(
                    format!("{} / {} original hum", part.name, song::LANES[lane]),
                    Asset::mono(hum.samples.as_ref().clone(), hum.rate)?,
                )?;
                p.blocks[&audio].source().map(str::to_owned)
            } else {
                None
            };
            if lane != 0 && part.lines[lane].is_empty() {
                continue;
            }
            let preset = if lane == 3 {
                "classic-kit"
            } else {
                presets[old.sounds[lane]]
            };
            let notes = part.lines[lane]
                .iter()
                .map(|n| {
                    let mut hit = Note::new(n.key, n.at as u64 * 240, n.len as u64 * 240);
                    hit.velocity = 1.;
                    hit
                })
                .collect();
            let mut b = Block::notes(
                format!("{} / {}", part.name, song::LANES[lane]),
                preset,
                BAR,
                notes,
            );
            if let Kind::Notes { source, .. } = &mut b.kind {
                *source = hum;
            }
            let id = p.add(b);
            for r in 0..part.repeats as u64 {
                p.place(p.tracks[lane].id, id, start + r * BAR)?;
            }
        }
        for (lane, take) in [(4, &part.chop), (5, &part.voice)] {
            let Some(take) = take else { continue };
            let asset = Asset::mono(take.samples.as_ref().clone(), take.rate)?;
            if lane == 4 && part.lines[4].is_empty() {
                p.add_audio(format!("{} / Original chop", part.name), asset)?;
                continue;
            }
            let hash = p.register(asset)?;
            let mut kinds = std::collections::BTreeMap::new();
            let events: Vec<(u8, u8)> = if lane == 5 {
                vec![(0, 2)]
            } else {
                part.lines[4].iter().map(|n| (n.at, n.key)).collect()
            };
            for (at, k) in events {
                let speed = [0.5, 0.75, 1., 1.5][k as usize];
                let from = (take.from * take.rate as f32).round() as u64;
                let to =
                    ((take.to * take.rate as f32).round() as u64).min(take.samples.len() as u64);
                if from >= to {
                    continue;
                }
                let id = *kinds.entry(k).or_insert_with(|| {
                    p.add(Block {
                        id: 0,
                        name: format!("{} / {} {speed}x", part.name, song::LANES[lane]),
                        length: BAR,
                        kind: Kind::Audio {
                            source: hash.clone(),
                            from,
                            to,
                            speed,
                            elastic: None,
                            reduction: None,
                            channels: Default::default(),
                        },
                    })
                });
                for r in 0..part.repeats as u64 {
                    let base = start + r * BAR;
                    let frame =
                        p.frame(base + u64::from(at) * 240) as i64 + i64::from(take.shift) * 48;
                    let first = frame.max(p.frame(base) as i64) as u64;
                    let offset = (first as i64 - frame) as u64;
                    let limit = p.blocks[&id].audio_frames(&p).unwrap_or(0);
                    let len = p
                        .frame(base + BAR)
                        .saturating_sub(first)
                        .min(limit.saturating_sub(offset));
                    if len == 0 {
                        continue;
                    }
                    let mut x = Placement::new(p.alloc(), id, p.tick(first));
                    x.offset = offset;
                    x.span = Some(len);
                    x.locks.insert(String::new(), first);
                    x.fade_in = 240;
                    x.fade_out = 240;
                    p.tracks[lane].clips.push(x);
                }
            }
        }
        start += u64::from(part.repeats) * BAR;
    }
    p.validate()?;
    Ok(p)
}

#[cfg(test)]
mod safety {
    use super::*;
    #[test]
    fn dense_pan_and_send_writes_must_fit_before_the_edit_is_accepted() {
        use crate::automation::{Curve, Point, LIMIT};
        let mut s = crate::commands::Session::new();
        let before = s.rev;
        let keys = Curve {
            points: Arc::new(
                (0..LIMIT)
                    .map(|i| Point {
                        at: i as u64 * PPQ,
                        gain: 0.4182857,
                    })
                    .collect(),
            ),
            bypass: false,
        };
        let edit = s.transaction(|p| {
            // These lanes share immutable keys in memory. On disk, each channel
            // has its own curve. A project can be too large even without notes.
            for _ in 0..160 {
                let id = p.add_track(0, "Backing")?;
                let t = p.track_mut(id)?;
                t.motion.pan = keys.clone();
                t.motion.delay = keys.clone();
            }
            p.validate()?;
            assert!(encode_manifest(p, std::io::sink(), MANIFEST_LIMIT as usize).is_err());
            Ok(p.id)
        });
        assert!(edit.unwrap_err().contains("32 MiB"));
        assert!(s.p.tracks.is_empty());
        assert_eq!(s.rev, before);
    }

    #[test]
    fn mixer_and_group_curves_and_escaped_range_names_fit_the_preflight_count() {
        use crate::{
            automation::{Curve, Point},
            regions::{Region, Span},
        };
        let mut p = Project::new();
        let before = manifest_bound(&p);
        let actual = |p: &Project| serde_json::to_vec(p).unwrap().len();
        let bare = actual(&p);
        let keys = Curve {
            points: Arc::new(
                (0..2048)
                    .map(|i| Point {
                        at: i * PPQ,
                        gain: 0.3,
                    })
                    .collect(),
            ),
            bypass: false,
        };
        let group = p.add(Block {
            id: 0,
            name: "Chorus".into(),
            length: 512 * BAR,
            kind: Kind::Group { tracks: vec![] },
        });
        let t = p.add_track(group, "Harmonies").unwrap();
        let child = p.track_mut(t).unwrap();
        child.motion.pan = keys.clone();
        child.motion.delay = keys.clone();
        assert!(manifest_bound(&p) - before >= actual(&p) - bare);
        let prev = (manifest_bound(&p), actual(&p));
        let voice = p.add_track(0, "Verse").unwrap();
        let id = p.new_bus("Room".into(), vec![voice]).unwrap();
        let b = p.bus_mut(id).unwrap();
        b.motion.pan = keys.clone();
        b.motion.delay = keys.clone();
        b.volume = keys;
        assert!(manifest_bound(&p) - prev.0 >= actual(&p) - prev.1);
        let prev = (manifest_bound(&p), actual(&p));
        for i in 1..=16 {
            let id = p.alloc();
            p.regions.push(Region {
                id,
                name: format!("{} {i}", "\"".repeat(480)),
                span: Span::Beats {
                    start: 0,
                    end: i * PPQ,
                },
            });
        }
        p.validate().unwrap();
        assert!(manifest_bound(&p) - prev.0 >= actual(&p) - prev.1);
    }

    #[test]
    fn many_small_patterns_can_still_save_when_the_size_estimate_exceeds_the_limit() {
        let mut s = crate::commands::Session::new();
        s.transaction(|p| {
            for _ in 0..16500 {
                p.add(Block::notes(
                    "A short pattern name",
                    "soft-keys",
                    BAR,
                    vec![Note::new(48, 0, PPQ)],
                ));
            }
            Ok(p.id)
        })
        .unwrap();
        let path = std::env::temp_dir().join(format!("Tracknest-limit-{}.nest", s.p.id));
        save(&s.p, &path).unwrap();
        let actual = open(&path).unwrap();
        assert!(s.p.blocks == actual.blocks);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn bounded_encoder_writes_the_same_bytes_and_stops_at_its_limit() {
        let mut p = Project::new();
        p.name = "A story in \"seconds\"".into();
        let data = serde_json::to_vec(&p).unwrap();
        let mut out = vec![];
        encode_manifest(&p, &mut out, data.len()).unwrap();
        assert_eq!(out, data);
        out.clear();
        assert!(encode_manifest(&p, &mut out, data.len() - 1).is_err());
        assert!(out.len() < data.len());
    }

    #[test]
    fn tracknest_projects_cannot_overwrite_legacy_files_or_an_unrelated_backup() {
        let dir = crate::scratch::dir("safety");
        let doc = dir.join("Song.nest");
        let p = Project::new();
        save(&p, &doc).unwrap();
        let bytes = fs::read(&doc).unwrap();
        assert_eq!(&bytes[..8], b"TRACKN02");
        assert_eq!(backup_path(&doc), dir.join("Song.nest.bak"));
        assert_eq!(autosave_path(&doc), dir.join("Song.nest.autosave"));
        let legacy = dir.join("Old.looproom");
        let mut old = bytes.clone();
        old[..8].copy_from_slice(b"LOOPRM02");
        fs::write(&legacy, &old).unwrap();
        let imported = open(&legacy).unwrap();
        assert_eq!(imported.id, p.id);
        let portable = dir.join("Imported.nest");
        save(&imported, &portable).unwrap();
        assert_eq!(open(&portable).unwrap().id, p.id);
        assert_eq!(fs::read(&portable).unwrap(), bytes);
        assert!(save(&imported, &legacy).is_err());
        assert_eq!(fs::read(&legacy).unwrap(), old);
        assert!(save(&imported, &dir.join("Typo.looproom")).is_err());
        let other = Project::new();
        let different = dir.join("Another.nest");
        save(&other, &different).unwrap();
        fs::copy(different, backup_path(&doc)).unwrap();
        assert!(save(&p, &doc).is_err());
        assert_eq!(open(&backup_path(&doc)).unwrap().id, other.id);
        assert_eq!(fs::read(&doc).unwrap(), bytes);
    }
}
