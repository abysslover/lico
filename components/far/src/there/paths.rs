//! Where things are in the home of the user there, and the checks of what is read.

use std::ffi::OsString;
use std::fs::{File, Metadata, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};

extern "C" {
    fn geteuid() -> u32;
}

pub fn me() -> u32 {
    unsafe { geteuid() }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// The folder in which Lico keeps the records of conversations: `XDG_STATE_HOME`, or `.local/state` in the home.
pub fn kept_folder(kind: &str) -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").filter(|h| !h.is_empty()).map_or_else(|| home().join(".local/state"), PathBuf::from).join("lico/kept").join(kind)
}

/// The folder of the accounts and their logins, which nobody is shown.
pub fn state_root() -> PathBuf {
    real(&home().join(".local/state/lico"))
}

pub fn protected(path: &Path) -> bool {
    path.starts_with(state_root())
}

/// `~` and `~/...` are in the home; any other text is the path it says.
pub fn expanded(text: &str) -> PathBuf {
    match text.strip_prefix('~') {
        Some("") => home(),
        Some(rest) if rest.starts_with('/') => home().join(rest.trim_start_matches('/')),
        _ => PathBuf::from(text),
    }
}

/// The path with every link followed. What is not there stays as it is written: a folder that has gone still has one name.
pub fn real(path: &Path) -> PathBuf {
    let start = if path.is_absolute() { PathBuf::new() } else { std::env::current_dir().unwrap_or_default() };
    let mut left: Vec<OsString> = parts(&start.join(path));
    let mut done = PathBuf::from("/");
    let mut links = 0;
    while let Some(part) = left.pop() {
        if part == ".." {
            done.pop();
            continue;
        }
        let next = done.join(&part);
        match std::fs::read_link(&next) {
            Ok(to) if links < 40 => {
                links += 1;
                if to.is_absolute() {
                    done = PathBuf::from("/");
                }
                left.extend(parts(&to));
            }
            _ => done = next,
        }
    }
    done
}

/// The names of a path, the last one first.
fn parts(path: &Path) -> Vec<OsString> {
    path.components().rev().filter_map(|c| match c {
        Component::Normal(name) => Some(name.to_os_string()),
        Component::ParentDir => Some("..".into()),
        _ => None,
    }).collect()
}

/// A path as text, when it is one: a name that is no UTF-8 cannot be said in an answer.
pub fn text(path: &Path) -> Option<&str> {
    path.to_str().filter(|t| !t.contains(['\n', '\r']))
}

/// Whether only its owner, who is this user, can open it.
pub fn closed(meta: &Metadata) -> bool {
    meta.uid() == me() && meta.mode() & 0o077 == 0
}

/// Opens a regular file to read it, never through a link, and never waits for a pipe that was put in its place.
pub fn open_regular(path: &Path) -> std::io::Result<Option<(File, Metadata)>> {
    let file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path)?;
    let meta = file.metadata()?;
    Ok(meta.is_file().then_some((file, meta)))
}

/// The names in a folder; those that are no UTF-8 are left out, because no answer can say them.
pub fn names(folder: &Path) -> std::io::Result<Vec<String>> {
    Ok(std::fs::read_dir(folder)?.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
}

/// A folder of this user that is no link.
pub fn own_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.uid() == me())
}

/// A folder that is no link.
pub fn plain_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The first `most` characters.
pub fn clip(text: &str, most: usize) -> &str {
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at])
}

/// The name of an account or of a kind of record: one part of a path, never one that leads out of its folder.
pub fn named(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The id of a conversation or the name of a record: never the beginning of an option.
pub fn ident(text: &str) -> bool {
    named(text) && !text.starts_with('-')
}
