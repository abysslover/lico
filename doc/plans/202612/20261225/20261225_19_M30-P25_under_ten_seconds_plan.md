# M30-P25 Plan: Under-ten-second held edits across `solid`, guards, and `suite`

- Status: done (2026-12-25)
- Version: 1.0.0
- Branch: `phase/M30-P25-under-ten-seconds`
- Base: `main` at `bec1a787` (`lico 0.10.23`)
- Approved: follow-up target named by the M30-P24 report (`PR #64`, `main` at `81d458b8`) and standing parallel speedup directive.

## Problem

After M30-P24 (`lico 0.10.23`), a warm one-line held edit in `components/core/src/core.rs` took `12.44 s` full (`12.18 s` without duplicate `stale`) and `11.31 s` receipt-warm (`11.01 s` without duplicate `stale`), and `creds.rs` took `12.70 s` (`12.32 s` without duplicate `stale`). The remaining bottlenecks were split across three zero-overlap areas:

1. **`solid` mirroring, lexing, and component gate builds** (`src/lico_measure/solid.py`, `tools/xtask/src/runner.rs`):
   - `solid._mirror` recopied and re-hashed files on every measurement instead of doing incremental, content-addressed updates.
   - `lico-core` compiled at default optimization during gate tests inside `solid._cargo_test` and `xtask` `compile_args`, adding unnecessary compile latency (while `Cargo.toml` should remain unchanged so the shipped `lico` binary keeps its startup speed).
   - `rustc -vV` host-triple queries ran repeatedly, `blanked()` scanned char-by-char instead of using regex masking, `parts()` / `values()` ran separate blanking passes, and `_test_lines()` ran `parts()` even when `"test"` was absent.
2. **Python guard scanning** (`tests/test_no_hidden_characters.py`, `tests/test_tab_press_rule.py`):
   - `test_tab_press_rule.py` read Rust source files from disk individually rather than batching clean tracked blobs through `git cat-file --batch` with a dirty/untracked overlay and caching the `REPO` loader.
   - `test_no_hidden_characters.py` walked line-by-line for every non-ASCII file instead of jumping straight to suspect characters via regex, and rebuilt `Path` keys while sorting.
3. **Selection graph and `suite` pre-job hashing** (`src/lico_measure/pygraph.py`, `src/lico_measure/testmap.py`, `src/lico_measure/suite.py`):
   - `pygraph.python_graph()` re-parsed unchanged Python files on every process invocation instead of maintaining a disk cache.
   - `testmap.select()` eagerly ran the full Rust workspace scan even on paths that did not need it.
   - `suite.py` re-hashed files inside `_xtask_inputs_hash()` and `_xtask_arch_inputs_hash()` instead of reusing the `hashes` map already computed for the run.

## Design

Three zero-overlap slices integrated onto `phase/M30-P25-under-ten-seconds`:

1. **Guard git-batching and fast paths** (`571d68e3`, `tests/test_no_hidden_characters.py`, `tests/test_tab_press_rule.py`):
   - `test_tab_press_rule.py`: add `_git_rs_sources(root)` using `git ls-files -s -z`, `git diff-files --name-only -z`, `git ls-files --others --exclude-standard -z`, and deduplicated `git cat-file --batch`, overlaying dirty/untracked files from disk and caching the `REPO` snapshot within the test process.
   - `test_no_hidden_characters.py`: sort tracked entries by `item[0].split("/")` without constructing `Path` objects, add `SUSPECT = re.compile(r"[^\x20-\x7e\t\r\n\uac00-\ud7a3]")` fast-path scanning in `found_in()` with incremental newline counting, and add `test_suspect_fast_path_skips_only_allowed_ascii_and_hangul_syllables`.
2. **`solid` incremental mirroring, single-pass lexing, and `opt-level=0` gate override** (`103a85f7`, `src/lico_measure/solid.py`, `tests/test_selection_solid.py`, `tools/xtask/src/runner.rs`, `tools/xtask/tests/runner_hygiene.rs`):
   - Make `solid._mirror` content-addressed and incremental using `receipts.git_index_digests` (SHA-256 fallback for dirty/untracked files), atomic sibling `<tree>.mirror.json` state, a shared byte cache, and parallel `_together` execution across trees.
   - Pass `--config profile.gate.package.lico-core.opt-level=0` in `solid._cargo_test` and `xtask` `runner::compile_args` only when `[profile.gate]` is present (leaving `Cargo.toml` untouched so shipped `lico` startup speed is unchanged).
   - Cache `rustc -vV` host triple across `_caged_env` and `_gcc_ld_dir`, switch `blanked()` masking to regex `NON_NL`, add single-pass `blanked(both=True)` for `parts()` / `values()`, and skip `parts()` in `_test_lines()` when `"test"` is absent.
   - Add unit and mutation tests for incremental mirroring/drift repair, helper caching/single-pass lexing, and `xtask` `compile_args` gate override.
3. **Lazy Rust scan, `pygraph` disk cache, and `suite` hash reuse** (`e25be7be`, `src/lico_measure/pygraph.py`, `src/lico_measure/testmap.py`, `src/lico_measure/suite.py`, `tests/test_receipt_at_once.py`, `tests/test_selection_manifests.py`):
   - `pygraph.py`: persist parsed per-file import edges in `private/receipts/pygraph_cache.json` (`CACHE_FORMAT = 1`) and reuse cached entries when unchanged.
   - `testmap.py`: make `_rust_scan` lazy inside `select()`, passing precomputed `packages` so callers pay only for scans they use.
   - `suite.py`: pass the already-computed `hashes` dict into `_xtask_inputs_hash()` and `_xtask_arch_inputs_hash()` to eliminate duplicate hashing.
   - Add regression tests in `tests/test_receipt_at_once.py` and `tests/test_selection_manifests.py`.

## What is not changed

- Zero architecture guards, ratchets, component budgets (`256 MiB / 30 s`), or reproducibility checks are weakened.
- `Cargo.toml` profiles are untouched so the release `lico` binary keeps its optimization and startup speed.
- Zero hardcoded machine paths in tracked code or docs.
- `public_guard.py` is untouched.

## Steps

| Step | What |
|---|---|
| S1 | Cherry-pick `33e65782` (`571d68e3`), `bb7c22ce` (`103a85f7`), and `6c00b5c6` (`e25be7be`) onto `phase/M30-P25-under-ten-seconds` and rebuild/stamp `debug/xtask` with `lld` |
| S2 | Integrated verification: `lico-xtask`, `xtask check`/`verify`, `solid list`, `xtask test lico-core`/`lico-cli`, 8 Python guard/selection files |
| S3 | Run `trial_ten_seconds.sh` for `core` (cold mirror, warm all-5, receipt-warm), `creds` (cold mirror, warm), `core_nonheld`, and standalone timings |
| S4 | Record this plan/report and publish `lico 0.10.24` after acceptance and leak scans pass |
