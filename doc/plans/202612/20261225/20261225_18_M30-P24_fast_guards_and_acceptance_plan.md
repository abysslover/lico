# M30-P24 Plan: Faster guards, `xtask` hashing/graph, and parallel acceptance

- Status: done (2026-12-25)
- Version: 1.0.0
- Branch: `phase/M30-P24-fast-guards-and-acceptance`
- Base: `main` at `c6d821d7` (`lico 0.10.22`)
- Approved: follow-up items named by the M30-P23 report (`PR #63`, `main` at `8a1823a6`) and standing parallel speedup directive.

## Problem

After M30-P23 (`lico 0.10.22`), a warm one-line held edit in `components/core/src/core.rs` took `12.58 s` (`11.66 s` without the duplicate `stale` pre-check), and three bottlenecks remained across guards, `xtask`, and release acceptance:

1. **Redundant graph and file work in `tools/xtask`**:
   - Six tests in `tools/xtask/tests/arch_guards.rs` each re-ran `graph::analyse(&hostd/lib.rs)`, and two tests re-read `kernel_text()`.
   - `tools/xtask/src/graph.rs` allocated a `Vec<char>` on every character position checked in `starts_with`.
   - `tools/xtask/src/components.rs` hashed and decoded component files sequentially and re-read files for `surface_digest`; `solid_surface.rs` allocated per-line `Vec<char>` buffers and re-ran blank/kind passes.
2. **Repeated disk reads in `tests/test_no_hidden_characters.py`**:
   - Running `found_in(REPO)` and `middle_dots_in(REPO)` each walked and opened all ~1,802 tracked text files directly from disk instead of batching clean tracked blobs through `git cat-file --batch` and caching `REPO` within the test process.
3. **Serial clean-clone builds and default linker in acceptance**:
   - `tests/test_single_executable.py` built its two reproducibility clones sequentially under default scratch space (`199.90 s` in M30-P23).
   - `src/host/hostd/build-release.sh` did not auto-detect the toolchain's bundled `ld.lld` linker.

## Design

Three zero-overlap slices integrated onto `phase/M30-P24-fast-guards-and-acceptance`:

1. **Python guard batching and cache** (`9ee8d91c`, `tests/test_no_hidden_characters.py`):
   - In git repositories, read clean regular-file tracked blobs (`stage == "0"`, mode `100644`/`100755`) via `git ls-files -s -z` and deduplicated `git cat-file --batch`.
   - Overlay dirty/unmerged paths (`git diff-files --name-only -z` or `stage != "0"`) from disk, skipping symlinks and deleted/missing files. Fall back to filesystem walk for non-git trees.
   - Cache `tracked_text(REPO)` strictly when `root == REPO` (never caching `tmp_path` or other roots).
   - Add one-line fast paths in `found_in` and `middle_dots_in`, plus unit test `test_git_scan_catches_committed_and_unstaged_dirty_files_and_skips_deleted`.
   - Keep `tests/test_size_ratchet.py` untouched (baseline `0.05 s`).
2. **`xtask` caching, parallel hashing, and zero-alloc `graph::starts_with`** (`1bdeb69f`, `e80bb473`):
   - `tools/xtask/tests/arch_guards.rs`: share `HOST_GRAPH: OnceLock<graph::Graph>` and `KERNEL_TEXT: OnceLock<String>` across tests without weakening any assertion.
   - `tools/xtask/src/graph.rs`: replace `Vec<char>` allocation in `starts_with` with a short-circuiting char-by-char comparison, and reuse `starts_with` / `find_str` in `declared_mods`.
   - `tools/xtask/src/solid_surface.rs`: add zero-copy `decode_text_lossy`, `AnalyzedSource` (single blank/kind pass shared by `parts`, `push_test_lines`, and `surface_digest`), and char-slice helpers avoiding per-line `Vec<char>` reallocations.
   - `tools/xtask/src/components.rs`: read each file once in `compute_local`, skip UTF-8 decoding for non-solid components, and parallelize independent per-component local hashing with `std::thread::scope` (`HASH_THREADS = 4`) before deterministic dependency resolution.
   - `tools/xtask/tests/surface_receipts.rs`: add `hash_all_matches_sequential_hash_for_solid_deps_and_crlf` parity test.
3. **Parallel acceptance clones and bundled `ld.lld`** (`8ff03be4` -> `8fd1b607`):
   - `src/host/hostd/build-release.sh`: auto-detect `$sysroot/lib/rustlib/$host/bin/gcc-ld/ld.lld` and append `-C link-arg=-B$gcc_ld -C link-arg=-fuse-ld=lld` to `RUSTFLAGS` when executable (clean fallback if absent).
   - `tests/test_single_executable.py`: add `_accept_tmp_base()` resolving `LICO_ACCEPT_TMP`, then `job_tmp` from the local gate config file, then `short_base("runs")`; run both clean-clone builds concurrently with `ThreadPoolExecutor(max_workers=2)` and `CARGO_BUILD_JOBS` from `LICO_ACCEPT_JOBS` (default `"6"`), checking forbidden paths and cleaning up in `finally`.

## What is not changed

- Zero architecture guards, ratchets, component budgets (`256 MiB / 30 s`), or reproducibility checks are weakened.
- Zero hardcoded machine paths in tracked code or docs.
- `public_guard.py` is untouched.

## Steps

| Step | What |
|---|---|
| S1 | Cherry-pick `b2b369e2`, `92f7a8a5`, `ce2ff5d8`, `8ff03be4` onto `phase/M30-P24-fast-guards-and-acceptance` |
| S2 | Integrated verification: `lico-xtask`, warm `arch_guards`, `xtask check`/`stale`/`verify`, `solid list`, `drift check`, 9 Python guard/selection files |
| S3 | Run `trial_ten_seconds.sh` for `core` (full + cached), `creds`, and `core_nonheld` |
| S4 | Record this plan/report and release `lico 0.10.23` after improvement gate and pre-publication checks pass |
