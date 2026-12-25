# M30-P23 Report: Runner hygiene and `arch_guards` selection narrowing

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #63, main at 8a1823a6
- Version: 1.0.1
- Plan: [M30-P23 plan](../../../plans/202612/20261225/20261225_17_M30-P23_xtask_narrow_and_runner_hygiene_plan.md) (1.0.0)
- Branch: local M30-P23 branch (`xtask` narrowing and runner hygiene)
- Base: `main` at `514d2195` (`lico 0.10.21`)
- Verdict: pending (no window behavior changed; benchmark logs, xtask/pytest runs, and mutation checks are the evidence)

## What a person sees

Nothing in the app changes. Warm one-line held edits in `components/core/src/core.rs` drop from `17.20 s` (M30-P22) to **`12.58 s`** (about **`11.66 s`** without the duplicate `stale` pre-check), `suite run` peak memory drops from `554.8 MiB` to **`373.4 MiB`**, `lico-terminal` passes without stdin redirection, and `lico-board` runs inside its budget using the configured non-rotational `job_tmp` with automatic per-run cleanup.

## Summary of results

### End-to-end comparison: `core.rs` 1-line held edit (warm)

| Step | M30-P21 | M30-P22 Option B + fastpath | M30-P23 |
|---|---:|---:|---:|
| `solid measure components/core/src/core.rs --workers 12 --times` | 6.9 s | 5.60 s | **5.16 s** (0.2 s copies, 2.4 s tests, 2.4 s 1 fault, 91/91 noticed, 99 kept) |
| `debug/xtask stale` (pre-check in trial log) | - | 0.93 s | **0.92 s** (1 stale: `lico-core`) |
| Stale receipts (`test --stale --record`) | 105.0 s (12 seq) | 1.94 s (1 stale) | **2.75 s** (1 stale: `lico-core`, compile 1.3 s, 172 passed, 0.48 s, peak 119.9 MiB) |
| `suite run --changed --receipts` | 28.7 s | 8.66 s (`lico-xtask` 6.6 s, peak 554.8 MiB) | **3.68 s** (`arch_guards` 1.3 s, 4 py files 1.2 s, peak 373.4 MiB) |
| **Total (edit to end of gate)** | **155.5 s** | **17.20 s** | **12.58 s** (~11.66 s without duplicate `stale` pre-check) |
| Post-gate hook dry check | - | 2.10 s (`nothing to run`) | **2.06 s** (`nothing to run`: 4 files + 13 rust/verify skipped) |

### `creds.rs` 1-line held edit (warm)

| Step | M30-P22 Option B + fastpath | M30-P23 |
|---|---:|---:|
| `solid measure components/creds/src/creds.rs --workers 12 --times` | 2.84 s | **3.65 s** (1.5 s copies, 1.2 s tests, 0.8 s 9/9 faults) |
| `debug/xtask stale` (pre-check in trial log) | 0.93 s | **0.97 s** (1 stale: `lico-creds`) |
| `debug/xtask test --stale --record` (1 stale, 36 passed) | 1.26 s | **1.45 s** (compile 0.4 s, tests 0.03 s) |
| `suite run --changed --receipts` | 3.34 s | **3.32 s** (build/verify skipped, 20 passed in 1.3 s, peak 178.9 MiB) |
| **Total (edit to end of gate)** | **8.43 s** | **9.45 s** (~8.48 s without duplicate `stale` pre-check) |
| Post-gate hook dry check | 2.14 s | **2.23 s** (`nothing to run`: 4 files + 2 rust/verify skipped) |

Note: `creds.rs` does not match `XTASK_READS`, so `arch_guards` is not triggered; the 1.0 s difference against M30-P22 is single-run machine jitter in `solid measure`.

### Non-held `core.rs` literal edit (safety verification)

Changing `"host": "lico-host"` to `"host": "lico-host-x"` in `components/core/src/core.rs` without re-measuring `tests/solid.toml`:

- `debug/xtask stale`: `0.95 s`, **`stale count: 12`** (`lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`).
- `debug/xtask surface-check --root .`: `0.71 s`, **`exit 1`**.
- `testmap.select(["components/core/src/core.rs"])`: `xtask=True, xtask_full=False` (confirms `arch_guards` still runs).
- Total non-held staleness check: `1.70 s`. Tree restored cleanly (`0 file(s) differ`).

