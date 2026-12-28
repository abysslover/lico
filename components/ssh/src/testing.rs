//! For the tests of this component and of the ones that stand in for `ssh` with a script of their own (the feature `testing`; never in the production build). Each is what the
//! stand-in does before it runs the command, in a home that is a folder of the test.

/// The clock of the program there goes one second on each time it is read.
///
/// The word search there (`ssh_kept_find`) reads the clock once at its start, once before each record and once every 64 lines of a record, so a call of three seconds ends
/// inside a record of more than 127 lines, at its 127th line, whatever the load of the machine is. A test that waited for the real clock to end a call inside a record would
/// need a record of hundreds of megabytes, or would fail when the machine is slow.
pub const STEPPED: &str = "export LICO_FAR_STEPS=1";

/// A computer of another system: its `uname` says so.
pub const OTHER_SYSTEM: &str = "mkdir -p \"$HOME/bin\"; printf '#!/bin/sh\\n[ \"$1\" = -s ] && echo FreeBSD || echo amd64\\n' > \"$HOME/bin/uname\"; chmod 755 \"$HOME/bin/uname\"; export PATH=\"$HOME/bin:$PATH\"";

/// A home in which no program may run: nothing there can be made a program.
pub const NO_PROGRAMS: &str = "mkdir -p \"$HOME/bin\"; printf '#!/bin/sh\\nexit 0\\n' > \"$HOME/bin/chmod\"; /bin/chmod 755 \"$HOME/bin/chmod\"; export PATH=\"$HOME/bin:$PATH\"";
