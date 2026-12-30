//! For tests only: a program a test is about to run is written by a child process, never by the test process itself.
//!
//! A test process has many threads, and many of them start programs. A file this process writes is, for a moment, also open for writing in whatever another
//! thread has just forked and not yet replaced by its program (the descriptor is closed by the `exec`, not by the `fork`). Running the file in that moment
//! fails with "Text file busy" (`ETXTBSY`). It was measured: 3 of 60 runs of the tests of `lico-ssh` on 2026-12-23, each read as a computer that does not
//! answer, and one run of the commit gate of M30-P07 in a test of `lico-screen-tools`. A file that only a child ever had open for writing cannot be caught
//! that way: the child is one thread, it starts nothing while it writes, and it has ended before the function returns.
//!
//! Production code does not depend on this component (it is a `dev-dependency` wherever it is named).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `text` as the executable file `path` (`0700`), through a child process. An existing file is written over.
///
/// Panics when the file cannot be written (a folder that is not there, a path that is a folder): a test that goes on without its stand-in tests nothing.
pub fn stand_in(path: &Path, text: &str) {
    let mut child = Command::new("sh").arg("-c").arg("umask 077 && cat > \"$1\" && chmod 700 \"$1\"").arg("sh").arg(path).stdin(Stdio::piped()).spawn().expect("sh is there");
    child.stdin.take().expect("its input").write_all(text.as_bytes()).expect("the stand-in is written");
    assert!(child.wait().expect("sh ended").success(), "the stand-in {} was not written", path.display());
}

/// Copies the file `from` to `to` with its mode, through a child process: a copy of a program is a program, and can be run at once.
///
/// It is the copy of `std::fs::copy` for a test (the bytes and the permission bits; a file that is there is written over). Panics when the copy fails.
pub fn copied(from: &Path, to: &Path) {
    let done = Command::new("sh").arg("-c").arg("cat < \"$1\" > \"$2\" && chmod --reference=\"$1\" \"$2\"").arg("sh").arg(from).arg(to).stdin(Stdio::null()).status().expect("sh is there");
    assert!(done.success(), "{} was not copied to {}", from.display(), to.display());
}

#[cfg(test)]
#[path = "../../../tests/components/testkit/unit/tests.rs"]
mod tests;
