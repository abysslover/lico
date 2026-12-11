# M28-P06i Report: The Browser Tab's Adapter Is A Component (`lico-browser`), With One Port That The Component Owns

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_33_M28-P06i_browser_component_plan.md](../../../plans/202612/20261211/20261211_33_M28-P06i_browser_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06h-browser-component` on `main` (`ce59e38`; P06h is `8bceb30`, the plan `4d2b944`, the move of the tests of `ops.rs` `0a89979`)
- Program version: 0.9.62

## What was done

| Step | Result |
|---|---|
| S1 room | The 13 tests of `ops.rs` (281 lines) moved to `ops_tests.rs`, declared by path as `installer_tests.rs` is: a commit of its own (`0a89979`), so that `ops.rs` (782 of 800 lines) has room. |
| S2 the component | `components/browser/` (`lico-browser 0.0.1`): 18 files moved with `git mv` from `hostd/src/browser/` (engine, fonts, installer, map, ops, pages_ops, profile, reserved, search, sha256, supervisor, watch, window_ops and their test files), `src/lib.rs` (`Browser`, the port `Surface`), `src/testing.rs`, `SPEC.md` (moved from the host and given the component section: version 2.2.0), `RECEIPT.json`. Features: `testing` (the loopback release server, the hash of a file and the CA bundle list, for the host's system tests) and `install_seam` (see below). |
| S3 contract and receipt | `tests/contract.rs`: 7 tests through the public names with a fake host and a private home, no engine ever started. `cargo xtask test lico-browser --record --offline`: 80 passed, tests 0.33 s, peak 7.0 MiB (budget 256 MiB, 30 s), compile 0.8 s; `check`, `graph` and `verify` pass. |
| S4 the host | `browser/mod.rs` is 28 lines: `HostSurface` (the state directory is the parent of the registry directory of the host's configuration, found by downcasting `core::Shared`) and `register()` (`Browser::new(Arc::new(HostSurface), env!("CARGO_PKG_VERSION"))`); `browser/tests.rs` (2 tests); `system_tests.rs` (644 lines, 6 tests) and `real_probe.rs` stay under their paths, so `tests/system_tests.toml` is unchanged; `hostd/Cargo.toml` names `lico-browser` (and, for tests, with `testing`), forwards `install_seam`, and drops four dependencies the host no longer names (`lico-cdp`, `lico-sandbox`, `lico-proxy`, `lico-browser-view`); the workspace, `Cargo.lock`, `tests/test_selection.py`; a line in the graph guard of `tools/xtask/tests/tools.rs` says the eight moved files do not come back. |
| S5 the rest | mutants (below), measure, the six system tests run by hand, 0.9.62 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone rows, the plan (done, 1.0.1). |

**The two edges to the host were one thing asked and one thing given.** The component asks the host one question through `Surface::state_dir(&Opaque)` and is given the version of the program in `Browser::new(surface, version)`. The second is the trap of P06g again: `env!("CARGO_PKG_VERSION")` inside the component would have told every page that Lico is `0.0.1`. The host passes its own, and the system test that reads what the engine was told is now strict (`Lico/0.9.62 `, not any version).

**One thing the plan did not see.** `installer.rs` holds the test seam of the system tests (`install_seam`, an install source named by a file); moved as it was, the host's feature of that name would have switched nothing and the system test of the install would have run against the real release address. The component has the feature and the host forwards it (`install_seam = ["lico-browser/install_seam"]`); `tests/test_install_seam_absent.py` still checks that the plain build has no trace of it.

## Where each test went

| Today (78 + 6 system + 1 probe) | Component | Host |
|---|---|---|
| the module's own 71 tests (validation, the engine file and its fence, the installer against loopback, the profile, the watch, the search, the remembered pages in the adapter) | all 71 | |
| 6 system tests, 1 real probe (they need the real executable and the fake engine) | | all 7, ignored, run by hand (below) |

New: 2 unit tests in the component (the fence of a local and of an ordinary engine; the mode of the staging folder while the download runs), 7 contract tests (the thirteen operations and exactly their fields; an absent engine is an absent tab with what to do and no process; the state directory is asked with the handle of the call; a host with no directory starts nothing; eight tabs at most and ids never reused; refused addresses, unknown tabs and operations; a remembered page comes in only through reopen and forget empties the list), 2 tests of the glue (the state directory of the host's own handle; a handle that is not the host's has none). Four existing tests were made stricter (the picture's mode under a mask that would hide a looser one; an absent tab answers `no_frame` at once; an empty answer is a truncated download; the user agent carries the program's version). Component 80, host 867 (936 before), window 926, the whole suite 2,623 (2,612 before). None was dropped.

## Measured (one run each unless said, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Cold test build of the host library (peak of `rustc`) | 1,040 MiB | 970 MiB (-70 MiB, 566 MiB under the bound of 1,536) |
| Build after a host edit (host tests / window tests) | | 661 / 692 MiB |
| Build after a window edit (window tests) | | 686 MiB (686 in the second run) |
| Component test build | | `lico-browser` 261 MiB |
| `lico-browser` alone | | 80 tests, 0.33 s, peak 7.0 MiB (budget 256 MiB, 30 s) |
| Tests | 2,612 | 2,623 |
| Release program (both built fresh in a folder of their own, the commit before in a worktree) | 15,792,688 bytes | 15,872,976 bytes (+80,288, +0.51%) |
| Release build (wall, peak) | 2:23.18, 819 MiB | 2:21.29, 817 MiB |
| Host graph | 201 modules, 409 production edges, biggest cycle 52 | 185 modules, 409 production edges, biggest cycle 52 |

The cycle did not shrink: the adapter was never in it.

## The release program grew by 80 KB, the largest cut so far

+80,288 bytes (+0.51%) for a move whose only new code is the port and the glue (a few dozen lines). Built again with the symbols kept (`private/scratch/202612/20261211/00022_m28_p06i_symbols/`: 22,516,624 and 22,610,776 bytes) and compared by name: the sized symbols grew by 70,760 bytes. **The module's own functions are not smaller this time**: `lico_browser` +143,533 and `lico_host` -90,338 make +53,195 for the same code (`Browser::call` 34,415 to 34,670, `supervisor::run` 24,128 to 22,796, `row` 10,319 to 6,927, but other functions that were inlined in the host's units are now separate), and the generic code compiled again in the new crate is `std` +17,231, `alloc` +11,113, `serde_json` +5,383, `hashbrown` +4,869 (`core` -24,652 moved the other way). I do not know why the moved code itself is larger here; with `lto = false` and 16 codegen units the partition of what is inlined changes with the crate, and I did not try to prove more. It goes to the build-size item of P08 with the numbers of P06e to P06h (+76, +19, +55 to +74, +48 KB); the levels to try first are `lto = "thin"` and `codegen-units`, measured on the release build time and peak (2:21 and 817 MiB now) as well as the size. Nothing was changed here.

## Changes of the code tried against the tests

`private/scratch/202612/20261211/00021_m28_p06i_mutants/` (`mutants.sh` for the component, `system_mutants.sh` for what needs an engine), one change at a time, each restored after.

- **38 changes of the component** (the cap of tabs and its off-by-one, the engine kept or ended wrongly, the state directory, the version in the user agent and in the setup, every check of the engine file and of the way to it (links, owner, mode of the directory and of the file, execute bit, the hash), the owner's setting file, the hashes and the size cap of the installer, the mode of the staging folder and of the installed file, the fence of an ordinary and of a local engine, what is remembered and what is reopened, the picture written over a file or with a wide mode or kept after a failure, the picture path with dots, a picture asked of an absent tab). 23 failed the tests at once; 15 survived. Seven were pinned with a test each (empty answer, staging mode, the three changes of the fence after `fence_policy` was taken out of `bring_up`, the mode of the picture under a mask, an absent tab waiting for a picture). **Four more need a running engine and were killed by the host's system tests run by hand** (the version in the setup, the version kept by `new`, the engine kept with the last tab closed, the engine ended with tabs left), and so was the glue giving `0.0.1` in place of the program's version.
- **Four stay alive and cannot be seen from outside:** a way to the engine that is a link is taken for a directory (the next check, `is_dir`, refuses it all the same: an equivalent change); an engine file or a directory of another owner is accepted (only an owner who is not me could make one); a picture left on disk after a failed write (no way to make the write fail after the file was created new).
- **4 changes of the glue** (the state directory as the registry directory itself, two levels up, any handle given a directory, the component's version): all failed a test.

## The system tests, by hand

`cargo xtask system` runs no entry yet (a P08 item), so the six system tests were run as the xtask would: the seam binary (`-p lico --features install_seam`), the fake engine, then `cargo test -p lico-host --lib browser::system_tests -- --ignored --test-threads=1` with `LICO_BIN` and `LICO_FAKE_ENGINE`: **6 passed in 30.8 s**. The Python tests of the browser tab run against the release program of the commit in the commit chain.

## Deviations, said plainly

1. **7 contract tests were built (about 8 planned); the glue has 2 tests (about 3 planned).** The third planned test, the version in the user agent, cannot be a test of the glue or a contract test: it needs an engine process. The host's system test pins it (and is run by hand), and the mutants of the version were killed by it.
2. **The component got the feature `install_seam` and a file `testing.rs`** that the plan did not name; **`fence_policy` was taken out of `bring_up`** (nine lines, no change of behaviour) so that the fence of a local tab is a tested value and not a line only a running engine could show.
3. **The release program grew by 80 KB**, said above; I did not look for more than the symbol comparison.
4. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, the build guard 1,536 MiB, the 800-line limit holds (the largest files: `supervisor.rs` 628, `ops.rs` 507).

## Open observations (not done here)

- Everything from the earlier reports that was left open is still open (`bytes_text`, the private `O_NOFOLLOW` copies (the browser has two more, in `engine.rs`), the `external` line of `lico-util`, the 30 s `agy` process of the moved terminal test, the notice at the end of a turn, the two `sha256` copies (this module is the second)).
- `cargo xtask system` runs no entry: the entries name `browser::system_tests::...` and the runner starts the test program of the `lico` binary, which does not contain the library's tests (P08).
- The build size of the release program and of `target/` (owner, 2026-12-11): see above and P08.
- A test of the glue cannot see the version in the user agent; the system tests do (by hand).

## Not done

- Publication of P06h and P06i (with the next stretch).
- P07, P08.
