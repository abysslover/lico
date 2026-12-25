# M30-P25 Report: Under-ten-second held edits across `solid`, guards, and `suite`

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #65, main at a8e4f426
- Version: 1.0.1
- Plan: [M30-P25 plan](../../../plans/202612/20261225/20261225_19_M30-P25_under_ten_seconds_plan.md) (1.0.0)
- Branch: `phase/M30-P25-under-ten-seconds`
- Base: `main` at `bec1a787` (`lico 0.10.23`)
- Verdict: pending (no window behavior changed; benchmark logs, xtask/pytest runs, acceptance timing, and mutation checks are the evidence)

## What a person sees

Nothing in the app changes. Developer edit-check loops are now well under ten seconds end-to-end with zero coverage reduction and unchanged release binary optimization:

- `core.rs` 1-line held edit (warm, all 5 checks run): `12.44 s` (M30-P24) -> **`5.69 s`** (**`5.49 s`** w/o dup `stale`, **2.19x faster**, `-6.75 s`)
- `core.rs` 1-line held edit (receipt-warm): `11.31 s` (M30-P24) -> **`5.42 s - 5.45 s`** (**`5.22 s`** w/o dup `stale`, **2.08x faster**)
- `core.rs` 1-line held edit (cold mirror + first `opt-level=0` build, all 5 checks): **`8.23 s`** (**`8.03 s`** w/o dup `stale`, already under 10 s on first run)
- `creds.rs` 1-line held edit (warm): `12.70 s` (M30-P24) -> **`5.04 s`** (**`4.83 s`** w/o dup `stale`, **2.52x faster**, `-7.66 s`)
- `creds.rs` 1-line held edit (cold mirror): **`5.96 s`** (**`5.76 s`** w/o dup `stale`)
- Post-gate hook dry check: `1.52 s - 2.14 s` (M30-P24) -> **`0.50 s - 0.62 s`** (**3x+ faster**)
- Non-held `core.rs` literal edit staleness check: `1.03 s` (M30-P24) -> **`0.60 s`** (still stales all 12 dependents and fails `surface-check`)

All three under-10-second goals (`core_run1 <= 10.0 s`, `core_warm <= 10.0 s`, `creds_warm <= 10.0 s`) are met with large margin.

## Summary of results

### End-to-end comparison: `core.rs` 1-line held edit (warm)

| Step | M30-P21 | M30-P22 | M30-P23 | M30-P24 (run 1 / warm) | M30-P25 (cold mirror) | M30-P25 (all-5 warm) | M30-P25 (receipt-warm) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `solid measure core.rs --workers 12 --times` | 6.9 s | 5.60 s | 5.16 s | 6.32 s / 6.12 s | **4.37 s** (0.3/2.7/1.2) | **2.83 s** (0.1/1.3/1.2) | **2.82 s - 2.84 s** (0.1/1.3/1.2) |
| `debug/xtask stale` (pre-check in trial log) | - | 0.93 s | 0.92 s | 0.26 s / 0.30 s | **0.20 s** | **0.20 s** | **0.20 s - 0.23 s** |
| `debug/xtask test --stale --record` (172 passed) | 105.0 s | 1.94 s | 2.75 s | 2.48 s / 1.59 s | **1.53 s** (compile 0.7 s, peak 92.5 MiB) | **1.27 s** (compile 0.5 s, peak 89.3 MiB) | **1.18 s - 1.21 s** (compile 0.5 s, peak 107.0-108.1 MiB) |
| `suite run --changed --receipts` | - | 8.66 s | 3.68 s | 3.31 s / 3.22 s | **2.07 s** (all 5, peak 234.9 MiB) | **1.34 s** (all 5, peak 227.9 MiB) | **1.13 s - 1.14 s** (1 ran, peak 90.2-90.7 MiB) |
| **Total (edit to end of gate)** | **155.5 s** | **17.20 s** | **12.58 s** | **12.44 s / 11.31 s** | **8.23 s** | **5.69 s** | **5.42 s - 5.45 s** |
| Total w/o dup `stale` pre-check | - | 16.27 s | 11.66 s | 12.18 s / 11.01 s | **8.03 s** | **5.49 s** | **5.22 s** |
| Post-gate `xtask verify` | - | - | - | 0.23 s / 0.24 s | **0.20 s** | **0.21 s** | **0.21 s** |
| Post-gate hook dry check | - | 2.10 s | 2.06 s | 1.52 s / 2.06 s | **0.57 s** | **0.59 s** | **0.58 s - 0.62 s** |

In every `core.rs` run: `91 of 91 changes noticed (9 did not build) (99 as the last measure found them)`, `172 passed, 0 failed, 0 ignored` (budget `256 MiB / 30 s`), and `0 file(s) differ` after restore. In `m30p25_core_all5_warm`, all 5 checks ran: `test_size_ratchet.py` (`0.3 s`), `test_version_rules.py` (`0.3 s`), `cargo test -p lico-xtask --test arch_guards` (`0.4 s`), `test_no_hidden_characters.py` (`0.6 s`), and `test_tab_press_rule.py` (`0.8 s`). Note: in `m30p25_core_run1` (`5.42 s`) and `m30p25_core_warm` (`5.45 s`), 4 of 5 checks were skipped via receipts written by `m30p25_core_cold_mirror`, while `test_no_hidden_characters.py` ran (`0.6 s`).

### `creds.rs` 1-line held edit (warm and cold mirror)

