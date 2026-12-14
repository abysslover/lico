# M28-P13 Report: GUI Component Split (`lico-gui` into 5 Focused Components)

- Status: done (holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_04_M28-P13_gui_component_split_plan.md](../../../plans/202612/20261215/20261215_04_M28-P13_gui_component_split_plan.md) (1.0.0)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P13-gui-component-split` (base `4a6ce1d`, Wave 2A `9ac2053`, snapshot `backup/pre-hostd-split-0-9-81`)
- Program version: `0.9.81`

## What was done

1. **Wave 2A (`9ac2053`): Extracted `lico-gui-primitives`, `lico-gui-editor`, and `lico-gui-files` (`0.0.1` each):**
   - `components/gui-primitives/` (`1,986` `.rs` LOC): moved `ui_pixels.rs` (`pixels.rs`), `theme.rs`, `theme_tests.rs`, `scroll.rs`, `controls.rs`, `icons.rs`, `FONT_PX`, `BACKGROUND`, and `wide()` out of `src/host/gui/src/gui/` with zero dependency on `lico-gui` or `lico-host`.
   - `components/gui-editor/` (`1,633` `.rs` LOC): moved `editor/mod.rs` (`lib.rs`), `editor/selection.rs`, and `editor/tests.rs` behind `PictureStore` port trait (`Editor<P>`), depending only on `lico-core` and `serde_json`, leaving thin `App` wiring in `src/host/gui/src/gui/editor/{mod.rs,app.rs,read_only_tests.rs}`.
   - `components/gui-files/` (`1,608` `.rs` LOC): moved `archive.rs`, `archive_tests.rs`, `dirops.rs`, `dirops_tests.rs`, and `sidebar_tabs.rs`, depending only on `lico-core`, `lico-util`, and `serde_json`.
2. **Wave 2B: Extracted `lico-gui-terminal` and `lico-gui-transcript` (`0.0.1` each):**
   - `components/gui-terminal/` (`2,746` `.rs` LOC): moved all 9 files out of `src/host/gui/src/gui/terminal/`, split `view.rs` (`791` lines) into `view.rs` (`688` lines) + `paint.rs` (`165` lines), added `TermHost` port trait with thin `App` adapter in `src/host/gui/src/gui/terminal_host.rs` (`176` lines), and made `call_watch` self-contained (depending only on `lico-gui-primitives`, `lico-vt`, `cosmic-text`, `serde_json`).
   - `components/gui-transcript/` (`2,726` `.rs` LOC): moved pure `blocks.rs`, `blocks_tests.rs`, `transcript.rs`, `transcript_look_tests.rs`, `tool_fold.rs`, `block_fold.rs`, `times.rs`, `times_tests.rs`, and `header.rs`, introduced `TranscriptHost` port trait with thin `App` adapter in `src/host/gui/src/gui/transcript_host.rs` (`194` lines) + `transcript_host_tests.rs` (`376` lines), depending on `lico-core`, `lico-gui-primitives`, `lico-text`, `lico-util`, `cosmic-text`, and `serde_json`.
3. **Integration, Version Bump (`0.9.80 -> 0.9.81`), Selection Map, and NVMe Cleanup:**
   - Bumped `src/host/{hostd,gui,lico}/Cargo.toml`, `Cargo.lock`, `tests/test_control_parity.py`, and `tests/test_single_executable.py` to `0.9.81`.
   - Updated `tests/testmap.toml` (`gui_terminal_host`, `gui_transcript_host`, `gui_transcript_host_tests`; removed moved GUI module keys), `tests/test_selection.py` (`expected` list and `lico-core` / `lico-text` dependents), and `spec/host-gui.md`.
   - Cleaned 7 stale NVMe target directories (`cargo-target/lico/{m27p01,m28p07,m28p07g,p41,engine_probe_a,engine_probe_b,p9len}` on the NVMe build volume) after confirming none had open processes via `fuser`/`lsof`.

## Destructive RED Checkpoints (observed prior to re-wiring)

- **`#63` (`gui-files`):** deleting the 5 files from `src/host/gui/src/gui/` produced 3 `E0583` errors (`dirops`, `archive`, `sidebar_tabs` missing at `src/host/gui/src/gui/mod.rs:30,41`) in `cargo check -p lico-gui --offline`, while standalone `cargo test -p lico-gui-files --offline` passed `45` unit + `3` contract = `48` tests (`0.49 s`).
- **`#65` (`gui-editor`):** moving `editor/{mod.rs,selection.rs,tests.rs}` produced 36 errors (`E0583` `editor` at `mod.rs:15`, `E0277` at `browser_view.rs:252:13`, `E0599` for `can_copy`/`can_cut`/`paste_allowed`/`edit_key`/`copy_selection`/`editor_json`/`on_input_reply`/`typed_key`/`ime_commit_text`), while standalone `cargo test -p lico-gui-editor --offline` passed `19` unit + `3` contract = `22` tests (`0.01 s`).
- **`#67` (`gui-primitives`):** deleting the 6 primitive files produced 72 errors and 1 warning (`E0433` `controls`/`theme`/`scroll`/`icons`, `E0425` `rect`/`blit_with`), while standalone `cargo xtask test lico-gui-primitives --record` passed `31` unit + `4` contract = `35` tests (`0.01 s`).
- **`#77` (`gui-terminal`):** deleting `src/host/gui/src/gui/terminal/` produced 40 errors (`E0583` `terminal` at `mod.rs:39`, 39 `E0599` across 15 GUI files), while standalone `cargo test -p lico-gui-terminal --offline` passed `65` unit + `2` contract = `67` tests (`0.01 s`).
- **`#79` (`gui-transcript`):** removing the pure transcript/folding/times modules produced 20 errors (5 `E0583` at `mod.rs:42-43`, 15 `E0599` across 7 files), while standalone `cargo test -p lico-gui-transcript --offline` passed `84` unit + `3` contract = `87` tests (`0.31 s`).

