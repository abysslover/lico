//! The host's temporary capture folder, its one-at-a-time lock and the files of one work (plan M02-P04, S07a; leaf M28-P10-S10).
//!
//! The host chooses where capture and image-clipboard jobs write (`captures`, beside `pasted` in the state folder: 0700, emptied at host start, at most `MAX_FILES`
//! at a time). `Files` removes its stem and any partial temporary file when dropped, and `try_lock` lets only one capture or computer job run at once.

use lico_os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The folder, made if it is not there (0700). A link or a file in its place is not followed: it is replaced by a folder.
pub fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if !meta.is_dir() {
            std::fs::remove_file(dir)?;
        }
    }
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Removes one name: a file, a link (the link itself, never its target), a pipe, or an empty folder.
pub fn remove_entry(path: &Path) {
    if std::fs::remove_file(path).is_err() {
        let _ = std::fs::remove_dir(path);
    }
}

/// Removes every entry of the folder (at host start).
pub fn clear(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        remove_entry(&entry.path());
    }
}

/// The most files in the folder at once.
pub const MAX_FILES: usize = 4;
/// A file this old (seconds) is a leftover of a killed job.
const STALE_SECS: u64 = 120;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The right to do one such work, or None when another one is being done.
pub fn try_lock() -> Option<MutexGuard<'static, ()>> {
    match ONE_AT_A_TIME.try_lock() {
        Ok(guard) => Some(guard),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// The folder of the captures: beside `handoff`, in the state folder.
pub fn captures_dir(handoff_dir: &Path) -> PathBuf {
    handoff_dir.parent().unwrap_or(Path::new(".")).join("captures")
}

/// At host start: the folder exists, is 0700 and holds nothing.
pub fn prepare(handoff_dir: &Path) -> std::io::Result<()> {
    let dir = captures_dir(handoff_dir);
    ensure_dir(&dir)?;
    clear(&dir);
    Ok(())
}

/// The files of one work: removed when this is dropped.
pub struct Files {
    dir: PathBuf,
    stem: String,
    pub full: PathBuf,
}

impl Files {
    /// A name for the work, in the folder (made if it is not there). `busy` when `MAX_FILES` are there already after the old leftovers are removed.
    pub fn new(dir: PathBuf) -> Result<Files, String> {
        ensure_dir(&dir).map_err(|e| format!("write_failed: the host cannot use its folder for pictures ({e})"))?;
        let now = lico_core::session::now_secs();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if std::fs::symlink_metadata(entry.path()).map_or(true, |m| now.saturating_sub(m.mtime().max(0) as u64) > STALE_SECS) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        if std::fs::read_dir(&dir).map_or(MAX_FILES, |it| it.count()) >= MAX_FILES {
            return Err(busy());
        }
        let stem = lico_util::random::random_hex(16);
        let full = dir.join(format!("{stem}.png"));
        Ok(Files { dir, stem, full })
    }

    pub fn full_arg(&self) -> String {
        self.full.to_string_lossy().into_owned()
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        // the two files, and whatever a job killed in the middle left under a temporary name (it holds the stem)
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().contains(&self.stem) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

pub fn busy() -> String {
    "busy: another capture or read of the clipboard is being done just now; try again in a moment".into()
}

#[cfg(test)]
pub(crate) fn test_lock() -> MutexGuard<'static, ()> {
    static TEST_SERIAL: Mutex<()> = Mutex::new(());
    TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/capture_files_tests.rs"]
mod tests;
