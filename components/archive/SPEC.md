# lico-archive 0.0.5: the specification

**Purpose.** Keep Lico's own byte-exact copy of every conversation the programs (Claude Code, Codex, agy) keep, in a folder the person names, so that what a program removes by its own policy, without asking, is not lost. The copy is made by one steady pass that is paced and bounded, never writes to a source and never deletes what it has kept; and the pass says, in counts and sizes only, what it did. It owns the command `lico archive` and the schedule that runs it from the host; it reads no conversation, only copies the files.

The code is the host's `conv_archive` module (`M25-P29`), moved without a change of behaviour (M28-P06b). Only visibility changed: of the names the module had, `run`, `start_schedule` and `sha256` are public (the three the host, the executable and the host's tests use); `pass`, `Config`, `Report`, `report_lines`, `status_lines`, `bytes_text`, `DEFAULT_EVERY_SECS` and `USAGE` were `pub` in a module nobody else named them from and are private now. The one edge it had to the host, the calendar conversion of `transfer`, was cut first by moving that conversion down to `lico-util` 0.0.5.

## Public API

| Name | Meaning |
|---|---|
| `run(&[String]) -> i32` | The command `lico archive [--once \| --every SECONDS] [--dry-run] [--dir PATH] [--rate MIB] [--min-free GIB] [--quiet SECONDS]`, `lico archive --status` and `lico archive --set-dir PATH` (the arguments after `archive`). Reads `HOME` for the programs' folders and `XDG_CONFIG_HOME` (or `$HOME/.config`) for its one setting file `lico/archive.json`. Exit code: 0 done (also when a pass stopped for space), 1 usage, 2 a failure (no folder is set, the folder or the setting cannot be made), 3 another pass holds the lock. It prints what a pass did, counts and sizes only, and keeps the same lines beside the manifest (`last_pass.txt`, what `--status` shows). |
| `start_schedule()` | Starts the one thread of a host that runs a pass a minute after the host starts and one every half hour, each as a **child process of the program itself** (`current_exe archive --once`, in a memory-capped systemd user scope when one can be made, at the lowest CPU and disk priority), one at a time. The program is the one that is in the place this one was started from: it may have been replaced since. A pass that was not made is said once in the log of the host and tried again after five minutes. Nothing is scheduled while no folder is set; the setting is read again at every turn. It never ends and never panics the host. |
| `sha256::{Sha256, hex_of}` | A SHA-256 (`Sha256::new`, `update`, `finish_hex`; `hex_of` for a whole slice) with no dependency (since 0.0.3 the one of `lico-util`, under the name it had here), which the archive fingerprints with and the host's `records` test checks what each compressed frame decodes to with. |

The public names are exactly these three.

## Invariants

- **I1** A source is only read: through no link (`O_NOFOLLOW`), only regular files of the person's own, and never written; a pass changes neither the bytes nor the modification time of a source.
- **I2** A copy is byte-exact. A file grown at its end is appended to; anything else is copied whole to `*.part` and put in place by a rename; a source that got smaller keeps the old copy beside it as `*.prev-<time>`.
- **I3** Nothing the archive kept is ever deleted: a source that is gone is counted (`gone`) and its copy stays.
- **I4** A file written in the last `--quiet` seconds is left for the next pass; a pair of an agy store and its write-ahead log is taken together or not at all, and only if neither changed while it was copied; the oldest files come first.
- **I5** A pass is paced (`--rate`, MiB a second, 0 is no limit), leaves room (`--min-free`, GiB: when the free space after a copy would fall under it the pass stops, says so and exits 0), and takes a lock so that two passes never run at once (the second says so and exits 3).
- **I6** The archive folder and the setting file are the person's alone (`0700` and `0600`); a link, a pipe, a folder, a file of someone else's and a name that is not text are left out and counted, never taken.
- **I7** What a pass says is counts and sizes only: no name and no word of a conversation.
- **I8** A dry run (`--dry-run`) writes nothing into the archive folder and nothing to a source; it says what it would copy.
- **I9** The schedule starts a child process of the program itself and holds nothing of the copying in the host's memory; a pass that dies takes nothing with it.
- **I10** The status (`--status`) says what the archive cannot hold and what it keeps of it (M30: a Local LLM chat over ssh is kept in the home of the computer where its work is done). Always: `not copied: a Local LLM chat over ssh (it is kept on its own computer)`. And when the manifest names records of Local LLM chats (`<home>/registry/local/<session>.jsonl` of Lico's own record) that are gone from this computer, because the chat was deleted or its record moved to its computer: how many, and that the copies made before stay (I3 holds for them as for every copy). Only the manifest is read for it, and the line is a count (I7).

## Errors

None cross the boundary as a type: `run` answers with an exit code and the message on standard error; the schedule says in the log of the host that a pass was not made, with a word for the reason and no path (a pass reports its own).

## Dependencies

`lico-util` (`flags::O_NOFOLLOW`, `time::{civil, utc_offset}` for the time of a pass in the status lines) and `serde_json` (the manifest and the setting). Nothing of the host. `external = []`: the tests build the command of `systemd-run` but never run it. Five C functions are declared (`posix_fadvise`, `statvfs`, `flock`, `nice`, `syscall`), as in the module before.

## Versioning

A change of the manifest format, of what a pass may touch, of the exit codes or flags of `run`, or of the command line of the schedule's child is a new version. The host and the executable hold it by the path dependency and the receipt.

`0.0.2` (M30-P04): the status says two more lines (invariant I10). Nothing a pass does, no flag and no exit code changed.

`0.0.5` (M33-P56): the schedule runs the program that is in its place now, after an install too, and says a pass that was not made. Before, an install ended the passes until the host was renewed.

## Tests

Unit tests (`src/tests.rs`, 29: the 27 moved whole with the code (the rules of a pass, the manifest, the SHA-256, the walk of the folders, the schedule's command) and the two lines of the status of I10) and the contract (`tests/contract.rs`, 7, the public names only, in a private home of invented files and with the environment set to it under one lock): a copy is byte-exact and a second run takes only what grew; a source is never written and what was kept stays when the source is gone; a link is left out and said; what a pass says is counts and sizes only; a pass that would leave the disk too full stops and exits 0; the command without a folder, with a bad flag or with a relative folder; the SHA-256 vectors in any pieces. The real executable is checked from outside by `tests/stage/tests/all/host/archive.rs` (a private home, no host and no window).