## Component Receipts (`cargo xtask test <crate> --record`)

| Component | Tests (unit + contract) | `wall_s` | `peak_mib` | `compile_s` | Receipt hash prefix |
|---|---|---|---|---|---|
| `lico-gui-primitives` | `35` (`31 + 4`) | `0.01 s` | `0.0 MiB` | `44.6 s` | `fd41f63196f60dfc` |
| `lico-gui-editor` | `22` (`19 + 3`) | `0.01 s` | `0.0 MiB` | `1.6 s` | `bf050180d22e9f6c` |
| `lico-gui-files` | `48` (`45 + 3`) | `0.45 s` | `12.6 MiB` | `0.9 s` | `80c75481df5d7b2b` |
| `lico-gui-terminal` | `67` (`65 + 2`) | `0.01 s` | `0.0 MiB` | `2.3 s` | `46806e06cdad7ad3` |
| `lico-gui-transcript` | `87` (`84 + 3`) | `0.30 s` | `18.4 MiB` | `1.7 s` | `a104381182c3482b` |

## Before / After Metrics and NVMe Cleanup

| Metric | Before (`0.9.80` Wave 0/1) | After (`0.9.81` Wave 2) | Delta |
|---|---|---|---|
| `src/host/gui` `.rs` LOC | `52,111` | `42,406` | `-9,705` (`-18.6%`) |
| `cargo test -p lico-gui --lib --offline` | `951` tests in `21.38 s` | `707` tests in `18.83 s` | `-244` tests / `-2.55 s` |
| 1-comment `cargo test -p lico-gui --lib --no-run` (jobs=2, `ld`) | `3.84 s` | `3.00 s` | `-21.9%` |
| 1-comment `cargo test -p lico-gui --lib --no-run` + `rust-lld` (jobs=4) | `3.05 s` | `2.48 s` | `-18.7%` |
| 1-comment `--profile gate` + `rust-lld` (jobs=4) | `1.96 s` | `1.63 s` | `-16.8%` |
| `target/release/lico` binary size | `16,542,696` bytes | `16,573,128` bytes | `+30,432` B (`+0.18%`) |

- **NVMe target cleanup:** removed `m27p01` (`1,736,618,491` B), `m28p07` (`9,907,644,265` B), `m28p07g` (`1,852,531,611` B), `p41` (`1,716,022,675` B), `engine_probe_a` (`65,762,306` B), `engine_probe_b` (`65,762,241` B), and `p9len` (`0` B) from `cargo-target/lico/` on the NVMe build volume, leaving `gate/` and `jobtmp/` untouched; NVMe free space rose from `97,169,784,832` B (`91G`) to `112,619,192,320` B (`105G`) (`+15,449,407,488` B / `14.39 GiB` reclaimed).

## Combined Integration Verification (`0.9.81`)

- `cargo check --workspace --all-targets --offline`: passed (`0` warnings, `11.85 s`).
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs`.
- `cargo xtask stale`: `0` stale components.
- `cargo xtask graph`: `147 modules, 80 nodes, 205 production edges, 112 test-only edges, 932 use sites; cycles: 0 (the biggest has 0 modules), two-way pairs in them: 0`.
- `private/venv/bin/pytest tests/test_selection.py -q`: `52 passed in 30.72s`.
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: `539 tests in 130 files on 4 worker(s): 539 passed; 2 skipped (receipt); 189.9 s; peak 944.3 MiB` (`build (release): 35.2 s (+ 15.1 s test build), its peak 1865.9 MiB`).
- `private/venv/bin/pytest tests/test_size_ratchet.py tests/test_single_executable.py -q`: `5 passed, 1 deselected` (`target/release/lico` `16,573,128` bytes, clean `lico 0.9.81`).
- Every edited/created file is `<= 800` lines (`src/host/gui/src/gui/mod.rs` `792`), `0` `U+00B7`, `0` private strings.
