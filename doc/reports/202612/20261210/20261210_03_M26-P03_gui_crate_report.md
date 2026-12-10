# M26-P03 Report: The Window Is The Crate `lico-gui`, The Host The Library `lico-host`, The Program A Thin Third Package

- Status: built locally (2026-12-10); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261210_08_M26-P03_gui_crate_plan.md](../../../plans/202612/20261210/20261210_08_M26-P03_gui_crate_plan.md) (1.0.2)
- Branch: `phase/M26-P03-gui-crate`; program `lico 0.9.43`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `462136f`, `b445c4e` | plan 1.0.0 and 1.0.1 (step 1, the probe, measured before any code moved) |
| S1 | (probe, never committed) | the three-package layout compiled in a scratch worktree; the window crate alone peaks at 1,051 MiB, so the stop rule did not fire; its code is kept under `private/scratch/202612/20261210/00006_m26_p03_probe/` |
| S2-S5 | `7fa768f` | one commit, a move: `lico-host` (lib `lico_host`, `src/host/hostd`), `lico-gui` (lib `lico_gui`, `src/host/gui`, module still `gui`), `lico` (executable, `src/host/lico/src/main.rs`); only what the window names was made `pub` (list in `spec/host-gui.md`); test support through the feature `testing` (dev-dependency of the window only); suite runner, testmap, xtask graph root, `build-release.sh`, size allowlist path, cargo argv test follow |
| S6 | `9589860` | `lico 0.9.43`: three Cargo.toml and Cargo.lock, the two version tests, README, `spec/versioning.md`, `spec/host-gui.md`, CHANGELOG |

## Acceptance

| Item | Result |
|---|---|
| `lico --version` and behaviour unchanged | MET for the version line (`lico 0.9.43 (commit 9589860, ...)` from the clean build); the behaviour is held by the suite below |
| Every unit test exists under the same name in the package that owns it | MET: the window crate lists 926 tests and the host library 1,485, which is 2,411, the count before the cut; none lost, none renamed (the module is still `gui`) |
| The hook passes on every commit with the bound at 1,536 MiB | MET on `7fa768f` and `9589860` (both ran from receipts); not met without trouble, see the deviations |
| The window crate has no `lico_host::` name the Uses list does not name | MET by construction: the names were made `pub` one by one from the compiler's errors, and the list in `spec/host-gui.md` was written from the same set |
| No `allow`, no allowlist entry added, no test weakened | MET |
| The host library builds and tests without compiling the window | MET: `cargo test -p lico-host --lib --no-run` printed no `lico-gui` line and finished in 32.7 s with warm dependencies |

## Measure, said as it is

| What | Before the cut | After the cut |
|---|---|---|
| Test build after an edit of a host source (probe) | about 1,606 MiB | about 1,016 MiB |
| Test build after an edit of a window source (probe) | not separable | about 686 MiB |
| Cold test build of the host library (probe, one rustc process) | 1,573 MiB | 1,573 MiB, 37 MiB over the 1,536 MiB bound; the bound is not raised |
| Release program | 15,293,496 bytes | 15,272,880 bytes (-0.13 percent) |
| Release build from a clean commit (2 jobs, under `pri-heavy`) | | 1 min 32 s, largest resident set 914 MiB |
| The whole suite with no receipt and a warm build (hook, first try) | | 286.6 s of the 300 s limit |

So the cut helps the builds that follow an edit, as the plan said, and does not help the cold build: that needs the host itself cut further, which is milestone M28. The whole suite from cold sits 13 s under the limit when the build is warm and the machine is quiet; it went over once (see below).

## Deviations, said plainly

- The Codex program updated itself to 0.175.0 during the phase, so `test_adapter_contract` was red. The record was moved by hand, as in the earlier pin changes (`cli`, the date, the hashes of `ClientRequest.json` and `ServerNotification.json`, one more server notification); it is in `7fa768f` with a paragraph in its message and in the CHANGELOG. No real turn was run, so `unverified` stays.
- Two attempts to commit `7fa768f` exceeded the 300 s limit. The cause was mine: `spec/host-gui.md` was not in the test map, so the selection became "everything" and every receipt was ignored (default-deny). It is declared inert now (no test reads it). The limit was not raised; the run is now from receipts (51 tests, 15 s).
- A set of 110 crate sources for other platforms had been unpacked into the local registry by my probe, and `test_every_bundled_dependency_has_its_license_notice` counted them. I removed the unpacked folders (the downloaded archives stay); no code or `NOTICES.txt` changed.
- Two timeouts of 10 s (`test_tool_create`, `test_agy_peers`) happened once each while the machine was loaded; each passes alone in about 1 s and passed on the rerun. A flake, no change made, as in P02.
- Feature gating first made the host compile its own test modules under `testing` (30 warnings); I split the fake X server out of `tests_x.rs` into `x_support.rs` and narrowed the `handoff` gating, so the build prints no warning that was not there before.
- The release build prints nine warnings (dead code in six host functions and constants, an unused doc comment, two unused functions in the window crate). I did not compare them with the build before the cut one by one; the host's own cleanup is M28.

## What the owner reads

Nothing new on screen: the window is the same code. The window tests that draw into a private X server and the end-to-end tests of the real program passed in the hook; I did not open the window on the owner's display. `~/bin/lico` points to the rebuilt `target/release/lico`; a running host keeps the old program until it is restarted. G3/G4 (reading, push, merge) stay the owner's.

## Next

M28 (the host thin: every module a component, every test with its owner), phase by phase, a plan before code.
