# M30-P22 Report: Batched stale receipts and proof-preserving gate optimizations

- Status: done (2026-12-25, branch `phase/M30-P22-fast-receipts-and-gate`, `lico 0.10.20`, not merged or pushed)
- Version: 1.0.0
- Plan: [M30-P22 plan](../../../plans/202612/20261225/20261225_16_M30-P22_batched_receipts_and_gate_plan.md) (1.0.0)
- Branch: `phase/M30-P22-fast-receipts-and-gate`
- Base: `main` at `f82487f0` (`lico 0.10.20`)
- Verdict: pending (no window behavior changed; benchmark logs, xtask/pytest runs, and mutation checks are the evidence)

## What a person sees

Nothing in the app changes. Developer edit-to-gate turnaround drops sharply without changing `RECEIPT.json` proof semantics or any component budget.

## Summary of results

For a one-line edit inside `components/core/src/core.rs` (same edit as M30-P21 `trial_1.log`), aligned to `private/build/host_hostd` (NVMe) with bundled `rust-lld` and `cargo xtask test --stale --record` (default `jobs=4`):

| Step | M30-P21 (`trial_1.log`) | M30-P22 `core_first` | M30-P22 `core_warm` |
|---|---:|---:|---:|
| `cargo test --offline --profile gate -p lico-core` | 1.1 s | 6.4 s | 2.8 s |
| `cargo build --offline --profile gate` (M30-P21: `-p lico`, no `rust-lld`, separate dir; M30-P22: 3 bins, `rust-lld`, `host_hostd`) | 9.2 s | 3.5 s | 2.0 s |
| `suite select --changed` | 4.6 s | 0.4 s | 0.8 s |
| `solid measure components/core/src/core.rs --workers 12 --times` | 6.9 s | 8.3 s | 5.9 s |
| 12 stale receipts (`receipts_stale.sh` vs `cargo xtask test --stale --record`) | 105.0 s | 23.7 s (compile 9.5 s, `rc=1`*) | 13.9 s (compile 1.2 s, `rc=1`*) |
| `suite run --changed --receipts` | 28.7 s (build 4.6 s, tests 6.4 s) | 14.3 s (build 0.1 s, tests 9.4 s*) | 9.4 s (build skipped, tests 7.3 s*) |
| **Total (edit to end of gate)** | **155.5 s** | **56.6 s** | **34.9 s** |

\* In both `core` trials, 11 of 12 stale components passed and wrote their receipts; `lico-ssh` hit a pre-existing `answer_secs: 1` timeout test flake (`components/ssh/src/ssh_record_tests.rs:165`), so Option A withheld `lico-ssh`'s receipt and exited `1`. During `suite run --changed --receipts`, `cargo xtask verify` correctly failed on the missing `lico-ssh` receipt while `cargo xtask test lico-ssh` itself re-ran and passed (`8.3 s` in `core_first`, `7.3 s` in `core_warm`).

For a one-line edit inside `components/creds/src/creds.rs` (`creds_warm`, `rc_stale=0`, `cargo xtask verify` passed):

| Step | M30-P22 `creds_warm` |
|---|---:|
| `cargo test --offline --profile gate -p lico-creds` | 2.2 s |
| `cargo build --offline --profile gate -p lico -p lico-host -p lico-fake-engine --bins` | 2.9 s |
| `suite select --changed` | 0.4 s |
| `solid measure components/creds/src/creds.rs --workers 12 --times` | 4.4 s (9/9 noticed) |
| `cargo xtask test --stale --record` (1 stale component, compile 0.1 s, 36 passed, peak 10.4 MiB) | 2.4 s |
| `suite run --changed --receipts` (build 0.1 s, 20 tests in 4 files on 5 workers, 1.2 s, peak 179.5 MiB) | 4.4 s |
| **Total (edit to end of gate)** | **16.6 s** |
| Post-gate commit-hook dry check (`suite run --changed --receipts`) | 1.5 s (build skipped, all skipped by receipt) |

Doc-only commit hook timing (measured when committing the owed M30-P21 `Published` line, `778a0bea`): `pre-commit-suite` ran `tests/test_no_hidden_characters.py` (`4 passed`, `1.7 s`, peak `71.6 MiB`, build skipped).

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

## Verification

