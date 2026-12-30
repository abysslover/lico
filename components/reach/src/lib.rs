//! Whether a folder answers, asked so that nobody waits for ever (`M31-P07w`). A look at a folder of a network mount whose other side is gone (`sshfs`, NFS, SMB) does not fail: it never comes
//! back, and the thread that looked can be neither woken nor killed. On 2026-12-26 one such folder stopped the whole host, which looked at it with a lock in its hand.
//!
//! So a path is first followed name by name with the list of mounts of this machine beside it: a path that stays on local file systems is looked at as before, at no cost. When it enters a mount
//! of the network kind, a small program of its own is sent to look, and only that program waits: the caller waits for it as long as it says and no longer. There is at most one such program for a
//! mount; while it is still out, every other question about that mount is answered at once with "does not answer", and when it comes back the mount answers again. Nothing of this process ever
//! stands on the mount before it has answered.

#![cfg_attr(windows, allow(dead_code, unused_imports))]

use std::collections::HashMap;
use std::ffi::OsString;
use lico_os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long the host waits for a folder of the network.
pub const PATIENCE: Duration = Duration::from_secs(3);
/// How long a window waits, whose own thread draws.
pub const GLANCE: Duration = Duration::from_millis(250);
/// The refusal of an operation on a folder that does not answer.
pub const SILENT: &str = "folder_not_answering";
/// How long an answer holds before a mount is asked again: the looks of one operation share it, and little time is left for a mount to fall silent in.
const FRESH: Duration = Duration::from_millis(200);
/// The links followed in one path, as the system itself allows.
const MAX_LINKS: usize = 40;

/// What was heard of a mount.
enum Heard {
    /// Its program is out since this moment.
    Asked(Instant),
    /// It answered at this moment.
    Answered(Instant),
}

static HEARD: Mutex<Option<HashMap<PathBuf, Heard>>> = Mutex::new(None);
static NEWS: Condvar = Condvar::new();

/// The kinds of file system that wait for another computer or another program.
fn waits_for_others(kind: &str) -> bool {
    kind.starts_with("fuse") || kind.starts_with("nfs") || matches!(kind, "cifs" | "smb3" | "smbfs" | "9p" | "afs" | "ceph" | "lustre" | "beegfs" | "gfs2" | "ocfs2" | "autofs" | "virtiofs" | "coda")
}

