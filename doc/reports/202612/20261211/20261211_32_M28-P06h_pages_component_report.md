# M28-P06h Report: The Remembered Pages Are A Component (`lico-pages`), Before The Browser Adapter That Writes Them

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_31_M28-P06h_pages_component_plan.md](../../../plans/202612/20261211/20261211_31_M28-P06h_pages_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06h-browser-component` on `main` (`ce59e38`, P06g published as PR #29); the plan is `727fa7a`
- Program version: 0.9.61

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/pages/` (`lico-pages 0.0.1`; dependencies `lico-browser-view` and `serde_json`; tests `lico-util`): `src/lib.rs` (the module's 195 lines with `git mv`, one `mod tests` line and a header word more), `src/tests.rs` (the 14 tests of `pages_tests.rs` with `git mv`, one `use` path changed), `tests/contract.rs` (8 tests), `SPEC.md`, `RECEIPT.json`. |
| S2 the host | `pages.rs` and `pages_tests.rs` are gone, `lib.rs` loses two `mod` lines, `chats/mod.rs`, `browser/pages_ops.rs` and `browser/pages_ops_tests.rs` name `lico_pages::` by prefix (no re-export); `hostd/Cargo.toml`, the workspace and `Cargo.lock`. The two lines of `tests/testmap.toml` that named the module are gone; `tests/test_selection.py` knows the new component in the set a `Cargo.lock` change selects. |
| S3 the receipt | `cargo xtask test lico-pages --record --offline`: 22 passed, tests 9.55 s, peak 3.6 MiB (budget 256 MiB, 30 s); `check`, `graph` and `verify` pass. |
| S4 the rest | mutants, measure, 0.9.61 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone rows (P06h done, the browser is P06i), the plan (done, 1.0.1). |

The cut is a pure move: the module is a leaf (it names `lico-browser-view` and `std` only), so there is no port, no glue and no behaviour to pin in the host beyond the five tests of the operations that stay there (`browser/pages_ops_tests.rs`) and the test of `chats` that lists the pages.

## Where each test went

| Today (14) | Component | Host |
|---|---|---|
| the 14 tests of `pages_tests.rs` (order, bounds, secrets, files, threads) | all 14 | |

The five tests of the operations `browser.reopen` and `browser.forget` and the `chats` tests stay in the host (they name `lico_pages::`). None was dropped. New: 8 contract tests through the public names (the bounds and names, the order and one entry for an address, the newest hundred and the cleaned title, refused addresses leaving no file, the mode and the safety of the file, a link and what an older run wrote, forget, eight writer threads). Component 14 + 8 = 22, host 936 (950 before), window 926, so the whole suite is 2,612 (2,604 before).

## Measured (one run each unless said, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Cold test build of the host library (peak of `rustc`) | 1,050 MiB | 1,039 MiB (497 MiB under the bound of 1,536) |
| Build after a host edit (host tests / window tests) | | 706 / 692 MiB |
| Build after a window edit (window tests) | | 686 MiB (686 in the second run) |
| Component test build | | `lico-pages` 161 MiB |
| `lico-pages` alone | | 22 tests, 9.55 s, peak 3.6 MiB (budget 256 MiB, 30 s) |
| Tests | 2,604 | 2,612 |
| Release program (both built fresh in a folder of their own, the commit before in a worktree) | 15,744,624 bytes | 15,792,720 bytes (+48,096, +0.31%) |
| Release build (wall, peak) | 2:21.69, 816 MiB | 2:20.94, 814 MiB |
| Host graph | 203 modules, 411 production edges, biggest cycle 52 | 201 modules, 409 production edges, biggest cycle 52 |
| Test selection for a change inside it | the whole host (67 prefixes) | `lico-pages` (22 tests) and two prefixes, `browser::` and `chats::` |

The cycle did not shrink: a leaf is in no cycle.

## The release program grew for a leaf of 195 lines

+48,096 bytes (+0.31%) for a move with no new code. Built again with the symbols kept (`private/scratch/202612/20261211/00020_m28_p06h_symbols/`) and compared by name: **the functions of the module got smaller** (the old `pages::clean`, `remember`, `is_secret_name` and `load` were 11,155 bytes; the same four in the component are 9,525, -1,630) and the sized symbols still grew by 63,615 bytes: `std` +14,874, `core` +12,468, `alloc` +11,309 and `serde_json` +8,763, that is the generic code of the standard library and of `serde_json` instantiated again in the new crate (`lto = false`, 16 codegen units); the rest is the shift of inlining in the host. This is the first clean measure of the cost of a crate boundary here, and it is the same thing the owner's reference note names (the generics are compiled again in each crate). It goes to the build-size item of P08 with the numbers of P06e, P06f and P06g (+76, +19, +55 to +74 KB); the level to try first is `lto = "thin"` and `codegen-units`, measured on the release build time and peak (2:21 and 816 MiB now) as well as the size. Nothing was changed here.

## Changes of the code tried against the tests

`private/scratch/202612/20261211/00019_m28_p06h_mutants/mutants.sh`, one change at a time, each restored after.

- **32 changes of the component.** 27 failed the tests at once; 4 survived and 2 of them were pinned: the file written with mode 0644 under a shell whose mask hides it (the contract test now sets the mask itself, as in P06b) and the same address kept twice in the file (the reading hid it; the test reads the file); the one that did not apply (the pattern matched two lines) was corrected and failed the tests. **Two stay alive and cannot be seen from outside:** a file of another owner is read (only an owner who is not me could make one, so no test can) and `take(MAX_FILE * 100)` in place of `take(MAX_FILE)` (the size is already refused from the metadata of the same open file, so the cut can only matter if the file grows between two calls). The code moved without a change of behaviour, so both were left.

## Deviations, said plainly

1. **The plan counted about 6 contract tests; 8 were built** (two more after the mutants).
2. **P06 is renumbered once more** (P06h pages, P06i browser): the survey of the browser found that `pages` is the one edge that is a module of its own, and the other two (the state directory of the host, found by downcasting `core::Shared`, and the program version carried in the user agent through `env!("CARGO_PKG_VERSION")`) are for the plan of P06i.
3. **The release program grew**, said above; I did not look for more than the symbol comparison.
4. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, the build guard 1,536 MiB, the 800-line limit holds.

## Open observations (not done here)

- Everything from the earlier reports that was left open is still open (`bytes_text`, the private `O_NOFOLLOW` copies (the module has one more), the `external` line of `lico-util`, the 30 s `agy` process of the moved terminal test, the `cargo xtask system` runner, the notice at the end of a turn, the two `sha256` copies).
- The build size of the release program and of `target/` (owner, 2026-12-11): see above and P08.

## Not done

- Publication of P06h (with the next stretch).
- P06i `browser`, P07, P08.
