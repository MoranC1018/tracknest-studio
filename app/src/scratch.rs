//! Test-only output. Never attach to existing folders, even after a crashed run.
use std::{
    fs, io,
    ops::Deref,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[must_use = "bind the directory until every reader and worker has finished"]
pub(crate) struct Scratch(PathBuf);

pub(crate) fn dir(label: &str) -> Scratch {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    assert!(label
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'-'));
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let pid = std::process::id();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("Tracknest-{label}-{pid}-{t}-{n}"));
    Scratch::claim(path).expect("create a fresh test output directory")
}

impl Scratch {
    pub(super) fn claim(path: PathBuf) -> io::Result<Self> {
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("Preserving failed test output at {}", self.display());
        } else {
            fs::remove_dir_all(&self.0).expect("remove test output after success");
        }
    }
}
