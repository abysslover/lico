//! What a session hands to another is kept in the project it came from (M33-P30, the owner's words of 2026-12-28): `<project>/.lico/doc/handoffs/YYYYMM/YYYYMMDD/NNNNN_<title>/<kind>.md`.
//!
//! `NNNNN` is the next number of that day. The folder `handoffs` and all below it are 0700 and the files 0600, and a `.gitignore` in it keeps it out of the project's repository without
//! a change to a file of the project. No link is followed on the way. Nothing here is ever removed by its age or size: the 30 days of `handoff` hold for its own folder only.
//!
//! The receiver may work elsewhere, so the host notes in the receiver's own folder which files it was given (`GIVEN`), and `inbox_read` reads those and no other file of a project.

use std::io::Write;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The folders from the project down to the months.
pub const PLACE: [&str; 3] = [".lico", "doc", "handoffs"];
/// How many names a kept file has below its project: `PLACE`, the month, the day, the folder of the number, the file.
pub const DEPTH: usize = PLACE.len() + 4;
pub(crate) const GIVEN: &str = "given";
pub(crate) const MOST_GIVEN: usize = 1000; // the newest: a session that was given more reads the older ones as any file
const TITLE_CHARS: usize = 36; // of each of the two names in a title: 36 letters of three bytes twice are within the 255 bytes of a name
pub(crate) const IGNORE: &str = "# Lico keeps here what sessions hand to each other. It stays on this computer: Git leaves out this folder.\n*\n";

pub(crate) static NUMBERS: Mutex<()> = Mutex::new(()); // two files at once do not take one number

/// The project a session belongs to: the repository of a worktree (which outlives the worktree), else the folder it works in. None for a session without a folder, or in the home of the
/// person, which is no project.
pub fn project_of(cwd: Option<&str>, repository: Option<&str>) -> Option<PathBuf> {
    let folder = Path::new(repository.or(cwd)?);
    let home = std::env::var_os("HOME").is_some_and(|home| Path::new(&home) == folder);
    let plain = folder.is_absolute() && folder.parent().is_some() && !folder.as_os_str().as_encoded_bytes().contains(&b'\n');
    (plain && !home).then(|| folder.to_path_buf())
}

fn invalid(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, what.to_string())
}

/// A folder that is there, or is made now with `mode`; a link in its place is refused.
pub(crate) fn folder(path: &Path, mode: u32) -> std::io::Result<()> {
    match std::fs::DirBuilder::new().mode(mode).create(path) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    if std::fs::symlink_metadata(path)?.is_dir() {
        Ok(())
    } else {
        Err(invalid("not a folder"))
    }
}

/// `text` as a part of the name of a folder: its letters and digits, `-` and `_`; anything else is one `_`.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c.is_alphanumeric() || c == '-' { c } else { '_' };
        if c != '_' || !(out.is_empty() || out.ends_with('_')) {
            out.push(c);
        }
        if out.chars().count() == TITLE_CHARS {
            break;
        }
    }
    let out = out.trim_matches('_');
    if out.is_empty() { "session".into() } else { out.into() }
}

/// The title of a file that `from` hands to `to`; the same session twice is one name.
pub fn title(from: &str, to: &str) -> String {
    if from == to { plain(from) } else { format!("{}_to_{}", plain(from), plain(to)) }
}

/// Keeps `content` as `<kind>.md` in a new numbered folder of `project`; `date` is the local `YYYYMMDD`.
pub fn keep(project: &Path, date: &str, title: &str, kind: &str, content: &[u8]) -> std::io::Result<PathBuf> {
    let simple = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) || !simple(kind) || title.is_empty() || title.contains(['/', '\0', '\n']) {
        return Err(invalid("not a name made by the host"));
    }
    let mut at = project.to_path_buf();
    for (n, name) in PLACE.into_iter().enumerate() {
        at.push(name);
        folder(&at, if n + 1 < PLACE.len() { 0o755 } else { 0o700 })?; // the project's other things in `.lico` are as open as the project is
    }
    lico_os::restrict_private(&at);
    match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(at.join(".gitignore")) {
        Ok(mut file) => file.write_all(IGNORE.as_bytes())?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    for name in [&date[..6], date] {
        at.push(name);
        folder(&at, 0o700)?;
        lico_os::restrict_private(&at);
    }
    {
        let _one = NUMBERS.lock().unwrap_or_else(|e| e.into_inner());
        let last = std::fs::read_dir(&at)?.flatten().filter_map(|e| number(&e.file_name().to_string_lossy())).max().unwrap_or(0);
        at.push(format!("{:05}_{title}", last + 1));
        std::fs::DirBuilder::new().mode(0o700).create(&at)?;
    }
    let path = at.join(format!("{kind}.md"));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).and_then(|mut file| file.write_all(content));
    if let Err(e) = written {
        take_back(&path);
        return Err(e);
    }
    Ok(path)
}

/// The number a folder of a day begins with.
pub(crate) fn number(name: &str) -> Option<u32> {
    let (digits, _) = name.split_once('_')?;
    (digits.len() == 5 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
}

/// Whether `path` has the shape of a file kept in a project: the project, when it has.
pub fn project_in(path: &Path) -> Option<&Path> {
    let project = path.ancestors().nth(DEPTH)?;
    path.strip_prefix(project).ok()?.starts_with(PLACE.iter().collect::<PathBuf>()).then_some(project)
}

/// A file that was not delivered after all goes again, with the folder of its number.
pub fn take_back(path: &Path) {
    let _ = std::fs::remove_file(path);
    if let Some(folder) = path.parent().filter(|_| project_in(path).is_some()) {
        let _ = std::fs::remove_dir(folder); // refused while it holds a file
    }
}

/// Notes in the folder of the receiver that it was given `path`.
pub fn give(inbox: &Path, path: &Path) -> std::io::Result<()> {
    let text = path.to_str().filter(|t| !t.contains('\n')).ok_or_else(|| invalid("not a path that can be noted"))?;
    let _one = NUMBERS.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = given(inbox);
    all.push(text.to_string());
    let from = all.len().saturating_sub(MOST_GIVEN);
    let next = inbox.join(format!(".{GIVEN}-{}", lico_util::random::random_hex(8)));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&next)?;
    let done = file.write_all((all[from..].join("\n") + "\n").as_bytes()).and_then(|()| std::fs::rename(&next, inbox.join(GIVEN)));
    if done.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    done
}

/// The files of projects that the session of this folder was given.
pub fn given(inbox: &Path) -> Vec<String> {
    let path = inbox.join(GIVEN);
    if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return Vec::new();
    }
    std::fs::read_to_string(path).map(|t| t.lines().map(str::to_string).collect()).unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/project_file_tests.rs"]
mod tests;
