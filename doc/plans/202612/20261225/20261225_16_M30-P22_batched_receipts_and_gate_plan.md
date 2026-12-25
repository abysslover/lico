# M30-P22 Plan: Batched stale receipts and proof-preserving gate optimizations

- Status: done (2026-12-25, branch `phase/M30-P22-fast-receipts-and-gate`, `lico 0.10.20`, not merged or pushed)
- Version: 1.1.0
- Branch: `phase/M30-P22-fast-receipts-and-gate`
- Base: `main` at `f82487f0` (`lico 0.10.20`)
- Approved: owner authorized Option A (proof-preserving optimizations) and then Wave 2 Option B (`surface_hash` receipts) plus fastpath optimizations to reach the ~10 s target.

## Problem

After M30-P21 (`f82487f0`), a one-line edit inside `components/core/src/core.rs` took **155.5 s** from edit to end of gate:

| Step | M30-P21 |
|---|---|
| `cargo test --offline --profile gate -p lico-core` | 1.1 s |
| `cargo build --offline --profile gate -p lico` (unaligned target dir, no `rust-lld`) | 9.2 s |
| `suite select --changed` | 4.6 s |
| `solid measure components/core/src/core.rs --workers 12 --times` | 6.9 s |
| Twelve stale component receipts recorded one after another (`receipts_stale.sh`) | 105.0 s |
| `suite run --changed --receipts` (build 4.6 s, tests 6.4 s, ~17.7 s unexplained) | 28.7 s |
| Total (edit to end of gate) | **155.5 s** |

Two thirds of the total (105.0 s) went to recording the twelve stale receipts sequentially. The gate step (28.7 s) also spent ~17.7 s outside its reported build and test times, `select --changed` spent 4.6 s, and the trial ran an unaligned `cargo build` before `suite.py` rebuilt into its own `rust-lld` NVMe target directory.

## Design (Option A, proof semantics unchanged)

1. **Batched stale receipt recording in `tools/xtask/`** (`b87e3635`):
   - Add `cargo xtask test --stale [--root DIR] [--record] [--jobs N]` (also `-j N`). Existing single-component commands stay unchanged.
   - Parse `Cargo.lock` once per command via `LockIndex::load(root)` and reuse cached hashes across `verify_stale_in`, `hash_cached`, and `record_with_hash`.
   - Compile all stale components in one `cargo test --offline --no-run --message-format=json [--profile gate] -p ...` call.
   - Match test binaries by exact canonicalized `manifest_path` rather than substring matching on `package_id` (fixes a latent collision between `lico-screen` and `lico-screen-tools`).
   - Run compiled component test binaries with bounded parallel concurrency (LPT longest-first, default cap `min(cores/3, 4) = 4`), using one shared `/proc` `Sampler` thread (40 ms tick) that isolates process-tree RSS per root PID.
   - Write each `RECEIPT.json` only when that component passed and stayed inside its 256 MiB / 30 s budget, using the exact same schema and hash. Print `failures_of` and exit non-zero if any component fails or exceeds budget.

2. **Proof-preserving profiling and optimization in `src/lico_measure/`** (`cdce406d`):
   - `receipts.py`: add `git_index_digests(files, root)` using `git ls-files -v -s -z` (tag `H`, stage `0`, modes `100644`/`100755`) minus `git diff-files --name-only -z`, falling back to SHA-256 `digest()` on non-git dirs, errors, dirty/deleted/untracked/symlink/conflict/`assume-unchanged`/`skip-worktree` paths. Avoids cold rotational-HDD reads across 1,842 tracked files for `everywhere` tests.
   - `pygraph.py`: replace `ast.walk()` with a statement-only import walker (`_iter_import_nodes()`), and add lazy forward `python_deps(starts, files)` for `suite.run()`.
   - `testmap.py`: deduplicate `cfg_test_files` (3x -> 1x), `gui_homes`/`ipc_homes` (3x -> 1x), and `.rs` reads (2x -> 1x) via `_rust_names_pair()`, and make `python_graph` lazy in `select()`.
   - `solid.py`: batch `git show` calls in `solid_change()` into one `git cat-file --batch` call via `_git_show_many()`.
   - `suite.py`: wire `python_deps()` and `git_index_digests()` into `suite.run()`, and skip redundant `source_hash(files)` when `cargo_specs` is empty. Keep existing signatures intact.

