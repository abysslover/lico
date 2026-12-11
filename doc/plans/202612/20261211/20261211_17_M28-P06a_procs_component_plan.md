# M28-P06a Plan: The Processes A Host Starts For Its Sessions Become A Component (`lico-procs`)

- Status: done (local; see the report; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the acceptance line on the cold build is marked missed after the measure, see the report)
- Branch: `phase/M28-P06a-procs-component`, on `phase/M28-P05f-records-component` (`99b237b`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05f (`lico-records 0.0.1`)
- Version of the program: raised by one patch (0.9.54) in the last step; the component starts at `lico-procs 0.0.1`

## What this phase is for

P06 of the milestone ("the rest of the apex: browser, terminal, agy, local, `conv_archive`") is six cuts of very different size, so it is lettered the way P05 was. The survey of 2026-12-11 (`private/scratch/202612/20261211/00007_m28_p06_survey/edges.py`, lines of production code / of tests, the other top-level modules each one names):

| Module | Code / tests | Names |
|---|---|---|
| `procs` | 98 / 0 | nothing |
| `conv_archive` | 1,364 / 530 | `transfer` (2: the calendar conversion `civil` and `utc_offset`) |
| `terminal` | 844 / 920 | `core` (1), `driver` (2), `folders` (1), `procs` (3) |
| `local` | 628 / 557 | `calls`, `codex`, `core`, `driver`, `ipc`, `keyring` (9), `mcp`, `notify`, `session`, `tools`, `transfer` |
| `agy` | 1,366 / 863 | `calls`, `core`, `driver`, `folders`, `mcp`, `notify`, `offered` (5), `procs`, `registry`, `session`, `tools` (3), `transfer` |
| `browser` | 3,618 / 1,296 | `core`, `driver` (7), `pages` |

The order is lowest first: P06a `procs` (a leaf; `terminal` and `agy` take it, so it goes before them), P06b the calendar conversion down to `lico-util` and `conv_archive` as a component (one edge, which that cut removes), P06c `terminal`, P06d `local`, P06e `agy`, P06f `browser`. Each of the later four needs its edges to the hub (`core`, `driver`, `session`) looked at with its own plan; if one needs a behaviour change, or is too big, it stops and is reported (the milestone's rule). This plan is P06a only.

`procs` is what the host uses to start and stop the programs it hosts: the one thread that spawns every provider (the parent-death signal follows the thread that created the child, so a request thread that ends must not be the parent), the list of provider processes with the start time of each, kept outside every session lock, and the signal that reaches a whole group only while the pid is still the process that was noted. It is std only (plus three C functions: `kill`, `prctl`, `setsid`) and has no test of its own: the one test that checks it (`signal_group`) sits in the tests of `terminal`.

## SEEN IN CODE (2026-12-11)

- `procs.rs` is 98 lines: `init_spawner`, `spawn_provider_process` (public), `note_provider`, `start_time`, `signal_group`, `end_listed_groups`, `spawn_agent` (`pub(crate)`), private `stat_start_group`, the statics `SPAWNER` and `PROVIDERS`, and the three `extern "C"` functions. It names nothing of the host.
- Users: `core.rs` re-exports `init_spawner`, `spawn_provider_process` and `note_provider`, uses `end_listed_groups` (the stop of all providers) and `spawn_agent` (`core::start_agent`); `codex.rs`, `claude.rs` and `login.rs` call `core::spawn_provider_process`; `host.rs` calls `core::init_spawner`; `agy/mod.rs:220` calls `procs::spawn_provider_process`; `terminal/pty.rs:211-212` calls `spawn_agent` and `note_provider`; `terminal/tab.rs` calls `start_time` and `signal_group`; `core/tests.rs:18` calls `note_provider`.
- The tests: `terminal/tests.rs:714` (`a_signal_reaches_a_group_only_while_the_pid_is_the_process_that_was_noted_and_leads_its_group`) tests `signal_group` and `start_time` alone and moves; `terminal/tests.rs:222` takes `procs::init_spawner` to start a spawner for the terminal tests.
- `tests/testmap.toml` has the line `procs = ["host"]`.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Start the programs a host hosts and stop them: one long-lived thread spawns every provider process (so the parent-death signal does not follow a request thread), a provider gets its own process group and dies with its host, the providers of this host are listed with their start times outside every session lock, and a stop reaches a group only while the pid is still the process that was noted. It owns no session, account or socket; it is std and three C functions. |
| Public API (names SEEN) | `init_spawner()`, `spawn_provider_process(Command) -> io::Result<Child>`, `spawn_agent(Command) -> io::Result<Child>` (a spawn on the spawner thread without the provider setup: the terminal's shell, `core::start_agent`), `note_provider(pid)`, `start_time(pid) -> Option<String>`, `signal_group(pid, start, signal) -> bool`, `end_listed_groups()`. `stat_start_group`, `SPAWNER` and `PROVIDERS` stay private. Seven names are `pub` where five were `pub(crate)`. |
| Invariants and errors | Every child of `spawn_provider_process` and `spawn_agent` is created by the spawner thread; a spawn before `init_spawner` is a programming error (`expect("spawner")`, as it was); a stopped spawner is the error `spawner stopped`. A provider has `PR_SET_PDEATHSIG` = SIGKILL and its own session (so a process group it leads). `signal_group` signals the group only when `/proc/<pid>/stat` says the start time is the noted one and the pid leads its group (a reused pid, a follower and a gone process are `false`, never a signal). `end_listed_groups` forgets nothing it did not check: a pid whose start time changed is not signalled; `note_provider` forgets the providers that ended. A process whose `/proc` entry cannot be read has no start time. |
| Dependencies | `std` only. Nothing of the host. |
| Versioning | Any change of which signal goes to whom, of the group a provider gets, or of when a pid counts as the same process is a new version; the host pins `=0.0.1`. |
| Contract tests | `tests/spawner.rs` (a child of `spawn_provider_process` runs, leads its own process group and is listed with its start time; `spawn_agent` runs a command and reports its failure; `init_spawner` twice is harmless), `tests/end_groups.rs` (`end_listed_groups` ends the group of a noted provider with the processes it started and leaves a process that was not noted), `tests/uninitialised.rs` (a spawn before `init_spawner` panics with `spawner`). Each file is its own process, because the list of providers is the process's. Unit tests: `signal_group` (the moved test), `start_time` of a process that does not exist is none and of a live one is the same on two calls. |
| Pattern | A move of a leaf. The spawner and the list stay process-wide statics, as they were: the host has one, and a port to hold them would be a behaviour change. |

## Steps

1. [x] S1 `components/procs/` (manifest, `SPEC.md`, `procs.rs` becomes `src/lib.rs` with `git mv`, the seven names `pub`, a `testing`-less component: the host's tests use only the public names), unit tests (the moved test) and `tests/{spawner,end_groups,uninitialised}.rs`.
2. [x] S2 The host: `procs` is gone as a module; `core.rs` takes `lico_procs::{...}` for what it re-exports and uses; `agy/mod.rs`, `terminal/{pty,tab,tests}.rs` and `core/tests.rs` by prefix.
3. [x] S3 Testmap (the `procs` line goes; the component graph selects it), `tests/test_selection.py` (the set for a `Cargo.lock` change).
4. [x] S4 Receipt (`lico-procs`), `check`, `graph`, `verify`; measure (cold host test build, host edit, window edit, tests, release).
5. [x] S5 Patch 0.9.54, CHANGELOG with the measure, the report, the milestone rows (P06 lettered).

## Acceptance

The component builds and tests alone; the moved test is still there and passes in the component (counts before and after in the report); the host tests are green; the cold host test build is not larger than the 1,170 MiB of P05f (sampling resolution is 1 MiB) (MISSED: 1,211 and 1,216 MiB, the commit before measured again 1,165; the bound of 1,536 holds; said in the report); the release program links at 0.9.54 and the terminal tab opens and closes a shell (`tests/test_terminal_*.py`, run by the chunk routine); `drift check` is run before publication.

## Personal data and security

No personal data. The component starts processes and sends signals to process groups: the check that the pid is still the noted process before a signal is the safety property, and it is pinned by the moved test and by the new ones. The new tests start only `sleep` and `sh` that they made themselves and signal only the groups of those; no test signals the group of the test process.

## Manual inspection

No screen changes. The check is the real run of the Python tests that open and close a terminal and a provider (`test_terminal_*`, `test_running_elsewhere`), by the chunk routine.

## Risks, said to the owner

- `end_listed_groups` kills every group in the process-wide list: its test must live alone in its process (`tests/end_groups.rs`), or it would end the children of another test.
- A component of 98 lines is small, but it is the only owner the unsafe code that starts and kills processes has; it has no test of its own today. The tests are written to pin what is there, not to change it.
- Seven names become `pub`: nothing else of the host's surface changes.
