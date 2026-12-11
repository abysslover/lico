# M28-P06c Report: The Driver Port Is A Component (`lico-driver`), Before The Adapters That Plug Into It

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_21_M28-P06c_driver_component_plan.md](../../../plans/202612/20261211/20261211_21_M28-P06c_driver_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06c-driver-component`, on `phase/M28-P06b-archive-component` (`cfe6bd7`); the plan is `b68968a`
- Program version: 0.9.56

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/driver/` (`lico-driver 0.0.1`, one dependency: `serde_json`): `driver.rs` became `src/lib.rs` with `git mv`, its four unit tests moved to `src/tests.rs`; `SPEC.md`; four contract files, one per list because each list is the process's (`tests/drivers.rs` 5, `tests/ops.rs` 4, `tests/listening.rs` 1, `tests/parse.rs` 2 = 12 new tests). Nothing became `pub` that was not (every name of the module already was), nothing new is public. |
| S2 the host and the window | `pub mod driver` is gone from `lib.rs`; `crate::driver::` and `lico_host::driver::` became `lico_driver::` in 34 files of the host (94 uses) and in the window's `gui/local_rows.rs`; no re-export is left, so a miss was a compile error (none was missed: the first `cargo check --workspace --tests` was clean apart from the warnings that were there before). `lico-host` and `lico-gui` name the component in their manifests. The one line of the executable that named the port (`driver::register(Local::new(Keyring))`) is `local::register()` now, written once in `local/mod.rs` like `terminal::register()` and `board_ops::register()`; `main.rs` calls it at the same point, so the executable takes no new dependency and names no port. |
| S3 testmap | the `driver = ["host"]` line is gone (`driver_hubs_tests` stays: it tests the hubs through the port); `tests/test_selection.py` has `lico-driver` in the set for a `Cargo.lock` change; the classifier of staged paths names no file that would select everything. |
| S4 receipt | `cargo xtask test lico-driver --record` (16 passed, 0.01 s, compile 2.5 s); `check`, `graph`, `verify` clean. No other component depends on it, so no other receipt moved. |
| S5 version | 0.9.56 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, `spec/host-gui.md` (1.0.2: the window's table loses the `driver` row, `main.rs` takes 13 modules), the milestone rows (P06 renumbered, P06c built), the plan (done, 1.0.1). |

## The order of P06 changes (renumbered, nothing added)

Looking at the edges of `terminal` for the plan showed that every one of the four adapters names `driver`, so none of them can leave the host while the port is a module of it. The port is 236 lines, names nothing of the program, and is the smallest piece: it goes first. P06 is now P06c driver, P06d terminal, P06e local, P06f agy, P06g browser (it was c to f without the port).

## Measured (one run each unless said, said as it is)

| | Before (the commit before, run again in this session) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,149 MiB | 1,126 MiB (410 MiB under the bound of 1,536) |
| Build after a host edit | 792 MiB (P06a), 767 MiB (P06b) | 767 MiB |
| Build after a window edit | 686 and 683 MiB (P06b) | 686 and 684 MiB |
| Component test build | | `lico-driver` 153 MiB |
| Tests | 2,523 | 2,535 (926 + 1,041 + 117 + 106 + 55 + 22 + 19 + 44 + 44 + 39 + 17 + 44 + 11 + 34 + 16) |
| Release program (built the same way, in the dirty tree; only the four crates that changed were rebuilt, so 45 s and 829 MiB are not comparable with the 2 min 16 s of the last phase) | 15,556,048 bytes | 15,555,504 bytes (-544), the same 6 warnings (3 in the host library, 3 in the window) |
| `lico-driver` alone | | 16 tests in 0.01 s, 153 MiB for the test build |
| Host graph | 217 modules, biggest cycle 52 | 216 modules, biggest cycle 52, 418 production edges |

None lost. The host went from 1,045 to 1,041 listed tests: the four tests of the port moved (the last one, which scanned the module's own source for paths into other modules, became a test of the manifest, see below). `lico-driver` has those four and twelve new, so the total moves by -4 + 16 = +12.

## Changes of the code tried against the tests

Eight changes of the code, one at a time, each restored after: the replacement of a driver of the same kind removed; the replacement of an adapter changed from "the whole earlier adapter" to "an adapter that lists the same names"; `stop_all` made to hold the registry while an adapter is told; the check that a port is listed once removed; the loopback check of an endpoint removed; the default `alive` made false; the default `takes_folder` made true; `ops_valid` made always true. All eight fail the tests. Four of them (the first, the loopback check, `alive`, `takes_folder`) were run again with the unit tests left out, to see that the contract files fail alone: all four fail (my first run of that said the loopback change survived, which was my filter: the failing test's name has digits in it, and the filter did not match them; the second run, with the right filter, shows it failing).

## Deviations, said plainly

1. **The selection of tests gets narrower, and the plan first said it would not.** A change of the module `driver` selected 67 test prefixes of the host and the window (nearly all: every module reaches the port through `core` or `session`) and 185 of the Python test files. A change of the component selects 17 prefixes (the host modules that name it, the two hub tests, and `gui`) and 181 Python files, plus its own 16 tests. That is the rule of the component graph (a component is tested by its own tests and its consumers run theirs), the same that the other 29 components have; the hubs through the port stay checked by `driver_hubs_tests`, `ops_hubs_tests` and the modules that name the port, and the whole suite still runs for a change of `Cargo.lock`. The plan said "no selection gets narrower" and was corrected in its 1.0.1.
2. **One line of `main.rs` moved into the host (`local::register()`).** The plan stated it; it is in this list because it is the only place where a line of the executable changed. Same call, same point in `main`.
3. **The test that scanned its own source is a test of the manifest.** In the host it read the module's text and asserted no `crate::` or `super::`; in a crate `crate::` is its own items and the check would mean something else. The invariant (the port depends on nothing of the program) is now fenced by the manifest, and the test reads the manifest and asserts the only dependency is `serde_json`; it fails when a dependency is added (not tried against a real change in this phase: the assertion compares the list, and the list is what it reads). That is a re-statement, not a weakening, and it is said here because a test was rewritten.
4. The release program is 544 bytes smaller; as in the phases before I cannot say why it moves by so little or so much each phase.
5. **A test of the tools named the old shapes and was adapted, found by the commit hook, not by me before.** `the_adapter_of_the_local_kind_and_the_port_stay_outside_the_cycle_of_the_hubs` (`tools/xtask/tests/tools.rs`) asserted that `main.rs` contains `local::Local::new` (the executable is what names the adapter) and two things about a module `driver` (not in the cycle; depends on nothing of the program). The first is now `local::register()`, the way the browser's test already says it: the property (only the root wires the adapter, no module of the library names it) is the same and still checked; with the line removed from `main.rs` the test fails (tried). The two about `driver` would have been vacuous (there is no such module any more), so they are not kept as they were: the first is dropped to `local`, and the second says that no module of the library is called `driver`, with the message that the port's dependencies are fenced by its manifest and by `cargo xtask check`. My first commit attempt stopped on this test: nothing was committed, and I had not searched `tools/` for the module's name before staging.
6. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budgets and the 1,536 MiB build guard.

## Open observations (not done here)

- `lico-driver` is the third place (with `lico-procs` and `lico-util`) that holds process-wide state behind a mutex; the contract tests take names of their own or live in their own process because of it. That is how the registries were; a port that was not a static would be a behaviour change.
- Everything from the P06b report that was left open is still open (`bytes_text`, five private `O_NOFOLLOW` copies, the `external` line of `lico-util`).

## Not done

P06d to P06g, P07, P08. `drift check` before publication (P05b to P06c are local and stacked).