/// A path of `/proc/self/mountinfo`: a space, a tab, a line end and a backslash are written as three octal digits.
fn unescaped(word: &str) -> PathBuf {
    let bytes = word.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let octal = bytes.get(at + 1..at + 4).filter(|d| bytes[at] == b'\\' && d.iter().all(|b| (b'0'..=b'7').contains(b)));
        let code = octal.map(|d| d.iter().fold(0u32, |n, b| n * 8 + u32::from(b - b'0')));
        match code.and_then(|n| u8::try_from(n).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 4;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    PathBuf::from(OsString::from_vec(out))
}

/// The mounts that wait for others, from the text of `/proc/self/mountinfo`; of two mounts on one folder the later one counts. The root is never one of them: a machine that runs from the network
/// has nothing else to stand on.
fn mounts_of(text: &str) -> Vec<PathBuf> {
    let mut found: HashMap<PathBuf, bool> = HashMap::new();
    for line in text.lines() {
        let Some((head, tail)) = line.split_once(" - ") else { continue };
        let (Some(at), Some(kind)) = (head.split(' ').nth(4), tail.split(' ').next()) else { continue };
        found.insert(unescaped(at), waits_for_others(kind));
    }
    found.into_iter().filter(|(at, waits)| *waits && at != Path::new("/")).map(|(at, _)| at).collect()
}

/// The first mount of `mounts` that `path` enters, its links followed on the way there; `link` says where a link points and is asked of nothing on such a mount.
fn entered(path: &Path, mounts: &[PathBuf], link: &dyn Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    if mounts.is_empty() || !path.is_absolute() {
        return None;
    }
    let names = |path: &Path| path.components().rev().map(|c| c.as_os_str().to_os_string()).collect::<Vec<_>>();
    let mut left = names(path); // the next name is the last of the list
    let mut at = PathBuf::from("/");
    let mut links = 0;
    while let Some(name) = left.pop() {
        match Path::new(&name).components().next() {
            Some(Component::RootDir) => at = PathBuf::from("/"),
            Some(Component::ParentDir) => {
                at.pop();
            }
            Some(Component::Normal(name)) => {
                let next = at.join(name);
                if mounts.contains(&next) {
                    return Some(next);
                }
                match link(&next) {
                    Some(to) if links < MAX_LINKS => {
                        links += 1;
                        left.extend(names(&to)); // a rooted one starts with the root, which takes `at` back to it
                    }
                    Some(_) => return None, // a ring of links: the look itself says so
                    None => at = next,
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(not(windows))]
fn mount_of(path: &Path) -> Option<PathBuf> {
    let mounts = mounts_of(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
    entered(path, &mounts, &|at| std::fs::read_link(at).ok())
}

/// Whether the path is on a mount of the network kind, whose answer may have to be waited for.
pub fn far(path: &Path) -> bool {
    #[cfg(windows)]
    {
        return !lico_os::sys::is_local_drive(path);
    }
    #[cfg(not(windows))]
    mount_of(path).is_some()
}

/// The program that is sent to look: what the path is and, for a folder, the first of its names. That it comes back is the answer; what it says does not count. It stands in the root folder, holds
/// no file of this process, and gets the path as an argument, never as a word of the script.
#[cfg(not(windows))]
fn looker(path: &Path) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "stat -L -- \"$1\"; ls -U1 -- \"$1/\" | head -n 1", "lico-look"]).arg(std::ffi::OsStr::from_bytes(path.as_os_str().as_bytes()));
    command.current_dir("/").env_clear().env("PATH", "/usr/bin:/bin").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// Sends the program out and tells when it is back. One that cannot be started leaves the question open for the next caller.
fn send(mount: PathBuf, mut command: Command) {
    let started = std::thread::Builder::new().name("lico-look".into()).spawn(move || {
        let back = command.spawn().and_then(|mut child| child.wait()).is_ok();
        let mut heard = HEARD.lock().unwrap_or_else(|e| e.into_inner());
        let known = heard.get_or_insert_with(HashMap::new);
        if back {
            known.insert(mount, Heard::Answered(Instant::now()));
        } else {
            known.remove(&mount);
        }
        NEWS.notify_all();
    });
    if let Err(e) = started {
        eprintln!("lico: a folder of the network cannot be asked: {e}");
    }
}

fn asked(mount: &Path, wait: Duration, command: &dyn Fn() -> Command) -> bool {
    let mut heard = HEARD.lock().unwrap_or_else(|e| e.into_inner());
    let mut sent = false;
    loop {
        let known = heard.get_or_insert_with(HashMap::new);
        let since = match known.get(mount) {
            Some(Heard::Answered(at)) if sent || at.elapsed() < FRESH => return true,
            Some(Heard::Asked(since)) => *since,
            None if sent => return false, // the program could not be started
            _ => {
                known.insert(mount.to_path_buf(), Heard::Asked(Instant::now()));
                send(mount.to_path_buf(), command());
                sent = true;
                continue;
            }
        };
        let Some(left) = wait.checked_sub(since.elapsed()).filter(|left| !left.is_zero()) else { return false };
        heard = NEWS.wait_timeout(heard, left).unwrap_or_else(|e| e.into_inner()).0;
        sent = true;
    }
}

/// Whether `path` can be looked at without waiting for ever: at once for a path of this machine, and for one on a network mount when the mount answers within `wait` (counted from the moment it was
/// asked, so a mount that is known to be silent costs nothing).
pub fn answers(path: &Path, wait: Duration) -> bool {
    #[cfg(windows)]
    {
        let _ = (path, wait);
        return true;
    }
    #[cfg(not(windows))]
    mount_of(path).is_none_or(|mount| asked(&mount, wait, &|| looker(path)))
}

/// Whether `path` is a folder; none when it does not answer.
pub fn is_dir(path: &Path, wait: Duration) -> Option<bool> {
    answers(path, wait).then(|| path.is_dir())
}

#[cfg(test)]
#[path = "../../../tests/components/reach/unit/tests.rs"]
mod tests;