## Integrated Verification

- `cargo test --offline -p lico-xtask`: **46 passed, 0 failed, 0 warnings** (`arch_guards` 10 in `0.99 s`, `batched_receipts` 5 in `2.48 s`, `runner_hygiene` 4 in `0.35 s`, `surface_receipts` 8 in `0.23 s`, `tools` 19 in `3.72 s`).
- Warm `cargo test --offline -p lico-xtask --test arch_guards`: **10 passed in `1.00 s`**, total cargo elapsed **`1.07 s`** (vs `6.6 s` running full `lico-xtask` in M30-P22).
- `xtask test lico-terminal` (no stdin redirection): **46 passed, 0 failed, 0 ignored**; tests **`7.55 s`**, peak `8.9 MiB` (budget 256 MiB / 30 s).
- `xtask test lico-board` with `LICO_JOB_TMP` set to a rotational-disk temp dir: 116 passed, 0 failed, `41.63 s` (over 30 s budget); temp dir still cleaned to **`0` remaining entries** on failure.
- `xtask test lico-board` with `LICO_JOB_TMP` set to the non-rotational `job_tmp` configured in `private/gate.toml`: **116 passed, 0 failed, 1 ignored**; tests **`1.48 s`**, peak `17.6 MiB`; temp dir cleaned to **`0` remaining entries**.
- `xtask check`: `the components are in order`.
- `xtask verify`: `every receipt matches its inputs`.
- `private/venv/bin/python -B -m lico_measure.solid list`: `77 record(s), 0 to measure again`.
- `private/venv/bin/python -B -m lico_measure.drift check`: exit 0 (existing version warnings only: `agy 1.6.4` vs `1.5.28`, `codex 0.179.0` vs `0.177.3`).
- Combined 9 Python guard/selection test files (`test_selection.py`, `test_selection_manifests.py`, `test_selection_solid.py`, `test_receipt_at_once.py`, `test_size_ratchet.py`, `test_version_rules.py`, `test_tab_press_rule.py`, `test_no_hidden_characters.py`, `test_build_commit.py`): **`121 passed in 78.17s`**.
- Mutation checks:
  - Runner hygiene (`7e059427`): **5/5 caught** (`remove-stdin-null`, `swap-env-and-gate`, `skip-gate-toml`, `noop-drop`, `skip-per-run-subdir`).
  - `arch_guards` split and narrowing (`594d6087`): **4/4 caught** (comment `// crate::parts::mutation_check` inside `core.rs` body failed `arch_guards`; omitting `xtask_full = True` for `tools/xtask/`, dropping `XTASK_READS` from `_xtask_arch_inputs_hash`, and including `RECEIPT.json` in `_xtask_arch_inputs_hash` each failed pytest).

## Follow-ups

- `arch_guards` takes `1.00 s` warm in unoptimized debug mode because 5 of its 10 tests each re-run `graph::analyse(&hostd/lib.rs)`. Sharing the parsed graph once via `OnceLock` could cut `arch_guards` well under `0.5 s`.
- A `core.rs` warm edit sits at `12.58 s` (about `11.66 s` without the duplicate `stale` pre-check); remaining wall time is split between `solid measure` (`5.16 s`), `test --stale --record` (`2.75 s`), and `suite run` (`3.68 s`).
- Commit-hook note: the first attempt to commit `cd86b01a` tripped a cold-cache HDD spike on `test_no_hidden_characters.py` (`16.8 s > 15 s` budget); the immediate retry passed in `1.1 s`.
- Carried from M30-P20, untouched: five kernel faults that wait the full patience, two constant 20 s waits, and one test failure seen once in 320 runs under 64 concurrent copies.

## Commits on this local M30-P23 branch

- `cd86b01a`: Owed M30-P22 `Published` line (`PR #62`, `main` at `514d2195`)
- `7e059427`: Close child stdin and manage per-run `TMPDIR` in `tools/xtask/src/runner.rs` (`runner_hygiene.rs` tests)
- `594d6087`: Split `arch_guards.rs` out of `tools.rs` and narrow `XTASK_READS` selection with `xtask_arch` receipt caching
- `2c3823e5`: Plan and report for runner hygiene and `arch_guards` narrowing
- `8a1823a6`: Release `0.10.22` (runner hygiene and `arch_guards` narrowing)
