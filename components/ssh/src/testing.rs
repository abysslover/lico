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

/// A stand-in for `python3` on the far end whose clock goes one second on each time it is read; the real `python3` is the one the variable `REAL_PYTHON` names.
///
/// The script of the word search there (`ssh_kept_find`) reads the clock once at its start, once before each record and once every 64 lines of a record, so a
/// call of three seconds ends inside a record of more than 127 lines, at its 127th line, whatever the load of the machine is. A test that waited for the real
/// clock to end a call inside a record would need a record of hundreds of megabytes, or would fail when the machine is slow.
pub const STEPPED_CLOCK: &str = "#!/bin/sh\n[ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ] || exit 9\nshift 2\nexec \"$REAL_PYTHON\" -I -c 'import sys, time\ncode, steps = sys.argv.pop(1), [0]\ndef step():\n    steps[0] += 1\n    return float(steps[0])\ntime.monotonic = step\nexec(compile(code, \"far\", \"exec\"))' \"$@\"\n";

/// What the stand-in for `ssh` does before it runs the command, so that `python3` there is `STEPPED_CLOCK` written as `bin/python3` beside the home of the far end.
pub const STEPPED_FIRST: &str = "REAL_PYTHON=$(command -v python3); export REAL_PYTHON; PATH=\"$HOME/../bin:$PATH\"; export PATH";
