//! For the tests of this component and of the ones that stand in for `ssh` with a script of their own (the feature `testing`; never in the production build).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `text` as the executable file `path` (`0700`), through a child process.
///
/// A test process has many threads that start programs. A file this process writes itself is, for a moment, also open for writing in whatever another thread has
/// just forked and not yet replaced by its program, and running the file in that moment fails with "Text file busy". It was measured: 3 of 60 runs of this
/// component's tests on 2026-12-23, each read as a computer that does not answer. A file that only a child ever had open for writing cannot be caught that way.
pub fn stand_in(path: &Path, text: &str) {
    let mut child = Command::new("sh").arg("-c").arg("umask 077 && cat > \"$1\" && chmod 700 \"$1\"").arg("sh").arg(path).stdin(Stdio::piped()).spawn().expect("sh is there");
    child.stdin.take().expect("its input").write_all(text.as_bytes()).expect("the stand-in is written");
    assert!(child.wait().expect("sh ended").success(), "the stand-in {} was not written", path.display());
}
