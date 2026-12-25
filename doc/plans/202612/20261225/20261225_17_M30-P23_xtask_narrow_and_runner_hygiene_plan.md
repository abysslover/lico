# M30-P23 Plan: Runner hygiene and `arch_guards` selection narrowing

- Status: done (2026-12-25, local M30-P23 branch, not merged or pushed)
- Version: 1.0.0
- Branch: local M30-P23 branch (`xtask` narrowing and runner hygiene)
- Base: `main` at `514d2195` (`lico 0.10.21`)
- Approved: follow-up items named by the M30-P22 report (`PR #62`, `main` at `514d2195`).

## Problem

M30-P22 reduced a warm one-line held edit in `components/core/src/core.rs` from `155.5 s` to `17.20 s` (about `16.27 s` without the duplicate `stale` pre-check). Three concrete follow-ups remained:

1. **Full `lico-xtask` test suite on `XTASK_READS` edits**: `suite run` ran all 4 test binaries of `lico-xtask` (`6.6 s` warm in M30-P22) whenever any `.rs` file under `components/core/src/` or `src/host/` changed, even though only the 10 architecture guard tests inside `tools/xtask/tests/tools.rs` read the real repository.
2. **Inherited child stdin**: `tools/xtask/src/runner.rs` did not redirect stdin when spawning component test binaries, so `lico-terminal`'s `pty_fds()` counted an inherited PTY `fd 0` as a leaked PTY descriptor unless callers passed `</dev/null`.
3. **Component test `TMPDIR` routing and cleanup**: `xtask test` did not route component test binaries through the `job_tmp` directory configured in `private/gate.toml` or clean up per-run temporary subdirectories automatically, exposing SQLite/fsync-heavy crates (`lico-board`, `lico-pages`, `lico-archive`) to rotational-disk latency spikes.

## Soundness Audit Before Narrowing

Before changing `XTASK_READS` selection in `src/lico_measure/testmap.py`, every test in `tools/xtask/` was audited:

- `tools/xtask/tests/batched_receipts.rs` and `surface_receipts.rs` inspect synthetic workspaces only (0 real-repo reads).
- `tools/xtask/src/` contains 0 `#[test]` unit tests.
- `tools/xtask/tests/tools.rs` contained 10 real-repo architecture guard tests that DO inspect raw contents of `solid.toml`-tracked files in `components/core/src/` (including comments and function bodies):
  - `tools.rs:602-606` asserts `!contains("crate::")` on 7 kernel leaves (5 in `tests/solid.toml`).
  - `tools.rs:607-608` asserts `lines("core.rs") <= 800 && lines("session.rs") <= 800`.
  - `tools.rs:495-497` and `567-573` concatenate every `.rs` file in `components/core/src/` raw via `kernel_text()`.
  - `tools.rs:505-510` slices `core.rs` from `pub struct Shared {` to `\n}` raw.

Skipping `lico-xtask` on `solid_change` would therefore weaken coverage. Instead of dropping those checks, Option A splits the 10 architecture guard tests into their own integration test binary (`tools/xtask/tests/arch_guards.rs`) and narrows `XTASK_READS`-only edits to run `--test arch_guards` with zero coverage loss.

## Design

1. **Owed M30-P22 publication note** (`cd86b01a`):
   - Add `- Published: 2026-12-25, pull request #62, main at 514d2195` to the M30-P22 report and bump its version `1.1.0 -> 1.1.1`.
2. **Runner hygiene in `tools/xtask/src/runner.rs`** (`7e059427`):
   - Set `.stdin(Stdio::null())` when spawning component test binaries in `measured_with`.
   - Resolve base temp directory in precedence order: `LICO_JOB_TMP` (if set and non-empty), `job_tmp` from `<root>/private/gate.toml` (no hardcoded paths in tracked code), inherited `TMPDIR`, then `std::env::temp_dir()`.
   - Allocate a short unique per-run subdirectory (`lx-<pid_hex>-<seq_hex>`), pass it via `.env("TMPDIR", ...)`, and remove it via a `Drop` guard on normal return, error, or panic (with Unix read-only chmod fallback that does not follow symlinks).
   - Add 4 tests in `tools/xtask/tests/runner_hygiene.rs` covering stdin EOF, precedence, unique short subdirs, and cleanup on success, failure, spawn error, and panic unwind.
3. **`arch_guards` split and `xtask_arch` narrowing** (`594d6087`):
   - Move the 10 real-repo architecture guard tests (plus `BIGGEST_CYCLE`, `TWO_WAY_PAIRS`, and `kernel_text()`) verbatim from `tools/xtask/tests/tools.rs` to `tools/xtask/tests/arch_guards.rs`. Leave only synthetic/unit tests in `tools.rs`.
   - Add `Selection.xtask_full: bool = False` in `src/lico_measure/testmap.py` (keeping `Selection.xtask` semantics intact for existing tests). Set `xtask_full = True` on `everything()`, `tools/xtask/`, and full `Cargo.toml`/`Cargo.lock` fallbacks.
   - Add `arch_only` keyword to `xtask_job()` and `_xtask_arch_inputs_hash(files)` in `src/lico_measure/suite.py` (excludes `RECEIPT.json`). Cache `arch_guards` under receipt name `"xtask_arch"`.
   - Update `tests/test_selection.py` and add unit assertions in `tests/test_selection_manifests.py`.

## What is not changed

- No architecture guard, line limit, component budget (256 MiB / 30 s), or ratchet is weakened.
- `lico` package version stays `0.10.21` on this local unmerged branch.
- `public_guard.py` is untouched.
- No remote push, PR, or merge to `main`.

## Steps

| Step | What |
|---|---|
| S1 | Record M30-P22 publication (`PR #62`, `main` at `514d2195`) (`cd86b01a`) |
| S2 | Close child stdin and manage per-run `TMPDIR` in `tools/xtask/src/runner.rs` + tests (`7e059427`) |
| S3 | Soundness audit, split `arch_guards.rs`, narrow `XTASK_READS` selection and `xtask_arch` receipt + tests (`594d6087`) |
| S4 | Integrated verification, `lico-terminal`/`lico-board` hygiene check, `trial_ten_seconds.sh` trials, and this plan/report |