- `cargo test --offline -p lico-xtask`: **34 passed, 0 failed** (5 in `batched_receipts.rs`, 29 in `tools.rs`).
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs`.
- `private/venv/bin/python -B -m lico_measure.solid list`: `77 record(s), 0 to measure again`.
- `private/venv/bin/python -m lico_measure.drift check`: exit 0 (existing version warnings only: `agy` 1.6.4 vs 1.5.28, `codex` 0.179.0 vs 0.177.3).
- Combined 7 Python guard/selection test files (`test_tab_press_rule.py`, `test_selection_solid.py`, `test_selection.py`, `test_receipt_at_once.py`, `test_selection_manifests.py`, `test_size_ratchet.py`, `test_no_hidden_characters.py`): **100 passed in 235.24 s**.
- Mutation checks: **6/6 caught** in `tools/xtask/` (substring `package_id` match, lock multi-version `.take(1)`, skip `over_budget`, skip `run.failed > 0`, `has_flag` not skipping `--root` value, summing all `/proc` RSS) and **5/5 caught** in `src/lico_measure/` (drop `dirty` filter, drop `H` tag check, drop stage `0` check, drop `cases` from `_STMT_FIELDS`, return `""` instead of `None` for missing blob).
- Hygiene: zero `U+00B7` middle dots, zero private paths in added lines, `public_guard.py` passed on all commits, author/committer identity is the public noreply address only, all modified files remain within the 800-line ratchet.

## Hook and publication script audit (not edited in M30-P22)

1. **`pre-commit-cycle`**: step 5 checks `.venv/bin/python` (absent here; project uses `private/venv/bin/python`), so step 5 is a no-op and `pre-commit-suite` does all test gating. Step 3 spawns `git diff --cached -U0` + `sed` + 8x `grep -cE` per staged file.
2. **`pre-commit-suite`**: calls `suite select --changed --json` and then `suite run --changed --receipts`, running `select` twice per commit. It checks dirty/untracked files only in `src/` and `tests/` (not `components/`), and omits `TMPDIR` (defaults to system `/tmp`).
3. **Publication `push.sh` release build**: unsets `CARGO_TARGET_DIR`, so `cargo build --release -p lico` compiles directly onto the rotational HDD without `rust-lld` (**253 s / 4m 13s** in M30-P21). Routing release builds to NVMe with `rust-lld` requires no semantic change.
4. **Publication `check.sh` / `recheck.sh`**: runs `xtask check`, `xtask verify`, `drift check` (also called inside `acceptance`), `solid list`, `guards_committed` (**77.5 s**), and `acceptance` (**158.9 s**) sequentially. Invoking `debug/xtask` directly when fresh avoids ~1.06 s/call `cargo` wrapper overhead; independent read-only steps can run in parallel.
5. **Stale temp entries**: the trial job temp directory (`jobtmp`) currently holds **22,990 stale entries** (`wc -l` = 22,991 including header) and should be pruned.
6. **Redundant `verify` inside `suite.py`**: when `stale_components()` returned empty and no component job ran, `cargo xtask verify` (0.4-0.7 s) repeats the same `verify_stale()` check.

## Owner decisions needed to reach ~10 s

Option A brought a `core.rs` edit from **155.5 s** down to **34.9 s warm** (and `creds.rs` to **16.6 s**), with `solid measure` (5.9 s), batched 12-component receipts (13.9 s), `cargo test` (2.8 s), `cargo build` (2.0 s), and `suite run` (9.4 s). Reaching the ~10 s target on `core.rs` requires changing proof or cadence rules, which needs an explicit owner decision:

1. **Receipt Option B**: allow a held change inside a solid file (no promise or test change) to leave dependent components' `RECEIPT.json` untouched instead of re-running all 12 dependent crates (saves ~13.9 s warm on `core.rs`).
2. **Skipping full `lico` binary link on a held kernel edit**: skip `cargo build --profile gate -p lico ...` before commit when only a held file body changed (saves ~2.0-3.5 s; same semantic trade-off as Option B).
3. **`acceptance` cadence in `check.sh`**: run the 158.9 s acceptance check only when `[acceptance].triggers` changed or on release (saves ~159 s per non-release publication).
4. **`recheck.sh` doc-only fast path**: skip re-running `test_selection_solid.py` (77.5 s) when only docs changed since the previous full check.

## Commits on `phase/M30-P22-fast-receipts-and-gate`

- `b87e3635`: Option A batched stale receipt recording in `tools/xtask/`
- `cdce406d`: Proof-preserving `src/lico_measure/` optimizations
- `778a0bea`: Owed M30-P21 `Published` line (`PR #61`, `main` at `f82487f0`)
- Final docs commit: this plan and report (SHA reported to coordinator after commit)
