# M29-P11 Plan: Build, Link, Test Selection, and Runtime Resource Optimization

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P11-build-test-speed-and-resources`
- Base: `phase/M29-P10-fold-answers-toolbar-and-waiting-note` (`8b4bd445`, `lico 0.9.86`)
- Target release: `0.9.87`

## Problem

1. **`RELEASE_SENSITIVE_TESTS` and ununified target/profile paths (`suite.py`, `xtask`, `hostd/build.rs`):** `test_first_view.py` and `test_single_executable.py` forced `--release` builds on ordinary GUI/version-bump runs; `host_hostd`, `host_hostd_test`, and `xtask` used separate target directories and missed `[profile.gate]` + `rust-lld` sharing; `hostd/build.rs` watched the entire `components/` tree so `RECEIPT.json` and `SPEC.md` edits triggered 41.9 s rebuilds.
2. **Test-selection hub fan-out (`testmap.py`, `receipts.py`):** 169 of 209 `tests/test_*.py` files cross-imported other `test_*.py` hubs; comment-only `.py` edits invalidated 186+ importers; `#[cfg(test)]` Rust files, `_oracle` modules, and component `*_tests.rs`/`*.md` files fanned into production cargo filters and Python integration areas; `testmap.select` re-scanned all `.py` and `.rs` files repeatedly per call (`188.9 s` in `test_selection.py`).
3. **Rust/Xvfb/Python runtime bottlenecks:** `lico-gui` unit tests reloaded system `FontSystem` databases repeatedly behind `FONT_SYSTEMS: Gate(1)` and waited on `STALL = 5 s` in `clip_tests.rs`; `lico-screen` tests ran bit-by-bit `slow_crc` / unchunked `slow_adler` at `opt-level = 0` and redundant PNG verifications; Python GUI tests launched a fresh `Xvfb` per `ProductWindow` and forked `import -window root`; `p02.py`, `test_stale_host.py`, and top-11 slowest Python tests held multi-second fixed `time.sleep(...)` waits and pure-Python 121 MB FNV-1a loops.

## Deliverables

1. **Build & Target Unification (`suite.py`, `hostd/build.rs`, `screen_tools_host_tests.rs`, `tools/xtask`, `test_build_commit.py`, `test_receipt_at_once.py`):**
   - Trim `RELEASE_SENSITIVE_TESTS` to `tests/test_host_core.py`, unify `CARGO_TARGET_DIR` (`host_hostd`) + `rust-lld` `RUSTFLAGS` + `--profile gate` across `suite.py` and `xtask`, split cargo unit test jobs (`cargo_host`, `cargo_gui`) with `TEST_THREADS = "6"`, merge `ensure_build`, and scope `hostd/build.rs` `rerun-if-changed` to `Cargo.toml` and `src/` only.
2. **Test-Selection & Receipt Graph Narrowing (`testmap.py`, `receipts.py`, `testmap.toml`, `snap.py`, `tests/*_helpers.py`, `test_selection.py`):**
   - Extract shared helpers to non-`test_*` modules (`adapter_helpers.py`, `account_helpers.py`, `gui_helpers.py`, `http_helpers.py`, `domain_helpers.py`, `snap.py`), add AST-normalized receipts (`ast_digest` / `_py_ast_unchanged`), split `#[cfg(test)]` Rust modules and inline test blocks from production dependency edges, scope component `*_tests.rs` / `tests/` / `*.md` and module-level `component_users`, and add `scan_index` for `test_selection.py`.
3. **Rust, `lico-screen`, Xvfb, and Python Speedups (`0.9.87`, `lico-png 1.0.1`, `lico-screen 0.0.2`):**
   - Cache/pool `FontSystem` in `lico-gui` `#[cfg(test)]` (`fonts.rs`, `scroll_oracle.rs`) and parameterize test stall duration (`clip.rs`, `clip_tests.rs`).
   - Speed up `components/png/src/testing.rs` (`CRC_TABLE`, `5552`-byte `slow_adler`, row-sliced unfilter) and `components/screen/src/capture/tests_x.rs` while keeping `lico-screen` inside its `256 MiB, 30 s` budget.
   - Pool worker-local `Xvfb` (`rig.py`, `captures.py`), replace `import -window root` with `PixelReader.root_gray()` (`xpixel.py`), replace fixed sleeps and slow `fnv` loops (`p02.py`, `test_stale_host.py`, slowest Python tests), benchmark `--workers` `4` vs `5` vs `6` to set the highest safe default `< 1400 MiB` (`peak_rss_mib <= 1536` in `tests/budget.toml` unchanged), bump version to `0.9.87`, record `xtask` receipts, verify clean `--changed --receipts`, and rebuild clean release binaries.
