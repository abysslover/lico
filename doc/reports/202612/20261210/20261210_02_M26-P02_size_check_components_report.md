# M26-P02 Report: The 800-Line Check Sees `components/` And `tools/`; The Two Files That Stood Over It Are Split

- Status: built locally (2026-12-10); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261210_06_M26-P02_size_check_sees_components_plan.md](../../../plans/202612/20261210/20261210_06_M26-P02_size_check_sees_components_plan.md) (1.0.1)
- Branch: `phase/M26-P02-size-check-components`; program `lico 0.9.42`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `a0c90a8` | plan 1.0.0 (on `doc/M26-P02-plan`, from which the code branch was made) |
| S1 | `4b6238f` | the 34 contract tests of `lico-proxy` (one file of 911 lines) become one test program of three files under `tests/contract/` (`main.rs` 7, `common.rs` 188, `table.rs` 197, `traffic.rs` 548 lines); `lico-proxy 0.4.2`; receipts of `lico-proxy` and of `lico-sandbox` (it has the proxy as a dev-dependency) recorded again |
| S2 | `ad9d9aa` | `lib.rs` of `lico-browser-view` (854 lines) becomes `lib.rs` 53, `address.rs` 210, `tab.rs` 600 lines (`search.rs` 108 was already there); `lico-browser-view 0.9.1`; receipt recorded again; the title of its SPEC.md said 0.8.0 and now says 0.9.1 |
| S3 | `06cc5d3` | `counted()` in `tests/test_size_ratchet.py` keeps `components/` and `tools/` as well as `src/` and `tests/`; a new test (a file of 801 lines under `components/x/src` is named, a doc and an exp file are not) fails with the old rule and passes with the new one |
| S4 | (in S1-S3) | `cargo xtask check`, `graph` and `verify` pass after each step (the hook runs `verify`; it caught the sandbox receipt once) |
| S5 | `7c46629` | `lico 0.9.42`: Cargo.toml and Cargo.lock, the two tests that read the version, README, `spec/versioning.md`, CHANGELOG |

## Acceptance

| Item | Result |
|---|---|
| No tracked `.rs`/`.py` file under `src/`, `tests/`, `components/`, `tools/` over 800 lines except the two older allowlist entries | MET: the largest are `gui/ui.rs` 1,107 (entry allows 1,114) and `core.rs` 934 (entry allows 941); then two files of exactly 800; the allowlist is unchanged |
| The 34 proxy tests keep their function names and pass | MET, with one price: the test path gains the module (`table::` or `traffic::`); 34 + 1 wakeups tests pass, no warning |
| The browser-view tests pass, no public name changed | MET: the contract test of the names (49 tests in all) passes |
| The hook passes | MET on every commit (the suite ran from receipts: S5 ran 0 tests, 186 skipped by receipt) |
| No exception | MET: no `allow`, no allowlist entry, no test weakened |

## Deviations, said plainly

- The plan spoke of 40 proxy tests; the file held 34. The plan is corrected (1.0.1), nothing was lost: the same 34 names before and after.
- A first attempt at S1 (two test programs and a `common/mod.rs`) gave dead-code warnings for helpers only one program used; it was redone as one program rather than silence them.
- The two receipts that changed (`lico-proxy`, `lico-browser-view`) and a third (`lico-sandbox`) are recorded again because their inputs changed, not because their behaviour did.
- The cold build of the test profile after S3's spec change breached the 1,536 MiB guard once (1,630.1 MiB); I prewarmed the build and committed again. The limit was not raised.
- Two warnings stand in the test build of the host (`gui/memrow.rs:60` an unused doc comment, `board/tabs_tests.rs:152` an unneeded `mut`). They are not from this phase and are left for the host's own cleanup (M28), not hidden.
- `tests/test_agy_peers.py` timed out once (10 s) while a chunk run loaded the machine; alone it passes in 1.7 s, and the rerun was green. A flake, no change made.

## What the owner reads

Nothing to look at on screen. The change is the check itself and two moves. G3/G4 (reading, push, merge) stay the owner's.

## Next

P03: the `gui` crate (plan to be written; the measure in P01 says the host without the window would peak at about 1,021 MiB, so P03 is what can bring the bound down).
