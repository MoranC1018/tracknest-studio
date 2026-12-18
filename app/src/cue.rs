//! A single parked arrangement cursor. Prepare the exact renderer in the
//! background, without touching either device. Never approximate a delay
//! tail or keep a position after an edit, undo or document change.
use super::*;
use crate::commands::Session;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Instant,
};

const SETTLE: Duration = Duration::from_millis(180);
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    project: Id,
    revision: u64,
    frame: u64,
}
impl Key {
    fn new(s: &Session, frame: u64) -> Self {
        Self {
            project: s.p.id,
            revision: s.rev,
            frame,
        }
    }
}
#[derive(Default)]
pub(crate) struct Cache {
    target: Option<Key>,
    due: Option<Instant>,
    work: Option<Ticket>,
}
impl Cache {
    /// Called after editing. The only timer wakes the UI once, when the
    /// playhead has settled. Dragging does not queue a series of renders.
    pub(crate) fn idle(&mut self, s: &Session, frame: u64, now: Instant) -> Option<Duration> {
        if frame < 2 * u64::from(RATE) {
            *self = Self::default();
            return None;
        }
        let target = Key::new(s, frame);
        if self.target != Some(target) {
            *self = Self {
                target: Some(target),
                due: Some(now + SETTLE),
                work: None,
            };
        }
        let due = self.due?;
        if due > now {
            return Some(due - now);
        }
        self.due = None;
        if frame < s.p.song_frames() && s.p.offline_count() == 0 {
            self.work = Ticket::start(&s.p, frame);
        }
        None
    }
    pub(crate) fn take(self, s: &Session, frame: u64) -> Option<Ticket> {
        self.work
            .filter(|_| self.target == Some(Key::new(s, frame)))
    }
}

pub(crate) struct Ticket {
    frame: u64,
    stop: Arc<AtomicBool>,
    ready: Receiver<Result<Option<Renderer>>>,
}
impl Drop for Ticket {
    fn drop(&mut self) {
        self.stop.store(true, Release)
    }
}
impl Ticket {
    fn start(p: &Project, frame: u64) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let song = p.clone();
        // Rendezvous keeps ownership on the worker until playback takes
        // it. A cancelled, large set of voices is freed off the UI thread.
        let (tx, ready) = mpsc::sync_channel(0);
        thread::Builder::new()
            .name("Tracknest cue".into())
            .spawn(move || {
                let result = Window::new(frame, 0, None).preroll(&song, &cancel);
                drop(song);
                let _ = tx.send(result);
            })
            .ok()?;
        Some(Self { frame, stop, ready })
    }
    pub(super) fn matches(&self, window: Window) -> bool {
        window.duration.is_none() && window.start == self.frame && window.cycle_out.is_none()
    }
    /// Only the render worker waits. A second Stop still interrupts an
    /// in-progress seek. Neither device callback ever touches this channel.
    pub(super) fn receive(self, stop: &AtomicBool) -> Result<Option<Renderer>> {
        while !stop.load(Acquire) {
            match self.ready.recv_timeout(Duration::from_millis(4)) {
                Ok(value) => return value,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Could not prepare playback. Press Play to try again.".into())
                }
            }
        }
        Ok(None)
    }
}
