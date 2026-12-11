# M28-P06b Plan: The Calendar Conversion Goes Down To `lico-util`, And The Copy Of The Programs' Conversations Becomes A Component (`lico-archive`)

- Status: done (local; see the report; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the module `archive_cli` that the executable reaches the command through, S4; the steps are marked)
- Branch: `phase/M28-P06b-archive-component`, on `phase/M28-P06a-procs-component` (`c5e0120`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06a (`lico-procs 0.0.1`); survey and order of P06 are in [its plan](20261211_17_M28-P06a_procs_component_plan.md)
- Version of the program: raised by one patch (0.9.55) in the last step; `lico-util` goes 0.0.4 to 0.0.5; the component starts at `lico-archive 0.0.1`

## What this phase is for

`conv_archive` is `lico archive` (`M25-P29`): Lico keeps its own byte-exact copy of every conversation of Claude, Codex and agy in a folder the person names, made by one steady process (a pass a minute after the host starts, then every half hour; or `lico archive --once`), never writing to a source and never deleting what it has kept. It is 1,364 lines of code with 530 of tests (27 tests, 7 files: `copy`, `manifest`, `pass`, `schedule`, `sha256`, `sources`, `mod`) and it names one other module of the host: `transfer`, for two functions that turn a unix time into a calendar date (`civil`) and ask the system for the offset east of UTC (`utc_offset`), at one place (`day_text`, the time of a pass in the status lines).

Those two functions are not about a transfer between sessions: they are about 55 lines of `std` and one C function (`localtime_r`) that sat in `transfer.rs` because it was the first module that needed them. Nine other places use them (`transfer` itself three times, `continuation` three, `ipc/{continued,bots_read,find_words}` and, from the window, five files that take `lico_host::transfer::civil` and `utc_offset`). `lico-util` already holds the other half of the time rules (`time::parse_iso8601_ts`, P05e), so they belong in `lico_util::time`. That cut removes the only edge of `conv_archive`, and it is also the one edge the window has into `transfer` for a time.

## SEEN IN CODE (2026-12-11)

- `transfer.rs:36-100`: `Tm` (`repr(C)`, the glibc `struct tm` with `gmtoff` and `zone`), `extern "C" fn localtime_r`, `pub fn utc_offset(secs) -> i64` (0 when the system cannot say), `pub struct Civil {year, month, day, hour, minute, second}` (`Debug, PartialEq`), `pub fn civil(secs, offset) -> Civil` (days-from-civil, inverted; negative times and any offset). One test checks it: `transfer/tests.rs:28` (`a_unix_time_is_a_calendar_time_with_the_offset_the_system_gave_and_before_1970_as_well`; nine cases: the epoch, one second before it, 2001-09-09, the leap day of 2000, 2100 has none, three offsets).
- Users: `transfer.rs` (185, 192, 275), `continuation.rs` (imports `civil` with `id7` and `lines_word`; 182, 187, 241), `ipc/continued.rs` (199, 244, 275), `ipc/bots_read.rs` (347, 466, 549), `ipc/find_words.rs` (55), `conv_archive/mod.rs` (119), the window: `gui/blocks.rs` (117), `gui/times.rs` (235), and the oracles and tests `gui/{scroll_oracle,times_oracle,times_tests}.rs`.
- `conv_archive`: `mod.rs` 313 (the command `run`, `status_lines`, `report_lines`, `bytes_text`, the folder of the person's setting), `pass.rs` 429 (the pass and its rules), `sources.rs` 220 (the three programs' folders and the walk), `copy.rs` 131 (the paced copy, the lock, `statvfs`, the fingerprints), `manifest.rs` 112 (the manifest of what was copied), `sha256.rs` 91 (a SHA-256 for the fingerprints and the manifest), `schedule.rs` 68 (the thread that runs a pass in a child process, in a `systemd-run` scope when there is one). It takes `serde_json`, `lico_util::flags` (`O_NOFOLLOW`) and the one edge above, and declares two `extern "C"` blocks (`copy.rs`: `posix_fadvise`, `statvfs`, `flock`; `mod.rs`: `nice`, `syscall`, to lower its own priority).
- Users of `conv_archive` outside it: `src/host/lico/src/main.rs:32` (`conv_archive::run`, the command `lico archive`), `host.rs:175` (`conv_archive::start_schedule`), and `records/tests.rs` (`conv_archive::sha256::hex_of`, the SHA-256 of what each compressed frame decodes to; the comment there says "until it is a component"). `tests/test_archive_cli.py` runs the real executable (class L3, a private home, no host, no window) and stays as it is.
- External programs: the tests build the command of `systemd-run` but never run it; nothing external is needed.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

### `lico-util 0.0.5` (`time`)

| Part | Content |
|---|---|
| Public API | `time::{civil, utc_offset, Civil}` next to `parse_iso8601_ts`; the same names, signatures and behaviour as in `transfer.rs`. `Tm` and `localtime_r` stay private. |
| Invariants | `civil(secs, offset)` is the calendar of `secs + offset` for any `i64` the arithmetic holds (before 1970 too; 2000 is a leap year, 2100 is not); `utc_offset` is the system's offset at that moment and 0 when the system cannot say; neither reads a file or the environment. |
| Contract tests | the moved test (nine cases) and two new ones: `civil` is the inverse of `parse_iso8601_ts` over a few hundred times from 1970 to 2100 with three offsets, and `utc_offset` is a whole number of seconds within a day of UTC for a handful of times (the zone of the machine is not asserted). |

### `lico-archive 0.0.1`

| Part | Content |
|---|---|
| Purpose | Keep a byte-exact copy of every conversation the programs (Claude Code, Codex, agy) keep, in a folder the person names, made by one steady pass that is paced and bounded, never writes to a source and never deletes what it has kept; and say, in counts and sizes only, what a pass did. It owns the command `lico archive` (`run`) and the schedule; it reads no conversation, only copies the files. |
| Public API (names to be settled from the compiler; SEEN today) | `run(&[String]) -> i32` (the command), `start_schedule()`, `pass(&Config, &[Root]) -> io::Result<Report>`, `Config`, `Report`, `report_lines`, `status_lines`, `bytes_text`, `DEFAULT_EVERY_SECS`, `USAGE`, `sha256::{Sha256, hex_of}` (the host's `records` test takes the hash). Everything else stays private. |
| Invariants and errors | A source is only read, through no link (`O_NOFOLLOW`), and never written; a copy is byte-exact and appended; nothing kept is deleted; the folder is owner-only and outside every repository; a pass is paced (`--rate`), leaves room (`--min-free`), waits for a quiet file (`--quiet`) and takes a lock so that two passes never run at once; the output has counts and sizes only, never a name or a word of a conversation. |
| Dependencies | `lico-util` (`flags`, `time`), `serde_json`; nothing of the host. |
| Versioning | A change of the manifest format, of what a pass may touch, or of the exit codes of `run` is a new version; the host pins `=0.0.1`. |
| Contract tests | `tests/contract.rs`: a pass copies the files of the three programs and a second pass copies only what grew; a source is not written; a link is skipped and said; `run` with no folder prints how to set one and exits as before; the SHA-256 of the standard vectors. The 27 unit tests move with the code. |
| Pattern | A move of a module with one edge, after the edge is cut by moving the function down (not by an inversion). The schedule starts a child process of the program itself (`current_exe`), which is the program's business and stays. |

## Steps

1. [x] S1 `lico-util 0.0.5`: `civil`, `utc_offset`, `Civil` into `time.rs` (`git mv` is not possible for a part of a file: the lines are moved by hand and the test with them), the contract tests, `SPEC.md` of `lico-util`, receipt.
2. [x] S2 The nine callers and the window's five files by prefix (`lico_util::time::...`); `transfer.rs` loses the lines, `continuation.rs` its import; no re-export is left in `transfer`.
3. [x] S3 `components/archive/` (manifest, `SPEC.md`, the seven files and the tests moved with `git mv`, `mod.rs` becomes `lib.rs`, the names the compiler asks for `pub`), `tests/contract.rs`.
4. [x] S4 The host: `lib.rs` drops `pub mod conv_archive`; `main.rs` reaches the command through the one-line module `archive_cli` (`pub use lico_archive::run;`, found in S5: naming the component in the dispatch of the executable would select the whole binary's tests on every change of the component); `host.rs` `lico_archive::start_schedule`; `records/tests.rs` the hash from the component; manifests.
5. [x] S5 Testmap (the `conv_archive` line goes, `archive_cli = ["cli", "host"]` comes), `tests/test_selection.py`, receipts of `lico-util`, `lico-archive` and the five components that name `lico-util` as a dependency (`lico-text`, `lico-agy-store`, `lico-claude-record`, `lico-sayings`, `lico-records`: they re-record, because the receipt covers what a component depends on), `check`, `graph`, `verify`; measure; patch 0.9.55, CHANGELOG, the report, the milestone row.

## Acceptance

`lico-util` and `lico-archive` build and test alone; every moved test is still there (counts before and after in the report); the host and window tests are green; the cold host test build is compared with the commit before **run again in the same session** (the 45 MiB rise of P06a is not yet explained, so a single figure from the last report is not a baseline); the release program links at 0.9.55 and `tests/test_archive_cli.py` passes through it; `lico archive --once` on a private home gives the same lines before and after (counts only); `drift check` is run before publication.

## Personal data and security

`lico archive` copies the owner's conversations: that is its purpose and it stays on the machine, in a folder the person names, owner-only. The tests use a private home with invented files; no real conversation is read. The one real run is `lico archive --dry-run` on a private home, never on the owner's. The output of a pass has counts and sizes only (pinned by a test that exists today and moves with the code).

## Manual inspection

No screen changes (the status lines of `lico archive --status` print the time of the last pass through the moved `civil`). The check is `tests/test_archive_cli.py` and the window's time tests (`times_tests`, the oracles), which compare the stamps with `civil` and `utc_offset`.

## Risks, said to the owner

- Nine call sites and five window files change a prefix: mechanical, compiler-checked; no re-export is left behind, so a miss is a compile error.
- `lico-util` is a dependency of every component: a new version of it re-records six receipts (its own and the five above) and, with the `Cargo.lock` change, makes every component due in the hook once; under load that breaches the 300 s hook, so the commit waits for a quiet machine (the limit is not raised).
- `localtime_r` reads the zone of the process: the tests of the window already depend on that and stay as they are.
- `bytes_text` of the archive formats sizes like `lico_util::size::size_text` almost but not exactly; I do not merge them in this phase (a behaviour change).
