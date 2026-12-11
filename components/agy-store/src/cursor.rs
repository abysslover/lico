//! Where the tail that a session of `agy` was opened with began (`M25-P26`): the number of the step the page above it starts below, kept in a small file of its own so that a host that was
//! restarted still knows where to read from when the person scrolls up. It is not in the session (the registry would need a new field, and the session's file is at its size limit) and not in the log
//! (the host refuses a log folder that holds a file that is not a segment): it is in `<log folder>.agy` beside the log folder, as the times of the lines are in `<log folder>.times`. One decimal
//! number, nothing else; a file that holds anything else reads as nothing, and a session with no file has nothing above what it shows.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const O_NOFOLLOW: i32 = 0o400_000;
const SUFFIX: &str = ".agybefore";
/// Where the follower of a held conversation has read to (`M25-P32`): the number of the last step looked at for `agy`, the offset in the record of the last line taken for Claude and Codex.
const POS_SUFFIX: &str = ".agypos";

/// The folder of the files of the sessions whose log is in `log_dir`: beside it, `<name>.agy`.
pub fn dir_for(log_dir: &Path) -> PathBuf {
    match log_dir.file_name() {
        Some(name) => {
            let mut named = name.to_os_string();
            named.push(".agy");
            log_dir.with_file_name(named)
        }
        None => log_dir.join(".agy"),
    }
}

/// An id that is safe as a file name: letters, digits, `-` and `_`.
fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn path_with(log_dir: &Path, id: &str, suffix: &str) -> Option<PathBuf> {
    safe(id).then(|| dir_for(log_dir).join(format!("{id}{suffix}")))
}

/// Keeps `idx` for the session `id` (`None`: nothing is above, the file goes). A failure to write is not an error: the session then has nothing above what it shows.
pub fn write(log_dir: &Path, id: &str, idx: Option<i64>) {
    write_number(log_dir, id, SUFFIX, idx);
}

fn write_number(log_dir: &Path, id: &str, suffix: &str, idx: Option<i64>) {
    let Some(path) = path_with(log_dir, id, suffix) else { return };
    let Some(idx) = idx else {
        let _ = std::fs::remove_file(&path);
        return;
    };
    let dir = dir_for(log_dir);
    if std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).is_err() {
        return;
    }
    let tmp = dir.join(format!("{id}{suffix}.tmp"));
    let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&tmp).and_then(|mut f| f.write_all(idx.to_string().as_bytes()));
    if written.is_err() || std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The step the page above starts below, for the session `id`.
pub fn read(log_dir: &Path, id: &str) -> Option<i64> {
    read_number(log_dir, id, SUFFIX).filter(|n| *n > 0)
}

fn read_number(log_dir: &Path, id: &str, suffix: &str) -> Option<i64> {
    let mut file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(path_with(log_dir, id, suffix)?).ok()?;
    let mut text = String::new();
    Read::take(&mut file, 32).read_to_string(&mut text).ok()?;
    text.parse::<i64>().ok().filter(|n| *n >= 0)
}

/// Where the follower of the session `id` has read to: the number of a step (`agy`) or an offset in the record (Claude, Codex); zero is a place, `None` is none.
pub fn read_pos(log_dir: &Path, id: &str) -> Option<i64> {
    read_number(log_dir, id, POS_SUFFIX)
}

/// Keeps where the follower of the session `id` has read to.
pub fn write_pos(log_dir: &Path, id: &str, pos: i64) {
    write_number(log_dir, id, POS_SUFFIX, Some(pos));
}

/// The files of a session that goes away.
pub fn forget(log_dir: &Path, id: &str) {
    write(log_dir, id, None);
    write_number(log_dir, id, POS_SUFFIX, None);
}

/// Removes the files of the sessions that are not in `keep` (the start of the host does this for the log too); a file that is not one of these is not touched.
pub fn sweep(log_dir: &Path, keep: &HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir_for(log_dir)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let id = [SUFFIX, ".agybefore.tmp", POS_SUFFIX, ".agypos.tmp"].iter().find_map(|suffix| name.strip_suffix(suffix));
        if id.is_some_and(|id| !keep.contains(id)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
