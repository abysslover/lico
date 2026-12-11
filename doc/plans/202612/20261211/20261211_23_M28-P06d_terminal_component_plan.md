# M28-P06d Plan: The Terminal Becomes A Component (`lico-terminal`), With The Host's Two Edges Left In A Thin Adapter

- Status: done (local; see the report; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (what the cut did differently from this text is in the report, deviations 1 to 3; the steps are marked)
- Branch: `phase/M28-P06d-terminal-component`, on `main` (`e41f7d2`: P05b to P06c are published, PR #26); the plan is `eb3d5dc`
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06c (`lico-driver 0.0.1`); the survey of P06 is in [the plan of P06a](20261211_17_M28-P06a_procs_component_plan.md) and its renumbering in [that of P06c](20261211_21_M28-P06c_driver_component_plan.md)
- Version of the program: raised by one patch (0.9.57) in the last step; the component starts at `lico-terminal 0.0.1`

## What this phase is for

`terminal/` is the adapter of the terminal tab (`M23-P02`): the host opens a shell on a pty, keeps the emulator (`lico-vt`) that reads what the shell writes, and answers seven socket-only operations (`terminal.open`, `.list`, `.close`, `.input`, `.resize`, `.watch`, `.text`). It is 844 lines of code in six files and 902 lines of tests (`tests.rs` 779 and `tests/agent_tests.rs` 123; 39 tests, 6 of them in the nested module for the agent in the foreground). Of the eleven modules of the host that P06a's survey listed as its edges, nine are components or ports by now (`procs`, `driver`; `lico-vt`, `lico-util` were there already); two remain.

## SEEN IN CODE (2026-12-11)

- The production code of the six files (`agent.rs` 65, `encode.rs` 58, `mod.rs` 22, `ops.rs` 247, `pty.rs` 214, `tab.rs` 238) names **two things of the host, both in one place** (`ops.rs:241-242`, in `impl Ops for Terminals::call`): the downcast of the type-erased handle to the host's `crate::core::Shared`, and `crate::folders::check_folder(&shared, path)`, which is what `terminal.open` asks to turn a folder into a place a session may start in. Everything else is `std`, `serde_json`, `lico-vt`, `lico-util` (`base64`), `lico-procs` and `lico-driver`.
- `ops.rs` already has the seam: `Host<'a> { folder: &dyn Fn(&str) -> Result<String, &'static str>, vars }` is **given to `Terminals::run`**, "so that a test can give its own"; `Host::of_process(folder)` takes the process's own environment. So the folder check is already injected; only the one `Ops::call` knows where it comes from.
- Users of `terminal` outside it: `main.rs` (`terminal::register()`), `terminal_cli.rs` (`crate::terminal::ops_accept`, a `cfg(test)` function that asks `ops::valid` whether the host accepts what a command line builds), `lib.rs` (`pub mod terminal; mod terminal_cli;`). The window's `gui::terminal` is its own module and shares only the name. The graph test of the tools (`tools/xtask/tests/tools.rs`) names `terminal::register()` of `main.rs`.
- The tests (`terminal/tests.rs`): 33 in the file and 6 in the nested `agent_tests`; of them **two reach into the host**: `the_operations_are_listed_and_all_of_them_are_socket_only` (`core::OPS`, `admin::SOCKET_ONLY_OPS`: the host's lists) and `the_socket_opens_a_terminal_and_the_http_door_never_does` (`driver_hubs_tests::shared`, `ipc::{valid_request, dispatch_request}`). The other 37 use the pty, `Terminals::run` with a `Host` of their own, the emulator and the spawner of `lico-procs`. The 39 run in 7.4 s in the host's test binary (the same run of this session).
- `tests/testmap.toml`: `terminal = ["host"]`, `terminal_cli = ["host"]`; `tests/test_terminal_cli.py` and `tests/test_terminal_tab.py` run the real executable and the window (areas `cli`/`gui` and `host`), and stay.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Open a shell on a pty, keep the emulator that reads what it writes, and answer the seven operations on the terminals of one host: a table of at most eight terminals, each with a reader, a scrollback, a seq that tells a watcher what changed, a close that hangs the group up first and ends it after a second. It runs as the person and gives the shell a short list of names of the host's environment and nothing else. It knows nothing of sessions, accounts, sockets or the host's lists of operations; the folder it opens in is checked by whoever hosts it. |
| Public API (SEEN; names are `pub` today inside private modules; PROPOSED: the ones below are public, the rest private) | `Terminals` (`new() -> Arc<Terminals>`, `run(op, request, &Host) -> Result<Map, &'static str>`, `close_all()`), `Host` (`folder`, `vars`, `of_process(folder)`), `NAMES` (the seven names), `valid(op, request)` (the one check of a request both doors use), `valid_tab_id`, `child_env(vars)`, `choose_shell(asked, env_shell, is_exec)`, `MAX_TERMINALS` (8), `MAX_INPUT` (65,536), `DEFAULT_SIZE` ((80, 24)). `Tab`, `Master`, `pty::*`, `encode::*`, `agent::*` stay private. |
| Invariants and errors | The shell gets exactly the names of the short list (and the families `LC_*`, `XDG_*`, and `LICO_SOCKET`), plus `TERM` and `COLORTERM`, and never `BASH_ENV` or a key the host was started with; the shell asked for must be an executable file, else `shell_missing`, and is never replaced; the ninth terminal is refused (`tab_limit`) and a closed one makes room; an unknown tab is `unknown_tab`; a request holds exactly the fields of its operation (`valid`); an input is at most 64 KiB of text or of bytes; a close hangs the group up, wakes a stopped shell to hear it and kills what ignores the hangup after one second, and frees the pty; input to a shell that ended is refused even while a program it started holds the pty; every watch is released by a close and by `close_all`. Errors are `&'static str` codes of the protocol, unchanged. |
| Dependencies | `lico-vt` (the emulator), `lico-procs` (the spawner thread, `spawn_agent`, `start_time`, `signal_group`), `lico-util` (`base64`), `serde_json`; nothing of the host. The component does **not** take `lico-driver`: `Terminals` is not an `Ops`, the port is the host's. `external = ["sh", "sleep"]` (the tests start shell scripts; to be settled from the tests). |
| Versioning | A change of an operation's fields or replies, of the environment list, of the limits, or of how a close ends a group is a new version; the host pins `=0.0.1`. |
| Contract tests | `tests/contract.rs`, public names only, a shell script on a real pty: open, list, input, watch, text and close round trip through `run`; the folder is the one `Host` gave (an error of the check is the reply and nothing starts); the ninth is refused and a close makes room; `valid` accepts exactly the fields of each operation; `child_env` gives the short list and nothing else; `choose_shell` never replaces the shell asked for; `close_all` ends every terminal. The 37 unit tests move whole. |
| Pattern | A move of a module whose one edge is already an injected function: the component keeps `Host` as the port, and the host's glue (the `Ops` impl with the downcast and `check_folder`) stays in the host as a module `terminal.rs` of about 40 lines. The downcast stays in front of everything, as it was, so a handle of another type still fails with `spawn_failed` for every operation, not only for `open`. |

The host's `terminal.rs` keeps `register()` (called from `main.rs` as before); its two tests stay with the hubs in `terminal_hubs_tests.rs`. (Done differently: no `ops_accept`, `terminal_cli.rs` names `lico_terminal::valid` itself; and two more hub tests, the handle that is not the host's and the port's names, validator and stop. Report, deviations 2 and 3.)

## Steps

1. [x] S1 `components/terminal/` (manifest, `SPEC.md`, the six files moved with `git mv`, `mod.rs` becomes `lib.rs` and `ops.rs` keeps its name, the 37 unit tests in `src/tests.rs`), `tests/contract.rs`; changes of the code tried against the tests.
2. [x] S2 The host: `terminal.rs` (the `Ops` glue, `register`, `ops_accept`), `terminal_hubs_tests.rs` (the two tests that reach into the host), `lib.rs`, `hostd/Cargo.toml`.
3. [x] S3 Testmap (`terminal_hubs_tests = ["host"]`), `tests/test_selection.py` (the set for a `Cargo.lock` change), the classifier of staged paths, and a search of `tools/` and `tests/` for what names the module (the lesson of P06c).
4. [x] S4 Receipt (`lico-terminal`), `check`, `graph`, `verify`; measure (the cold host test build against the commit before in the same session, host edit, window edit, tests, release); the real run of `tests/test_terminal_cli.py` and `tests/test_terminal_tab.py` through the chunk routine.
5. [x] S5 Patch 0.9.57, CHANGELOG with the measure, the report, the milestone row, the plan done.

## Acceptance

`lico-terminal` builds and tests alone within its budget (256 MiB, 30 s) (met: 45 tests in 7.68 s, peak 9.1 MiB); every moved test is still there (counts before and after in the report) (met: 37 of 39 moved, the other 2 are the host's hub tests); the host and window tests are green; the cold host test build is compared with the commit before run again in the same session (met: 1,130 to 1,102 MiB); the release program links at 0.9.57 and the terminal tab opens a shell, shows what it writes and closes it (`tests/test_terminal_*.py`); `drift check` is run before publication.

## Personal data and security

The terminal is a shell that runs as the person; nothing in this phase widens that. The environment the shell is given (the short list, no `LICO_*` except the socket, no `BASH_ENV`) and the refusal of `POST /v1` for all seven operations are the security properties: the first is pinned by the moved tests and by a contract test, the second by the test that stays in the host. The tests start only shell scripts they wrote themselves, in a private temporary folder, and signal only the groups of those.

## Manual inspection

No screen changes; the window's terminal tab talks to the same operations. The check is the Python tests that open a terminal through the real executable.

## Risks, said to the owner

- Thirty-seven tests start real shells on real ptys and count the process's pty descriptors, so they run one at a time; in a component of their own they must still fit 30 s (they take 7.4 s in the host's binary today). If they do not, I stop and say so, never raise the budget.
- The `Ops` glue moves out of the component, so the component's contract tests call `run` with a `Host` and not `Ops::call`: the downcast and the folder check of the host are tested by the test that stays in the host (`terminal_hubs_tests`).
- The selection of tests gets narrower for a change inside the component, as in P06c: it selects its own tests and the host module that names it (`terminal`, `terminal_hubs_tests`, `terminal_cli`).
