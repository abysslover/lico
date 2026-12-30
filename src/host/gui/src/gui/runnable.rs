//! A file that runs (`M33-P20`): a script or a program of this computer. Pressing its name asks first, with `Run in a terminal` as the first line; choosing that line opens a terminal tab in the file's
//! folder and runs it there, where the person sees it and can stop it. Nothing is run by a press on a name alone: the line does nothing while a double click on the name can still be going on.

use std::io::Read;
use lico_os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Instant;

use super::App;

/// The words of the line in both menus.
pub(crate) const RUN: &str = "Run in a terminal";

/// What a shell in the folder of `path` is given to run it; none for a file that does not run, and for a name with a control character in it (it would be typed into the shell).
pub(crate) fn command(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str().filter(|n| !n.chars().any(char::is_control))?;
    let meta = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?; // (a pipe or a device is never opened)
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
    let quoted = if plain { format!("./{name}") } else { format!("./'{}'", name.replace('\'', "'\\''")) };
    if meta.permissions().mode() & 0o111 != 0 && !library(name) && begins_like_a_program(path) {
        return Some(quoted);
    }
    let script = name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("sh") || e.eq_ignore_ascii_case("bash"));
    script.then(|| format!("bash {quoted}"))
}

/// A part of programs that has their form and does not run by itself.
fn library(name: &str) -> bool {
    name.ends_with(".so") || name.contains(".so.") || name.ends_with(".o")
}

/// The first bytes: `#!` or those of an ELF file. (The permission alone says little: on many mounted disks every file has it.)
fn begins_like_a_program(path: &Path) -> bool {
    let mut head = [0u8; 4];
    let read = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head[..read].starts_with(b"#!") || head[..read] == *b"\x7fELF"
}

/// Whether a menu opened at `since` is too young for this line: the press may be the second one of a double click on the name under it.
pub(crate) fn too_soon(since: Option<Instant>) -> bool {
    since.is_some_and(|at| at.elapsed() < lico_gui_filelist::DOUBLE)
}

impl App {
    /// The chosen line: a terminal tab in the folder of the file, and the file runs in it.
    pub(crate) fn run_in_terminal(&mut self, path: &Path) {
        match command(path) {
            Some(command) => self.terminal_open_and_run(path.parent().map(|d| d.to_string_lossy().into_owned()), command),
            None => self.ui.flash = Some(format!("{} cannot be run (any more).", path.to_string_lossy())),
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/runnable_tests.rs"]
mod runnable_tests;
