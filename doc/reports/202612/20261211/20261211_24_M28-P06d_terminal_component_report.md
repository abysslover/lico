# M28-P06d Report: The Terminals Are A Component (`lico-terminal`), With The Host's Two Edges Left In A Small Module

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_23_M28-P06d_terminal_component_plan.md](../../../plans/202612/20261211/20261211_23_M28-P06d_terminal_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06d-terminal-component`, on `main` (`e41f7d2`); the plan is `eb3d5dc`
- Program version: 0.9.57

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/terminal/` (`lico-terminal 0.0.1`; dependencies `lico-vt`, `lico-procs`, `lico-util`, `serde_json`; not the driver port): the five files of the module and its tests moved with `git mv` (`mod.rs` became `src/lib.rs`), `ops.rs` lost the `Ops` impl and its import of the port, the names the host uses are `pub use`d from `lib.rs` (`Terminals`, `Host`, `NAMES`, `valid`, `valid_tab_id`, `child_env`, `choose_shell`, `MAX_TERMINALS`, `MAX_INPUT`, `DEFAULT_SIZE`; the pty, the table's rows, the key encoding and the reader of what runs in the foreground stay private); `SPEC.md`; 37 unit tests moved (31 in `src/tests.rs`, 6 in `src/tests/agent_tests.rs`) and 8 contract tests (`tests/contract.rs`). |
| S2 the host | `terminal.rs` (37 lines): a struct `Port` that implements the port's `Ops` for the component, with the downcast of the handle first and the host's `folders::check_folder` handed to `Terminals::run`, and `register()`; `main.rs` is unchanged (`terminal::register()`); `terminal_hubs_tests.rs` (4 tests); `lib.rs` and `hostd/Cargo.toml` name the component. |
| S3 testmap and selection | `terminal_hubs_tests = ["host"]` added; `tests/test_selection.py` has `lico-terminal` in the set for a `Cargo.lock` change; the classifier of staged paths names no file that would select everything; `tools/` and `tests/` were searched for what names the module before staging (only `main.rs`'s `terminal::register()`, which is unchanged, and the Python tests of the real executable). |
| S4 receipt | `cargo xtask test lico-terminal --record` (45 passed, 7.68 s of 30, peak 9.1 MiB of 256, compile 2.9 s); `check`, `graph`, `verify` clean. No other component depends on it, so no other receipt moved. |
| S5 version | 0.9.57 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## Measured (one run each unless said, said as it is)

| | Before (the commit before, run again in this session) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,130 MiB | 1,102 MiB (434 MiB under the bound of 1,536) |
| Build after a host edit | 767 MiB (P06c) | 738 MiB |
| Build after a window edit | 686 and 684 MiB (P06c) | 685 MiB |
| Component test build | | `lico-terminal` 216 MiB |
| Tests | 2,535 | 2,545 (926 + 1,006 + 117 + 106 + 55 + 22 + 19 + 44 + 44 + 39 + 17 + 44 + 11 + 34 + 16 + 45) |
| Release program (built the same way, in the dirty tree; 48 s, 833 MiB) | 15,555,504 bytes | 15,555,696 bytes (+192), the same 6 warnings (3 in the host library, 3 in the window) |
| `lico-terminal` alone | | 45 tests in 7.68 s, peak 9.1 MiB for the run |
| Host graph | 216 modules, biggest cycle 52 | 210 modules, biggest cycle 52, 418 production edges |
| Test selection for a change inside it | 66 cargo prefixes, 185 Python files | its own 45 tests, 3 prefixes (`terminal::`, `terminal_cli::`, `terminal_hubs_tests::`), 180 Python files |

None lost. The host went from 1,041 to 1,006 listed tests: of the 39 tests of the module, 37 moved and 2 stay as the host's (rewritten to use the component), and 2 new ones are the host's too. The component has the 37 and 8 new, so the total moves by -39 + 4 + 45 - 0 = +10 (2,535 to 2,545).

## Changes of the code tried against the tests

Component (`private/scratch/202612/20261211/00010_m28_p06d_mutants/mutants.sh`, one change at a time, each restored after): the shell asked for replaced by another when it is not executable; `BASH_ENV` added to the list given to a shell (the first try did not compile, the list is a fixed-size array, and the second try with the size changed failed the test as it should); the limit of terminals raised to nine; `close_all` that closes nothing; two payloads of an input allowed; every `LICO_*` name given to a shell; the host's check of a folder not asked; the limit not enforced. All eight fail at least one contract test.

The host's module (`mutants_host.sh`): the error of the downcast changed; the host's folder check replaced by "any folder"; `stop` that does nothing; the validator that always says yes; no names. All five fail at least one of the hub tests (the last one fails two).

## Deviations, said plainly

1. **The selection of tests gets narrower, as it does for every component.** A change inside the module selected 66 prefixes and 185 Python files, a change inside the component selects its own 45 tests, three prefixes and 180 Python files. The hubs through the port stay checked by `driver_hubs_tests`, `ops_hubs_tests`, the four tests of `terminal_hubs_tests` and the Python tests that open a real terminal through the executable (`tests/test_terminal_cli.py`, `tests/test_terminal_tab.py`); the whole suite runs for a change of `Cargo.lock`.
2. **`ops_accept` is gone; the command line's test asks the component.** The plan kept a `cfg(test)` function `ops_accept` in the host module for `terminal_cli.rs`. Looking at the selection I saw that with it a change of the validator would not select the command line's test (the test named the host module, not the component), so `terminal_cli.rs` asks `lico_terminal::valid` itself and the function was removed. Same assertion, one name changed.
3. **The host's hub tests are four, not two.** The two the plan named moved as they were. Two are new: the handle that is not the host's `Shared` fails every operation with `spawn_failed` before anything is looked at (the downcast comes first, as it did), and the port serves the names, asks the component's validator and its `stop` ends every terminal and releases every watch. The second exists because the unit test that ended the terminals "as the host stops" went through `Ops::stop`, which the component no longer has; without it the glue's `stop` would have had no test at all. `Port` is `pub(crate)` with a `new()` so the tests can build their own and the registry stays the process's (a second registration would replace the table that the other test uses).
4. **One line of a moved test changed.** `lico_driver::Ops::stop(&*rig.terminals)` became `rig.terminals.close_all()` (what `stop` calls). Nothing else of the 37 moved tests changed except `crate::terminal::agent::` to `crate::agent::` in six lines of the nested module.
5. **A moved test leaves a process behind for up to 30 seconds, by design, and I did not change it here.** `a_shell_that_ended_has_no_agent_even_while_an_agent_it_started_still_holds_the_pty` starts a copy of `sleep` named `agy` that ignores the hangup, so that it holds the pty after the shell ended; the program ends by itself after 30 s. `pri-heavy` reports "the job left 1 process(es) behind in its scope; they were stopped" for the component's tests. It was the same in the host's test binary. Ending it at the end of the test is a change of a test and not of the move; it is listed for the re-look of the host's tests in P08.
6. The release program is 192 bytes larger; as in the phases before I cannot say why it moves by so little or so much each phase.
7. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, and the 1,536 MiB build guard.

## Open observations (not done here)

- Everything from the P06b report that was left open is still open (`bytes_text`, five private `O_NOFOLLOW` copies, the `external` line of `lico-util`).
- `lico-terminal` has `external = ["sh", "sleep"]` for its tests; the component itself starts only the shell the host asks for.

## Not done

P06e to P06g, P07, P08. `drift check` before publication (P06d is local, on `main`).
