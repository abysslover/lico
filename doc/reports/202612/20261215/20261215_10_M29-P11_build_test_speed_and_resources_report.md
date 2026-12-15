# M29-P11 Report: Build, Link, Test Selection, and Runtime Resource Optimization

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_10_M29-P11_build_test_speed_and_resources_plan.md](../../../plans/202612/20261215/20261215_10_M29-P11_build_test_speed_and_resources_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P11-build-test-speed-and-resources`
- Base: `phase/M29-P10-fold-answers-toolbar-and-waiting-note` (`8b4bd445`, `lico 0.9.86`)
- Program version: `0.9.87`

## Root-Cause Diagnosis

1. **Daily/pre-commit builds forced `--release` and duplicated target directories:** `RELEASE_SENSITIVE_TESTS` (`suite.py`) included `tests/test_first_view.py` and `tests/test_single_executable.py`, forcing `--release` builds on nearly every GUI/version commit; `host_hostd`, `host_hostd_test`, and `xtask` compiled into separate target directories without sharing `--profile gate` and bundled `rust-lld`; `src/host/hostd/build.rs` watched the entire `components/` directory so `RECEIPT.json` and `SPEC.md` edits triggered `41.91 s` rebuilds.
2. **Test-selection hub fan-out:** `169` of `209` `tests/test_*.py` files cross-imported other `test_*.py` hubs; comment/formatting-only `.py` edits invalidated `186`+ importers; `#[cfg(test)]` Rust files, `_oracle` modules, and component `*_tests.rs` / `*.md` files fanned into production cargo filters and Python integration areas; `testmap.select` re-scanned all `.py` and `.rs` files per call (`188.9 s` in `tests/test_selection.py`).
3. **Runtime bottlenecks:** `lico-gui` unit tests reloaded system `FontSystem` databases behind `FONT_SYSTEMS: Gate(1)` and waited `5 s` in `clip_tests.rs`; `lico-screen` (`21.97 s`) ran unchunked bit-by-bit PNG checks; Python GUI tests spawned fresh `Xvfb` servers per `ProductWindow` and forked `import -window root`; `p02.py`, `test_stale_host.py`, and top slowest Python tests held fixed sleeps and a pure-Python byte-by-byte FNV-1a loop (`13.66 s` per `121.6 MB` `gate/lico` hash).

## What Was Done

1. **Build & Target Unification (`suite.py`, `hostd/build.rs`, `screen_tools_host_tests.rs`, `tools/xtask`):**
   - Narrowed `RELEASE_SENSITIVE_TESTS` to `tests/test_host_core.py` (preserving `release` for `--full`, `acceptance`, and `test_host_core.py`, while ordinary runs use `gate`).
   - Unified `CARGO_TARGET_DIR` to `host_hostd` with matching bundled `rust-lld` `RUSTFLAGS` across `ensure_build`, `ensure_cargo_test_build`, `cargo_job`, and `xtask`; passed `--profile gate` in `xtask` (`runner.rs`) and `cargo_job`; split unit test runs into `cargo_host` (`lico-host`) and `cargo_gui` (`lico-gui`) with `TEST_THREADS = "6"`.
   - Merged `ensure_build` into a single `cargo build ... -p lico -p lico-host -p lico-fake-engine --bins`, filtered `source_hash()` and `hostd/build.rs` `rerun-if-changed` to Rust/Cargo/license/notice inputs (ignoring `RECEIPT.json`, `*.md`, and `components/*/tests/`), and updated `tests/test_build_commit.py` and `tests/test_receipt_at_once.py`.
2. **Test-Selection & Receipt Graph Narrowing (`testmap.py`, `receipts.py`, `testmap.toml`, `snap.py`, `tests/*_helpers.py`):**
   - Extracted shared helpers out of `16` `test_*.py` hubs into `tests/adapter_helpers.py`, `tests/account_helpers.py`, `tests/gui_helpers.py`, `tests/http_helpers.py`, `tests/domain_helpers.py`, and `src/lico_measure/snap.py`.
   - Added AST-normalized Python digests (`receipts.ast_digest` / `_py_ast_unchanged`), separated `#[cfg(test)]` Rust files (`cfg_test_files`, `_strip_inline_cfg_tests`) from production dependency graphs, scoped component `*_tests.rs` / `tests/` / `*.md` and submodule-level `component_users` (`_component_submods`), and added `scan_index` in `testmap.py` (`test_selection.py` `188.9 -> 48.8 s`, `0` budget violations).
3. **Rust, `lico-screen`, Xvfb, and Python Speedups (`0.9.87`, `lico-png 1.0.1`, `lico-screen 0.0.2`):**
   - Cached/pooled `FontSystem` in `lico-gui` `#[cfg(test)]` (`fonts.rs`, `scroll_oracle.rs`) and parameterized test stall waits (`clip.rs`, `clip_tests.rs`).
   - Optimized `components/png/src/testing.rs` (`CRC_TABLE`, `5552`-byte `slow_adler`, row-sliced unfiltering) and `components/screen/src/capture/tests_x.rs`.
   - Pooled worker-local `Xvfb("1200x800x24")` (`rig.py`, `captures.py`, preserving monkeypatched `captures.Xvfb`), replaced `import -window root` with `PixelReader.root_gray()` (`xpixel.py`), replaced fixed sleeps in `p02.py` (`gui_kill`, `view_switch`) and slowest Python tests (`test_pinned_bot.py`, `test_bot_slash.py`, `test_decision_cards.py`, `test_bot_move.py`, `test_browser_tab.py`, `test_stamps.py`, `test_stamps_window.py`, `test_host_replacement.py`, `test_directories_menu.py`, `test_terminal_tab.py`, `test_activity.py`, `test_workspace_files.py`), accelerated `fnv()` via `cc`/`ctypes` + `_KNOWN_FNV` (`test_stale_host.py`), and raised `suite.py` `--workers` default from `4` to `5`.

## Measured Before vs After

| Metric | Before | After | Notes |
|---|---|---|---|
| `v1.py` comment-only edit fan-out | `190 / 209` Python tests | `4 / 209` (guards only) | AST-normalized digest / diff |
| `test_first_view.py` / `test_codex_adapter.py` edit | `128 / 209` / `173 / 209` | `5 / 209` / `5 / 209` | Extracted non-`test_*` helpers |
| `gui/scroll_oracle.rs` (`#[cfg(test)]`) edit | `96` py / `30` cargo | `4` guards / `30` cargo | Separated `#[cfg(test)]` modules |
| `host_settings/theme_tests.rs` edit | `94` py / `20` cargo / `4` comp | `4` guards / `0` cargo / `1` comp | Component test scoping |
| `host_settings/mod.rs` edit | `94` py / `20` cargo / `4` comp | `61` py / `<= 10` cargo / `4` comp | Submodule consumer scoping |
| `cargo test -p lico-gui --lib` (`710` tests) | `42.90 s` | `18.09 s` | `FontSystem` pool + `clip` stall (`-57.8%`) |
| `cargo xtask test lico-screen` (`49` tests) | `21.97 s` (`179.2 MiB`) | `17.99 s` (`215.3 MiB`) | Within `256 MiB, 30 s` budget (`compile 2.3 s`) |
| `cargo xtask test lico-png` (`25` tests) | — | `4.95 s` (`105.2 MiB`) | `CRC_TABLE` + `5552`-byte `slow_adler` (`compile 0.7 s`) |
| `tests/test_selection.py` (`55` tests) | `188.91 s` (`5..7` over budget) | `48.8 s` (`0` over budget) | `scan_index` in `testmap.py` (`3.9x`) |
| `tests/test_host_replacement.py` (`18` tests) | `141.4 s` (`3` over budget) | `47.2 s` (`0` over budget) | `cc`/`ctypes` FNV-1a + `older_build` cache (`3.0x`) |
| `tests/test_pinned_bot.py` (`7` tests) | `39.0 s` | `16.9 s` | `retry_ms=2500`, `LICO_MEMORY_EVERY_MS=250` (`2.3x`) |
| `tests/test_bot_slash.py` (`3` tests) | `27.7 s` | `15.7 s` | `spacing_ms=3000`, `patience_ms=2000/2200` (`1.8x`) |
| `tests/test_client_integration.py` (`2` tests) | `19.5 s` | `7.6 s` | Event-driven `p02.py` polling (`2.6x`) |
| `tests/test_browser_tab.py` / `test_decision_cards.py` / `test_bot_move.py` / `test_stamps_window.py` / `test_directories_menu.py` | `60.8 / 18.4 / 14.7 / 14.4 / 46.0 s` | `53.2 / 14.0 / 12.1 / 10.6 / 41.9 s` | Pooled `Xvfb`, `root_gray()`, event waits |
| `24`-file heavy batch (`205` tests): `--workers 4` | `145.6 s`, `874.8 MiB` | — | Baseline worker count |
| `24`-file heavy batch (`205` tests): `--workers 5` (chosen default) | — | `113.1 s`, `1011.0 MiB` | `-32.5 s` vs `w=4`; `389 MiB` below `1400 MiB` |
| `24`-file heavy batch (`205` tests): `--workers 6` | — | `77.8 s`, `1381.2 MiB` | Too close to `1400 MiB` when `cargo` runs concurrently |
| `cargo test -p lico-gui --lib` (`FontSystem` pool capped, `TEST_THREADS=4`) | `42.90 s` / `1,173 MiB` | `53.59 s` / `275.8 MiB` | `4.2x` RSS cut keeps suite peak at `1135.0 MiB` |
| Full `--changed --receipts` (`202` files, `5` workers, incl. `release` build) | `252.0 s` + `106.6 s` build | `36.7 s` + `8.8 s` build; `284.0 s`, `1135.0 MiB` peak | `979` passed + `test_llm_discover_speed.py` (`2.8 s`, `210` skipped), `0` over budget |

## Verification

- `cargo check --offline --workspace`: `0` warnings.
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask test <pkg> --record`: recorded and verified all `12` affected components (`lico-browser`, `lico-browser-view`, `lico-calls`, `lico-chats`, `lico-cli`, `lico-frame`, `lico-host-fs`, `lico-pages`, `lico-png`, `lico-sandbox`, `lico-screen`, `lico-screen-tools`).
- `cargo xtask verify` & `cargo xtask stale`: `every receipt matches its inputs`, empty stale list.
- Guard tests (`test_version_rules.py`, `test_no_hidden_characters.py`, `test_size_ratchet.py`, `test_tab_press_rule.py`): `12` passed in `41.96 s`.
- `suite.py run --changed --receipts`: `979` passed + `5` component receipts skipped + `cargo xtask verify` in `284.0 s` (`peak 1135.0 MiB <= 1536 MiB`, `0` over budget; `build (release) 36.7 s + 8.8 s`), followed by `test_llm_discover_speed.py` (`2` passed in `2.8 s`, `210 skipped (receipt)`, exit `0`).
