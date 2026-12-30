//! Long text one session sends another is kept as a file: in the project it came from (`project_file`, M33-P30) or, for a session that has none, in the receiver's own folder (S03a):
//! `<handoff_dir>/<receiver id>/<YYYYMMDD>/<HHMMSS>_<sender>_<kind>.md`. `put` chooses.
//!
//! Every folder is 0700 and every file 0600: the text may hold whatever a session saw. A file is written under a temporary name and linked into place, so a reader never sees
//! half of one, and a name that is taken gets `-2`, `-3` instead of being overwritten. The path is built from a session id that passed `wire::valid_session_id`, never from a
//! name, and a link is never followed. Files go after 30 days, and the oldest first when what is left is over 256 MiB (`doomed`, a pure plan; `sweep` carries it out).

use std::io::Write;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::project_file;

pub const KEEP_DAYS: u64 = 30;
pub const KEEP_BYTES: u64 = 256 << 20;
const KEEP_SECS: u64 = KEEP_DAYS * 86_400;
const NAMES: u32 = 1000; // `-2` ... `-1000` after a name that is taken; a thousand files in one second from one sender is a fault, not a use

pub struct Entry {
    pub path: PathBuf,
    pub modified: u64, // unix seconds
    pub size: u64,
}

/// The positions of the files to remove: those older than 30 days, then the oldest of the others until what is left is within 256 MiB.
pub fn doomed(entries: &[Entry], now: u64) -> Vec<usize> {
    let old: Vec<bool> = entries.iter().map(|e| now.saturating_sub(e.modified) > KEEP_SECS).collect();
    let mut gone: Vec<usize> = (0..entries.len()).filter(|&i| old[i]).collect();
    let mut rest: Vec<usize> = (0..entries.len()).filter(|&i| !old[i]).collect();
    rest.sort_by_key(|&i| (entries[i].modified, i));
    let mut total: u64 = rest.iter().map(|&i| entries[i].size).sum();
    for i in rest {
        if total <= KEEP_BYTES {
            break;
        }
        total -= entries[i].size;
        gone.push(i);
    }
    gone
}

fn invalid(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, what.to_string())
}

/// A folder of ours: made if it is not there (0700), and a link in its place is refused.
fn own_dir(path: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    lico_os::restrict_private(path);
    if std::fs::symlink_metadata(path)?.is_dir() {
        Ok(())
    } else {
        Err(invalid("not a folder of the host's"))
    }
}

/// The folder a session receives files in; made when it is first needed.
pub fn inbox(root: &Path, session: &str) -> std::io::Result<PathBuf> {
    if !lico_core::wire::valid_session_id(session) {
        return Err(invalid("not a session id"));
    }
    own_dir(root)?;
    let path = root.join(session);
    own_dir(&path)?;
    Ok(path)
}

/// A session is deleted: its folder goes with it, and nobody else's.
pub fn remove_inbox(root: &Path, session: &str) {
    if !lico_core::wire::valid_session_id(session) {
        return;
    }
    let path = root.join(session);
    if std::fs::symlink_metadata(&path).map_or(false, |m| m.is_dir()) {
        let _ = std::fs::remove_dir_all(&path);
    }
}

