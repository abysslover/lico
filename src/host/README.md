# The host

M01-P02 measured three small hosts (Rust, Rust with serde, C) against a reference in Python before the language was decided. They and the reference are
in the history only; what they had to pass is `tests/stage/tests/all/host/protocol.rs`, which the host below passes.

## The owned host (`hostd`)

`hostd` is the Rust host that follows from the language decision: it owns synthetic
agent processes (`lico-synth-agent`, started with a parent-death signal so none
outlives the host), keeps a bounded window of recent records in memory and writes
every record to an owner-only segment log, serves protocol v1 and bounds every
subscriber queue so a slow view is told to resynchronise and never stalls the host.
Build: `cargo build --release --locked` in `src/host/hostd` (once before it: `rustup target add
x86_64-unknown-linux-musl aarch64-unknown-linux-musl`, for the helper program for other computers; serde_json 1.0.154,
pinned in its `Cargo.lock`). The log keeps every record by default
(`--retain 0`, the owner's rule of 2026-11-27: the record is whole); `--retain N` keeps at least `N` records,
trimmed in whole segments (the tests and the small hosts use it).

`lico` (same crate) is the command line client of the local socket: `status`,
`resources`, `session list|create|show|send|watch`, `approval answer` and
`view attach|detach`. It prints one JSON object per line and exits 0 on success,
1 on a usage error, 2 when the host answers with an error, 3 when the host cannot
be reached and 4 on a timeout. The loopback HTTP listener is enabled with
`--http-port` and `--http-token-file`.

`lico clipboard write (--text STRING | --text-file FILE | --image FILE) [--timeout-ms N]` puts a text or a PNG picture on the CLIPBOARD
through the newest window (the host cannot own a selection); it needs a running host with a window and answers `no_window` otherwise.
The setting `clipboard_write` is off unless `settings.json` in the host's state folder, a regular file of yours that others cannot write,
is a JSON object with `"clipboard_write": true`; it governs the agent tool `clipboard_write` (M02-P04 S07a, toggleable in the window's View menu via `settings.set`), and a person's own command does not read it.
It does not stop a program of your own user that can write that folder: such a program can switch it on.

A picture pasted into the window waits in the folder `pasted` of the host's state folder (beside `handoff`; mode 0700, its files 0600), which the host
empties at every start. The host hands out a place (`picture.slot`), the window writes the PNG there, and the host deletes the file after the message that
names it has been answered, whatever the answer; a file nobody named is deleted by the next place that is asked for after 10 minutes, and at most 8 can wait.