| Step | M30-P22 | M30-P23 | M30-P24 | M30-P25 (cold mirror) | M30-P25 (warm) |
|---|---:|---:|---:|---:|---:|
| `solid measure creds.rs --workers 12 --times` | 2.84 s | 3.65 s | 6.81 s | **3.80 s** (1.8/1.0/0.9) | **3.17 s** (1.2/1.0/0.9) |
| `debug/xtask stale` (pre-check in trial log) | 0.93 s | 0.97 s | 0.38 s | **0.20 s** | **0.21 s** |
| `debug/xtask test --stale --record` (36 passed) | 1.26 s | 1.45 s | 1.26 s | **0.63 s** (compile 0.4 s, tests 0.03 s) | **0.52 s** (compile 0.3 s, tests 0.03 s) |
| `suite run --changed --receipts` | 3.34 s | 3.32 s | 4.12 s | **1.26 s** (4 py, peak 168.7 MiB) | **1.07 s** (1 py, peak 86.4 MiB) |
| **Total (edit to end of gate)** | **8.43 s** | **9.45 s** | **12.70 s** | **5.96 s** | **5.04 s** |
| Total w/o dup `stale` pre-check | 7.50 s | 8.48 s | 12.32 s | **5.76 s** | **4.83 s** |
| Post-gate `xtask verify` | - | - | 0.35 s | **0.20 s** | **0.21 s** |
| Post-gate hook dry check | 2.14 s | 2.23 s | 2.14 s | **0.50 s** | **0.60 s** |

In both `creds.rs` runs: `9 of 9 changes noticed`, `36 passed, 0 failed, 0 ignored`, `0 file(s) differ` after restore. In `m30p25_creds_cold_mirror`, all 4 Python files ran (`test_size_ratchet.py` `0.3 s`, `test_version_rules.py` `0.3 s`, `test_no_hidden_characters.py` `0.6 s`, `test_tab_press_rule.py` `0.7 s`).

### Non-held `core.rs` literal edit (safety verification)

Changing `"host": "lico-host"` to `"host": "lico-host-x"` in `components/core/src/core.rs` without re-measuring `tests/solid.toml`:

- `debug/xtask stale`: **`0.21 s`**, **`stale count: 12`** (`lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`).
- `debug/xtask surface-check --root .`: **`0.37 s`**, **`exit 1`**.
- `testmap.select(["components/core/src/core.rs"])`: `xtask=True, xtask_full=False`, 4 Python files (`test_no_hidden_characters.py`, `test_size_ratchet.py`, `test_tab_press_rule.py`, `test_version_rules.py`).
- Total non-held staleness check: **`0.60 s`** (down from `1.03 s` in M30-P24 and `1.70 s` in M30-P23). Tree restored cleanly (`0 file(s) differ`).

### Standalone timings on the integrated tree

- `tests/test_no_hidden_characters.py`: **`0.513 s`** wall (`6 passed in 0.39 s`)
- `tests/test_tab_press_rule.py`: **`0.919 s`** wall (`9 passed in 0.79 s`)
- `solid.stale(REPO)`: **`0.337 s`** (`0`)
- `testmap.select(["components/core/src/core.rs"], files=testmap.tracked())`: **`0.129 s`** / **`0.124 s`** (`xtask=True, xtask_full=False, 4 files`)
- `suite.py` pre-job select overhead: **`0.122 s`**

## Integrated Verification

- `cargo test --offline -p lico-xtask`: **48 passed, 0 failed, 0 warnings** (`arch_guards` 10 in `0.30 s`, `batched_receipts` 5 in `2.28 s`, `runner_hygiene` 5 in `0.26 s`, `surface_receipts` 9 in `0.21 s`, `tools` 19 in `3.71 s`).
- `xtask check`: `the components are in order`.
- `xtask verify`: `every receipt matches its inputs`.
- `solid list`: `77 record(s), 0 to measure again`.
- `xtask test lico-core` (`opt-level=0` gate override): **172 passed, 0 failed, 0 ignored**; tests `0.51 s`, peak `89.2 MiB` (budget `256 MiB, 30 s`), compile `1.9 s`.
- `xtask test lico-cli`: **42 passed, 0 failed, 0 ignored**; tests `0.10 s`, peak `4.2 MiB` (budget `256 MiB, 30 s`), compile `2.6 s`.
- Combined 8 Python guard/selection files (`test_selection.py`, `test_selection_manifests.py`, `test_selection_solid.py`, `test_receipt_at_once.py`, `test_tab_press_rule.py`, `test_no_hidden_characters.py`, `test_size_ratchet.py`, `test_version_rules.py`): **`118 passed in 61.47 s`**.

## Improvement gate

- `core.rs` warm all-5 end-to-end: **`5.69 s`** vs M30-P24 `12.44 s` (PASS, `-6.75 s`, 2.19x faster; `<= 10.0 s` met).
- `core.rs` receipt-warm end-to-end: **`5.42 s - 5.45 s`** vs M30-P24 `11.31 s` (PASS, `-5.86 s`, 2.08x faster; `<= 10.0 s` met).
- `creds.rs` warm end-to-end: **`5.04 s`** vs M30-P24 `12.70 s` (PASS, `-7.66 s`, 2.52x faster; `<= 10.0 s` met).
- Zero regressions in any guard, component, budget, or non-held staleness check.

## Follow-ups

- Carried from M30-P20, untouched: five kernel faults that wait the full patience, two constant 20 s waits, and one test failure seen once in 320 runs under 64 concurrent copies.

## Commits on `phase/M30-P25-under-ten-seconds`

- `571d68e3`: Cache git-batch Rust source loader and add guard fast paths (`test_no_hidden_characters.py`, `test_tab_press_rule.py`)
- `103a85f7`: Incremental `solid` mirroring, single-pass lexing, and `opt-level=0` `lico-core` gate build override (`solid.py`, `runner.rs`)
- `e25be7be`: Lazy Rust scan, `pygraph` disk cache, and `suite` hash reuse (`pygraph.py`, `testmap.py`, `suite.py`)