/// Store `content` for `receiver` and give back the path. `date` and `time` are the local `YYYYMMDD` and `HHMMSS` of the transfer, `sender` seven characters of an id or `person`,
/// `kind` `message` or `selection`.
pub fn store(root: &Path, receiver: &str, date: &str, time: &str, sender: &str, kind: &str, content: &[u8]) -> std::io::Result<PathBuf> {
    let simple = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
    if !simple(date) || !simple(time) || !simple(sender) || !simple(kind) {
        return Err(invalid("not a name made by the host"));
    }
    let mut attempts = 0;
    loop {
        let folder = inbox(root, receiver)?.join(date);
        own_dir(&folder)?;
        let temporary = folder.join(format!(".tmp-{}", lico_util::random::random_hex(8)));
        let opened = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary);
        let mut file = match opened {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && attempts == 0 => {
                attempts += 1; // a sweep took the empty date folder between making it and filling it
                continue;
            }
            Err(e) => return Err(e),
        };
        let linked = file.write_all(content).and_then(|_| file.flush()).and_then(|_| {
            for n in 1..=NAMES {
                let name = if n == 1 { format!("{time}_{sender}_{kind}.md") } else { format!("{time}_{sender}_{kind}-{n}.md") };
                match std::fs::hard_link(&temporary, folder.join(&name)) {
                    Ok(()) => return Ok(folder.join(name)),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
            Err(invalid("every name is taken"))
        });
        let _ = std::fs::remove_file(&temporary);
        return linked;
    }
}

/// Where a file that is handed over comes from: its project (none: it is kept in the receiver's folder) and the title it has there.
pub struct Origin<'a> {
    pub project: Option<&'a Path>,
    pub title: &'a str,
}

/// Keeps `content` for `receiver`: in the project it came from, with a note in the receiver's folder that it was given the file, or as `store` does when there is no project or it takes no file.
#[allow(clippy::too_many_arguments)]
pub fn put(root: &Path, origin: &Origin, receiver: &str, date: &str, time: &str, sender: &str, kind: &str, content: &[u8]) -> std::io::Result<PathBuf> {
    if let Some(project) = origin.project.filter(|p| lico_reach::answers(p, lico_reach::PATIENCE)) {
        let own = inbox(root, receiver)?;
        let kept = project_file::keep(project, date, origin.title, kind, content).and_then(|path| project_file::give(&own, &path).inspect_err(|_| project_file::take_back(&path)).map(|()| path));
        match kept {
            Ok(path) => return Ok(path),
            Err(e) => eprintln!("lico-host: a file handed over is kept in the state folder, its project did not take it ({:?})", e.kind()),
        }
    }
    store(root, receiver, date, time, sender, kind, content)
}

fn folders_in(path: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(path) else { return Vec::new() };
    read.flatten().map(|e| e.path()).filter(|p| std::fs::symlink_metadata(p).map_or(false, |m| m.is_dir())).collect()
}

/// Carry out `doomed` for everything under `root`, and remove the date folders that are left empty.
pub fn sweep(root: &Path, now: u64) {
    let (mut entries, mut dates) = (Vec::new(), Vec::new());
    for inbox in folders_in(root) {
        for date in folders_in(&inbox) {
            let Ok(read) = std::fs::read_dir(&date) else { continue };
            for file in read.flatten() {
                let Ok(meta) = std::fs::symlink_metadata(file.path()) else { continue };
                if meta.is_file() {
                    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                    entries.push(Entry { path: file.path(), modified, size: meta.len() });
                }
            }
            dates.push(date);
        }
    }
    for i in doomed(&entries, now) {
        let _ = std::fs::remove_file(&entries[i].path);
    }
    for date in dates {
        let _ = std::fs::remove_dir(date); // refused while it holds a file
    }
}

#[cfg(any(test, feature = "testing"))]
extern "C" {
    fn umask(mask: u32) -> u32;
}

/// The test binary runs with the umask most people have, whatever the shell it was started from: under 077 a folder or file made with a mode that is too wide would
/// come out private all the same, and a test of its mode could not fail.
#[cfg(any(test, feature = "testing"))]
pub fn usual_umask() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        unsafe { umask(0o022) };
    });
}

#[cfg(any(test, feature = "testing"))]
pub struct Scratch(pub PathBuf);

#[cfg(any(test, feature = "testing"))]
impl Scratch {
    /// A folder under the temporary directory that goes with the test.
    pub fn new(tag: &str) -> Scratch {
        usual_umask();
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-handoff-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

/// The permission bits of a folder or a file, for the tests of the modes the host makes things with.
#[cfg(any(test, feature = "testing"))]
pub fn mode_of(path: &Path) -> u32 {
    use lico_os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(any(test, feature = "testing"))]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/handoff__tests.rs"]
mod tests;