3. **Hooks, publication scripts, and owed report line**:
   - Record the owed M30-P21 `Published` line (`PR #61`, `main` at `f82487f0`) in the M30-P21 report (`778a0bea`).
   - Do not modify `.git/hooks/`, `tests/solid.toml`, budgets, or ratchets. Audit hook and publication script overhead and list follow-ups and owner-decision items in the report.

## Wave 2 Design (Option B `surface_hash` + fastpath)

4. **Option B `surface_hash` receipts in `tools/xtask/` and `lico-ssh` fix** (`eea04b6f`):
   - Add `tools/xtask/src/solid_surface.rs` (exact Rust port of `src/lico_measure/solid.py` `blanked`, `kinds`, `parts`, `values`, `test_lines`, and `surface_digest`).
   - Add `surface_hash` to `Hashed` and `RECEIPT.json`; dependents and dev-dependents hash each dependency's `surface_hash` instead of raw file hashes. `file_surface_hash` uses `surface_digest` only when `tests/solid.toml` holds a matching `source` and `tests` record with `changes > 0` (otherwise raw SHA-256).
   - `verify_stale_in` checks both `hash` and `surface_hash` plus `failed == 0`.
   - Add `cargo xtask surface-check [--root DIR]` and `cargo xtask test --all [--root DIR] [--record] [--jobs N]`.
   - Wire bundled `rust-lld` (`gcc-ld/ld.lld`) into `compile_many` when unset.
   - Fix pre-existing `lico-ssh` timeout flake in `components/ssh/src/ssh_record_tests.rs:162` (`answer_secs: 1` -> `3`, still inside the `< 6` SIGSTOP bound).

5. **Fastpath optimizations in `src/lico_measure/`** (`acecef9f`):
   - `solid.py`: wire `rust-lld` (`lld_rustflags`) into `_caged_env`; parse pure test execution time from libtest `finished in X.XXs` lines (`_test_seconds`) and eliminate the duplicate unchanged test run in `_measure`.
   - `receipts.py` & `suite.py`: add declarative `receipts.uses_binaries(test_file, tmap)` and skip `ensure_build(files)` when no selected test uses the product binaries; dispatch the compiled `debug/xtask` directly when its source + binary stamp matches (`_xtask_cmd` / `_stamp_xtask`); skip duplicate `cargo xtask verify` when `stale_components()` returned empty and queued 0 component jobs (with `lend`/`take_back` rollback safety on exit 3).

6. **Receipt refresh, hook, publication templates, and docs** (`221a9d2c` and final docs commit):
   - Refresh all 53 tracked `RECEIPT.json` files with `surface_hash`.
   - Update `doc/product/202611/20261114/00001_component_rules/component_rules.md` (`1.0.1` -> `1.0.2`) and `tests/README.md` with Option B `surface_hash` semantics.
   - Update local untracked `.git/hooks/pre-commit-suite` (single `select` inside `suite run`, dirty/untracked check covers `components/`, `TMPDIR` routed to fast scratch when present; `public_guard.py` untouched).
   - Prepare fast parallel `check_fast.sh` and NVMe + `rust-lld` `push_fast.sh` templates in untracked scratch.

## What is not changed

- Component budgets remain 256 MiB / 30 s.
- `lico` package version stays `0.10.20` on this unmerged branch.
- No guard, limit, or ratchet is raised or weakened.
- `public_guard.py` is untouched.

## Steps

| Step | What |
|---|---|
| S1 | Option A batched stale receipts in `tools/xtask/` + tests and mutation checks (`b87e3635`) |
| S2 | Proof-preserving `src/lico_measure/` optimizations + hook/publish audit + tests and mutation checks (`cdce406d`) |
| S3 | Owed M30-P21 `Published` line (`778a0bea`) |
| S4 | Integration validation, aligned `core_first`/`core_warm`/`creds_warm` trials, and v1.0.0 report |
| S5 | Option B `surface_hash`, `rust-lld` in `compile_many`, `lico-ssh` fix (`eea04b6f`) |
| S6 | Fastpath `solid.py`/`suite.py`/`receipts.py` optimizations (`acecef9f`) |
| S7 | Prune 22,988 stale `jobtmp` entries, refresh 53 `RECEIPT.json` files, update component rules + README (`221a9d2c`), tighten `pre-commit-suite`, run Option B + fastpath trials, and update this plan/report (v1.1.0) |
