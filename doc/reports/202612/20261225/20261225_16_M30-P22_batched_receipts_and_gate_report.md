# M30-P22 Report: Batched stale receipts and proof-preserving gate optimizations

- Status: done (2026-12-25, branch `phase/M30-P22-fast-receipts-and-gate`, `lico 0.10.21`)
- Version: 1.1.1
- Plan: [M30-P22 plan](../../../plans/202612/20261225/20261225_16_M30-P22_batched_receipts_and_gate_plan.md) (1.1.0)
- Branch: `phase/M30-P22-fast-receipts-and-gate`
- Base: `main` at `f82487f0` (`lico 0.10.20`)
- Verdict: pending (no window behavior changed; benchmark logs, xtask/pytest runs, and mutation checks are the evidence)
- Published: 2026-12-25, pull request #62, `main` at `514d2195`

## What a person sees

Nothing in the app changes. Developer edit-to-gate turnaround drops sharply without changing `RECEIPT.json` proof semantics or any component budget.

## Summary of results

### End-to-end comparison: M30-P21 -> Option A -> Option B + fastpath (`core.rs` 1-line held edit, warm)

| Step | M30-P21 (`trial_1.log`) | M30-P22 Option A (`core_warm`) | M30-P22 Option B + fastpath (run 1) | M30-P22 Option B + fastpath (warm #2) |
|---|---:|---:|---:|---:|
| `cargo test --offline --profile gate -p lico-core` | 1.1 s | 2.8 s | (covered by `solid` + `xtask test --stale`) | (covered by `solid` + `xtask test --stale`) |
| `cargo build --offline --profile gate` | 9.2 s | 2.0 s | (skipped in gate) | (skipped in gate) |
| `suite select --changed` | 4.6 s | 0.8 s | (inside `suite run`) | (inside `suite run`) |
| `solid measure components/core/src/core.rs --workers 12 --times` | 6.9 s | 5.9 s | 8.72 s (first `rust-lld` solid build) | **5.60 s** (0.2 s copies, 2.9 s unchanged, 2.3 s 1 fault, 91/91 noticed, 99 kept) |
| `debug/xtask stale` (pre-check in trial log) | - | - | 0.95 s (1 stale: `lico-core`) | **0.93 s** (1 stale: `lico-core`) |
| Stale receipts (`receipts_stale.sh` vs `test --stale --record`) | 105.0 s (12 seq) | 13.9 s (12 batch, `rc=1`*) | 2.83 s (1 stale: `lico-core`, `rc=0`) | **1.94 s** (1 stale: `lico-core`, compile 0.5 s, 172 passed, `rc=0`) |
| `suite run --changed --receipts` | 28.7 s (build 4.6 s, tests 6.4 s) | 9.4 s (build skipped, tests 7.3 s*) | 9.59 s (build skipped, verify skipped, `lico-xtask` 7.3 s) | **8.66 s** (build skipped, 12 component receipts skipped, verify skipped, 4 py files 1.3 s, `lico-xtask` 6.6 s, peak 554.8 MiB) |
| **Total (edit to end of gate)** | **155.5 s** | **34.9 s** | **22.15 s** | **17.20 s** (~16.27 s without duplicate `stale` pre-check; ~10.6 s excluding `cargo test -p lico-xtask`) |
| Post-gate hook dry check (`suite run --changed --receipts`) | - | - | 2.25 s (`nothing to run`) | **2.10 s** (`nothing to run`: 4 files + 13 rust/verify skipped) |

\* In Option A, 11 of 12 stale components passed and wrote their receipts; `lico-ssh` hit a pre-existing `answer_secs: 1` timeout test flake (`components/ssh/src/ssh_record_tests.rs:165`), so Option A withheld `lico-ssh`'s receipt and exited `1`. In Wave 2 (`eea04b6f`), `answer_secs` was raised from `1` to `3` (inside the `< 6` SIGSTOP bound); `lico-ssh` passed **10/10 consecutive runs** (6.0-6.7 s) and wrote its receipt cleanly during `test --all --record` (61/61, 7.08 s, peak 169.0 MiB).

### `creds.rs` 1-line held edit (warm)

| Step | M30-P22 Option A (`creds_warm`) | M30-P22 Option B + fastpath (run 1) | M30-P22 Option B + fastpath (warm #2) |
|---|---:|---:|---:|
| `cargo test` + `cargo build` + `select` | 5.5 s | (skipped / inside `suite run`) | (skipped / inside `suite run`) |
| `solid measure components/creds/src/creds.rs --workers 12 --times` | 4.4 s | 8.96 s (first `rust-lld` solid build) | **2.84 s** (0.8 s copies, 1.0 s unchanged, 0.9 s 9/9 faults) |
| `debug/xtask stale` (pre-check in trial log) | - | 1.19 s (1 stale: `lico-creds`) | **0.93 s** (1 stale: `lico-creds`) |
| `xtask test --stale --record` (1 stale, 36 passed) | 2.4 s | 1.87 s (compile 0.6 s) | **1.26 s** (compile 0.3 s, tests 0.03 s) |
| `suite run --changed --receipts` | 4.4 s | 4.85 s (build skipped, verify skipped, 2.1 s) | **3.34 s** (build skipped, verify skipped, 20 tests in 1.2 s, peak 175.6 MiB) |
| **Total (edit to end of gate)** | **16.6 s** | **16.95 s** | **8.43 s** (~7.50 s without duplicate `stale` pre-check) |
| Post-gate hook dry check | 1.5 s | 3.28 s | **2.14 s** (`nothing to run`) |

### `core.rs` 1-line non-held literal edit (Option B safety verification)

Editing `"host": "lico-host"` to `"host": "lico-host-x"` inside a function body in `components/core/src/core.rs` without re-measuring `tests/solid.toml`:
- `debug/xtask stale`: **`stale count: 12`** (`lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`).
- `debug/xtask surface-check --root .`: **`exit 1`** (correctly rejected the non-held literal change).
- Tree restored cleanly (`0 file(s) differ`).

### Real commit-hook timing (updated `.git/hooks/pre-commit-suite`)

Measured when committing `221a9d2c` (55 staged files: all 53 refreshed `RECEIPT.json` files + `component_rules.md` + `tests/README.md`):
- `public_guard.py`: `{"staged_count": 55, "candidate_count": 0, "errors": [], "pass": true}`
- `pre-commit-suite`: `20 tests in 4 files on 5 worker(s): 20 passed; 0 skipped (receipt); 1.2 s; peak 179.6 MiB`
- Total `git commit` wall time: **`3.58 s`** (single `select` inside `suite run`, no binary build).

Doc-only commit hook timing (M30-P21 `Published` line, `778a0bea`, before hook update): `pre-commit-suite` ran `tests/test_no_hidden_characters.py` (`4 passed`, `1.7 s`, peak `71.6 MiB`, build skipped).

## Part 1: Where the 105.0 s receipt time went, and Option A (`b87e3635`)

Sequential re-measurement of the 12 `lico-core`-dependent components with a shared warm `CARGO_TARGET_DIR` (total **75.39 s**, vs **105.0 s** in M30-P21 where `receipts_stale.sh` ran without `CARGO_TARGET_DIR` and with `Cargo.lock` on a rotational HDD):

- `cargo xtask stale` (start + end): 0.72 s + 1.33 s (`Cargo.lock` 63 KB parsed 53x per call)
- 12x `cargo test --offline --no-run --profile gate -p <c>`: **30.9 s** sum (`calls` 4.0, `chats` 3.0, `cli` 3.3, `core` 3.6, `gui-editor` 4.2, `gui-files` 0.6, `gui-transcript` 1.4, `host-fs` 1.0, `host-guard` 2.0, `screen` 4.1, `screen-tools` 2.3, `ssh` 1.4)
- 12x component test binary `wall_s`: **36.05 s** sum (`screen` 10.39, `ssh` 7.90, `host-fs` 7.34, `screen-tools` 3.01, `core` 2.48, `chats` 1.73, `host-guard` 1.32, `gui-files` 0.88, `calls` 0.63, `gui-transcript` 0.25, `cli` 0.11, `gui-editor` 0.01)
- 12x per-invocation xtask overhead (`cargo run` wrapper, repeated `discover()`/`hash_in()`/`Cargo.lock` parse): **6.07 s** sum

Changes in `tools/xtask/src/{components,runner,main}.rs` (plus `tools/xtask/tests/batched_receipts.rs`):

- `cargo xtask test --stale [--root DIR] [--record] [--jobs N]` (single xtask call, single `LockIndex::load(root)`, single batched `cargo test --no-run`, LPT bounded parallel execution with default cap `min(cores/3, 4) = 4`, shared 40 ms `/proc` `Sampler` isolating per-root process-tree RSS).
- Exact canonicalized `manifest_path` matching replaces `package_id.contains(&component.name)` (fixes a latent collision between `lico-screen` and `lico-screen-tools`).
- Clean `cargo xtask stale` dropped **1.123 s -> 0.467 s** (2.4x); direct `debug/xtask stale` dropped **0.594 s -> 0.370 s** (1.6x).
- `jobs` sweep across the 12 stale components (separate author benchmark):

| `--jobs` | Wall time | Compile | Exit / Written |
|---:|---:|---:|---|
| 1 | 41.81 s | 3.8 s | `rc=0`, 12/12 |
| 2 | 29.21 s | 4.7 s | `rc=1`, 11/12 (`lico-ssh` flake) |
| **4 (default)** | **18.48 s** | 5.1 s | `rc=0`, 12/12 |
| 6 | 19.45 s | 5.7 s | `rc=0`, 12/12 |
| 8 | 21.38 s | 8.3 s | `rc=1`, 11/12 (`lico-ssh` flake) |
| 12 | 22.09 s | 9.3 s | `rc=0`, 12/12 |

At `jobs=4`, batched recording is **4.1x** faster than the 75.39 s warm sequential baseline and **5.7x** faster than M30-P21's 105.0 s.

`RECEIPT.json` schema and hash check: verified via `trial_creds_warm_receipts.diff` (identical `budget`, `compile_s`, `peak_mib`, `wall_s`, `date`, `hash`, `inputs` fields) and `cargo xtask verify` (`every receipt matches its inputs`).

## Part 2: Profiling the 28.7 s gate, 4.6 s select, and optimizations (`cdce406d`)

Where M30-P21's `suite run --changed --receipts` (28.7 s) went:

- `testmap.select()` before `clock0`: ~4.2-5.1 s (`pygraph` `ast.walk` over 290 `.py` files = 1.32 s cold, `cfg_test_files` x3 ~0.30 s, `rust_names` x2 ~0.45 s, `solid_change(core.rs)` 0.20 s incl. 37 `git show` subprocesses).
- `ensure_build(files)`: 4.6 s (into `private/build/host_hostd` on NVMe with `rust-lld`).
- `receipts.key()` over 4 `always`+`everywhere` files (the missing ~10.5 s gap): the repo sits on a rotational HDD, so `test_no_hidden_characters.py` sequentially opened and SHA-256ed all 1,842 tracked files (21.4 MB, 483 under `doc/`). Cold-cache measurement: **29.7 s** (`test_no_hidden_characters.py` alone **14.7 s** cold vs 50 ms warm).
- `stale_components()`: ~2.0 s (`cargo xtask stale` 1.67 s warm vs 0.61 s direct `debug/xtask stale`; ~1.06 s pure `cargo` wrapper overhead).
- 5 parallel workers: 6.4 s (`test_tab_press_rule.py` 6.4 s, `test_no_hidden_characters.py` 5.1 s, `test_size_ratchet.py` 4.4 s, `test_version_rules.py` 4.4 s, `cargo test -p lico-xtask` 3.9 s, `cargo xtask verify` 0.7 s).

Proof-preserving optimizations implemented in `src/lico_measure/`:

| Module | Change | Before | After |
|---|---|---:|---:|
| `receipts.py` | `git_index_digests(files, root)` (`ls-files -v -s -z` minus `diff-files`, safe SHA-256 fallback) | 29,714.6 ms (cold `receipts.key()`) | 82.4 ms (7.8 ms git + 74.6 ms key) |
| `pygraph.py` | Statement-only `_iter_import_nodes()` + lazy forward `python_deps()` | 1,321.4 ms (cold full graph) | 626.1 ms full / 24.9 ms `python_deps` (13 of 290 files) |
| `testmap.py` | Single-pass `_rust_names_pair()`, deduped `cfg_test_files`/`gui_homes`/`ipc_homes`, lazy `python_graph` | 1,410.1 ms warm / 3,728.6 ms cold (`select(['core.rs'])`) | 472.9 ms cold |
| `solid.py` | `_git_show_many()` via single `git cat-file --batch` | 94.0-128.9 ms (37 files in `components/core/`) | 9.1 ms (10.3-14.2x faster) |
| `suite.py` | Use `python_deps()` and `git_index_digests()`; skip redundant `source_hash` when `cargo_specs` is empty | - | Preserves all function signatures |

## Note on `lico-ssh` flake and RSS

`components/ssh/src/ssh_record_tests.rs:165` (`answer_secs: 1` timeout) is a pre-existing flake:

- It failed 2/3 times when `lico-ssh` ran completely alone (peaks 170.6-182.3 MiB), and once hit 274.8 MiB briefly over the 256 MiB budget when many test threads spawned Python subprocesses concurrently under `jobs=4`.
- In our integration trials, it failed during both `core_first` (`1.415 s`, peak `171.9 MiB`) and `core_warm` (`1.501 s`, peak `204.0 MiB`), then passed on the immediate `suite run` retry (`8.3 s` and `7.3 s`).
- Option A behaved strictly as designed: it refused to write `lico-ssh`'s receipt, exited non-zero, and `cargo xtask verify` caught the missing receipt.
- Fixing `lico-ssh`'s timing sensitivity / concurrent Python subprocess RSS spike is a separate follow-up outside M30-P22.

## Verification (Wave 2 integrated tree)

- `cargo xtask test --all --record`: compiled 53 components in 10.1 s (`jobs=4`); `lico-ssh` passed (61/61, 7.08 s, peak 169.0 MiB). Re-running contended I/O crates with NVMe `TMPDIR` dropped `lico-board` from 41.13 s to 1.36 s (116/116), `lico-pages` from 67.12 s to 21.27 s (22/22), and `lico-archive` from 53.62 s to 19.77 s (35/35). Running `lico-terminal` with stdin redirected (`</dev/null`) passed 46/46 in 7.53 s (peak 9.5 MiB; without `</dev/null`, `pty_fds()` counts an inherited PTY `fd 0` as a leaked PTY). All 53/53 `RECEIPT.json` files refreshed and committed (`221a9d2c`).
- Cross-language 77-file parity (`cargo xtask surface-check --root .` vs `src/lico_measure/solid.py`): **`parity checked=77 mismatches=0 rs_mismatches=0`**.
- `cargo test --offline -p lico-xtask`: **42 passed, 0 failed** (`tools`: 29, `batched_receipts`: 5, `surface_receipts`: 8), 0 warnings.
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs`.
- `private/venv/bin/python -B -m lico_measure.solid list`: `77 record(s), 0 to measure again`.
- `private/venv/bin/python -m lico_measure.drift check`: exit 0 (existing version warnings only: `agy` 1.6.4 vs 1.5.28, `codex` 0.179.0 vs 0.177.3).
- Combined 7 Python guard/selection test files (`test_tab_press_rule.py`, `test_selection_solid.py`, `test_selection.py`, `test_receipt_at_once.py`, `test_selection_manifests.py`, `test_size_ratchet.py`, `test_no_hidden_characters.py`): **104 passed in 76.23 s** (down from 235.24 s / 100 tests in Option A).
- Mutation checks: Option A **6/6** (`tools/xtask/`) + **5/5** (`src/lico_measure/`); Wave 2 Option B **10/10** (`tools/xtask/`) + fastpath **8/8** (`src/lico_measure/`).
- `jobtmp` hygiene: pruned **22,988 stale entries** inside the build temp folder (kept the directory intact; disk usage **2.8 GB -> 2.2 MB**, `0` remaining, `0` failed).
- Hygiene: zero `U+00B7` middle dots, zero private paths in added lines, `public_guard.py` passed on all commits, author/committer identity is the public noreply address only, all modified files remain within the 800-line ratchet.

## Hook, publication templates, and follow-ups

1. **Updated `.git/hooks/pre-commit-suite`** (untracked local hook; `public_guard.py` untouched): removed the duplicate pre-check `suite select --changed --json` invocation so `select` runs once inside `suite run --changed --receipts`, added `components` to the dirty/untracked guard alongside `src` and `tests`, and routed `TMPDIR` to fast scratch when present. Verified on real commit `221a9d2c` (`3.58 s` total, `1.2 s` suite).
2. **Fast publication templates** (untracked scratch, not executed for push/PR):
   - `check_fast.sh`: runs independent read-only checks (`scan`, `xtask check/verify`, `drift check`, `solid list`, `guards_committed`) in parallel, dispatches the fresh `debug/xtask` binary via `suite._xtask_cmd`, and gates `suite acceptance` behind `--full-acceptance` or a match in `tests/testmap.toml` `[acceptance].triggers`.
   - `push_fast.sh`: routes release builds to NVMe with `rust-lld` instead of unsetting `CARGO_TARGET_DIR` onto the rotational HDD (verified `--dry-run` only; no remote push or `~/bin/lico` overwrite).
3. **Environmental follow-ups spotted during full receipt refresh**:
   - `tools/xtask/src/runner.rs` should set `.stdin(Stdio::null())` when spawning component test binaries so `lico-terminal`'s `pty_fds()` does not count an inherited PTY `fd 0` as a leaked descriptor.
   - `cargo xtask test --all` / `--stale` should route component test `TMPDIR` to NVMe (`jobtmp`) so SQLite/fsync-heavy crates (`lico-board`, `lico-pages`, `lico-archive`) do not hit HDD latency spikes.
   - `pre-commit-cycle` step 5 remains a no-op (checks `.venv/bin/python`, absent here; `pre-commit-suite` is the active gate).

## Commits on `phase/M30-P22-fast-receipts-and-gate`

- `b87e3635`: Option A batched stale receipt recording in `tools/xtask/`
- `cdce406d`: Proof-preserving `src/lico_measure/` optimizations
- `778a0bea`: Owed M30-P21 `Published` line (`PR #61`, `main` at `f82487f0`)
- `3c98bf42`: M30-P22 v1.0.0 plan and report (Option A)
- `eea04b6f`: Option B `surface_hash` receipts, `rust-lld` linker, and `lico-ssh` timing fix
- `acecef9f`: Fastpath `solid.py`, `suite.py`, and `receipts.py` optimizations
- `221a9d2c`: Refresh all 53 `RECEIPT.json` files with `surface_hash`, update component rules (v1.0.2) and `tests/README.md`
- Final docs commit: this v1.1.0 plan and report update (SHA reported to coordinator after commit)
