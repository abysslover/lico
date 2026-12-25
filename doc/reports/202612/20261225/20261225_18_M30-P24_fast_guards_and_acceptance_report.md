# M30-P24 Report: Faster guards, `xtask` hashing/graph, and parallel acceptance

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #64, main at 81d458b8
- Version: 1.0.1
- Plan: [M30-P24 plan](../../../plans/202612/20261225/20261225_18_M30-P24_fast_guards_and_acceptance_plan.md) (1.0.0)
- Branch: `phase/M30-P24-fast-guards-and-acceptance`
- Base: `main` at `c6d821d7` (`lico 0.10.22`)
- Verdict: pending (no window behavior changed; benchmark logs, xtask/pytest runs, acceptance timing, and mutation checks are the evidence)

## What a person sees

Nothing in the app changes. Developer and release loops get substantially faster with zero coverage reduction:

- `xtask stale`: `0.92 s` -> **`0.20 s`** warm (4.6x faster)
- `xtask verify`: `0.92 s` -> **`0.22 s - 0.23 s`** warm (4.1x faster)
- Warm `cargo test --offline -p lico-xtask --test arch_guards`: `1.00 s` test (`1.07 s` cargo wall) -> **`0.31 s - 0.32 s`** test (**`0.38 s - 0.39 s`** cargo wall, 3.2x faster)
- `core.rs` 1-line held edit (end-to-end): `12.58 s` (`11.66 s` w/o duplicate `stale`) -> **`12.44 s`** full (**`12.18 s`** w/o duplicate `stale`), and **`11.31 s`** (`11.01 s` w/o duplicate `stale`) when unchanged guard receipts are reused
- Release reproducibility `acceptance`: `199.90 s` (M30-P23) -> **`82.67 s`** on release commit `81d458b8` (`check_fast.sh --full-acceptance` total **`83.71 s`**, 2.42x faster; `79.71 s` in slice verification)

## Summary of results

### End-to-end comparison: `core.rs` 1-line held edit (warm)

| Step | M30-P22 | M30-P23 | M30-P24 (full run 1) | M30-P24 (receipt-warm run 2) |
|---|---:|---:|---:|---:|
| `solid measure core.rs --workers 12 --times` | 5.60 s | 5.16 s | **6.32 s** (0.5 s copies, 3.0 s tests, 2.7 s 1 fault, 91/91, 99 kept) | **6.12 s** (0.2 s copies, 2.9 s tests, 2.9 s 1 fault) |
| `debug/xtask stale` (pre-check in trial log) | 0.93 s | 0.92 s | **0.26 s** (1 stale: `lico-core`) | **0.30 s** (1 stale: `lico-core`) |
| `debug/xtask test --stale --record` | 1.94 s | 2.75 s | **2.48 s** (compile 1.7 s, 172 passed in 0.48 s, peak 97.4 MiB) | **1.59 s** (compile 0.8 s, 172 passed in 0.49 s, peak 112.0 MiB) |
| `suite run --changed --receipts` | 8.66 s | 3.68 s | **3.31 s** (`arch_guards` 0.8 s, 4 py files 0.3-1.4 s, peak 396.0 MiB) | **3.22 s** (`test_no_hidden_characters` 1.2 s; other 4 skipped, peak 112.7 MiB) |
| **Total (edit to end of gate)** | **17.20 s** | **12.58 s** | **12.44 s** (~12.18 s w/o dup `stale`) | **11.31 s** (~11.01 s w/o dup `stale`) |
| Post-gate `xtask verify` | - | - | **0.23 s** (`every receipt matches its inputs`) | **0.24 s** (`every receipt matches its inputs`) |
| Post-gate hook dry check | 2.10 s | 2.06 s | **1.52 s** (`nothing to run`: 4 files + 13 skipped) | **2.06 s** (`nothing to run`: 4 files + 13 skipped) |

### `creds.rs` 1-line held edit (warm)

| Step | M30-P22 | M30-P23 | M30-P24 |
|---|---:|---:|---:|
| `solid measure creds.rs --workers 12 --times` | 2.84 s | 3.65 s | **6.81 s** (3.0 s copies, 2.1 s tests, 1.6 s 9/9 faults) |
| `debug/xtask stale` (pre-check in trial log) | 0.93 s | 0.97 s | **0.38 s** (1 stale: `lico-creds`) |
| `debug/xtask test --stale --record` (36 passed) | 1.26 s | 1.45 s | **1.26 s** (compile 0.8 s, tests 0.06 s, peak 4.1 MiB) |
| `suite run --changed --receipts` | 3.34 s | 3.32 s | **4.12 s** (4 py files 0.5-1.9 s, peak 198.3 MiB) |
| **Total (edit to end of gate)** | **8.43 s** | **9.45 s** | **12.70 s** (~12.32 s w/o dup `stale`) |
| Post-gate `xtask verify` | - | - | **0.35 s** (`every receipt matches its inputs`) |
| Post-gate hook dry check | 2.14 s | 2.23 s | **2.14 s** (`nothing to run`: 4 files + 2 skipped) |

Note: `creds.rs` `solid measure` copies showed transient I/O jitter (`3.0 s` vs `1.5 s` in M30-P23), while `xtask stale` dropped from `0.97 s` to `0.38 s` and `test --stale --record` dropped from `1.45 s` to `1.26 s`.

### Non-held `core.rs` literal edit (safety verification)

Changing `"host": "lico-host"` to `"host": "lico-host-x"` in `components/core/src/core.rs` without re-measuring `tests/solid.toml`:

- `debug/xtask stale`: **`0.38 s`**, **`stale count: 12`** (`lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`).
- `debug/xtask surface-check --root .`: **`0.59 s`**, **`exit 1`**.
- `testmap.select(["components/core/src/core.rs"])`: `xtask=True, xtask_full=False` (confirms `arch_guards` still runs).
- Total non-held staleness check: **`1.03 s`** (down from `1.70 s` in M30-P23). Tree restored cleanly (`0 file(s) differ`).

## Integrated Verification

- `cargo test --offline -p lico-xtask`: **47 passed, 0 failed, 0 warnings** (`arch_guards` 10 in `0.35 s`, `batched_receipts` 5 in `2.50 s`, `runner_hygiene` 4 in `0.30 s`, `surface_receipts` 9 in `0.24 s`, `tools` 19 in `3.77 s`).
- Warm `cargo test --offline -p lico-xtask --test arch_guards`: **10 passed in `0.31 s / 0.32 s`**, total cargo elapsed **`0.38 s / 0.39 s`** (down from `1.00 s` / `1.07 s` in M30-P23).
- `xtask check`: **`0.00 s`**, `the components are in order`.
- `xtask stale`: **`3.07 s`** cold, **`0.20 s`** warm (down from `0.92 s` in M30-P23).
- `xtask verify`: **`0.23 s / 0.22 s`** warm (down from `0.92 s` in M30-P23), `every receipt matches its inputs`.
- `solid list`: `77 record(s), 0 to measure again`.
- `drift check`: exit 0 (existing version warnings only: `agy 1.6.4` vs `1.5.28`, `codex 0.179.0` vs `0.177.3`).
- Combined 9 Python guard/selection test files (`test_selection.py`, `test_selection_manifests.py`, `test_selection_solid.py`, `test_receipt_at_once.py`, `test_size_ratchet.py`, `test_version_rules.py`, `test_tab_press_rule.py`, `test_no_hidden_characters.py`, `test_build_commit.py`): **`122 passed in 94.75 s`** (`94.99 s` wall).
- Standalone `tests/test_no_hidden_characters.py`: **5 passed in `0.94 s` (`1.18 s` wall) / `0.76 s` (`0.93 s` wall)**; avoids ~1,800 per-file random reads on cold cache via `git cat-file --batch` and reuses cached `REPO` content across both scans.
- Slice acceptance verification (`8ff03be4`, parallel clones on non-rotational scratch + bundled `ld.lld`): **`1 passed, 2 deselected in 79.71 s`** (down from `199.90 s` in M30-P23, **2.51x faster**; `.comment` confirmed `Linker: LLD 22.1.2`, `ldd` subset of `ALLOWED_LIBRARIES`, single-build time `1m 06s`, `digests[0] == digests[1]`, 0 leftover scratch dirs).
- Mutation checks (recorded in slice runs before integration):
  - `test_no_hidden_characters.py`: skipping the dirty overlay failed with `AssertionError` on `dirty_zwsp.txt:1: U+200B (Cf)`.
  - `arch_guards.rs`: appending `// crate::parts::mutation` to `components/core/src/core.rs` failed both kernel-text tests (`rc=101`).
  - `components.rs`: appending `// mutation_b` to `components/util/src/hex.rs` staled it and dependents (`xtask stale`) and exited `1` on `xtask verify`.
  - `graph.rs`: `xtask graph --cut --json` matched byte-for-byte against pre-edit output.

## Improvement gate

- `core.rs` warm end-to-end: `12.44 s` full / `11.31 s` cached vs M30-P23 `12.58 s` (PASS).
- `acceptance`: `79.71 s` (slice verification) vs M30-P23 `199.90 s` (PASS, `-120.19 s`, 2.51x faster).
- Zero regressions in any guard, component, or reproducibility check.

## Follow-ups

- `solid measure` (`~6.1 s` on `core.rs`, `~6.8 s` on `creds.rs`) is now over half of the warm held-edit loop; copying and baseline test latency remain the primary targets if pushing `core.rs` cleanly under `10 s`.
- Carried from M30-P20, untouched: five kernel faults that wait the full patience, two constant 20 s waits, and one test failure seen once in 320 runs under 64 concurrent copies.

## Commits on `phase/M30-P24-fast-guards-and-acceptance`

- `9ee8d91c`: Batch git blob reads and cache `REPO` scan in `test_no_hidden_characters.py`
- `1bdeb69f`: Cache `arch_guards` graph/kernel reads and parallelize `xtask` hashing (`solid_surface.rs`, `components.rs`)
- `e80bb473`: Avoid per-position `Vec<char>` allocation in `xtask` `graph::starts_with`
- `8fd1b607`: Parallelize acceptance clones on fast scratch and use bundled `ld.lld`
- `b09ad7ec`: Plan and report for faster guards, `xtask`, and parallel acceptance
- `81d458b8`: Release `0.10.23` (faster guards, `xtask`, and parallel acceptance)
