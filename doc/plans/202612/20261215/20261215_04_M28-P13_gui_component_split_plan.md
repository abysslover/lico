# M28-P13 Plan: GUI Component Split (`lico-gui` into 5 Focused Components)

- Status: active
- Version: 1.0.0
- Branch: `phase/M28-P13-gui-component-split`
- Base: `phase/M28-P12-fast-gate-and-build-profile` (`4a6ce1d`, `lico 0.9.80`, snapshot `backup/pre-gui-split-0-9-80`)
- Target release: `0.9.81`

## Problem

After M28-P12 narrowed domain selection and added `[profile.gate]` + bundled `rust-lld`, `src/host/gui` remained a single `52,111`-line monolith (`951` unit tests, `21.38 s` `--lib` test wall time, `3.05 s` incremental `--no-run` + `rust-lld`). Any edit to pure GUI primitives, text-editor state, file/archive helpers, terminal view/screen logic, or transcript/folding/times models forced recompiling and re-testing the entire `lico-gui` crate.

## Deliverables

1. **Wave 2A (`9ac2053`): Extract Layer-0/Leaf GUI Components (`gui-primitives`, `gui-editor`, `gui-files`):**
   - `components/gui-primitives` (`lico-gui-primitives 0.0.1`): extract `pixels.rs` (`ui_pixels.rs`), `theme.rs`, `theme_tests.rs`, `scroll.rs`, `controls.rs`, `icons.rs`, `FONT_PX`, `BACKGROUND`, and `wide()`; zero dependency on `lico-gui` or `lico-host`.
   - `components/gui-editor` (`lico-gui-editor 0.0.1`): extract `Editor<P>` + `PictureStore` port trait, `selection.rs`, and unit tests; depends only on `lico-core` (`MAX_INPUT_TEXT`) and `serde_json`, leaving thin `App` wiring in `src/host/gui/src/gui/editor/{mod.rs,app.rs,read_only_tests.rs}`.
   - `components/gui-files` (`lico-gui-files 0.0.1`): extract `archive.rs`, `archive_tests.rs`, `dirops.rs`, `dirops_tests.rs`, and `sidebar_tabs.rs`; depends only on `lico-core`, `lico-util`, and `serde_json`.
   - Reconcile `Cargo.toml`, `src/host/gui/Cargo.toml`, `src/host/gui/src/gui/mod.rs` (`<= 800` lines), `tests/testmap.toml`, `tests/test_selection.py`, and `spec/host-gui.md`.
2. **Wave 2B: Extract Terminal & Transcript GUI Components (`gui-terminal`, `gui-transcript`):**
   - `components/gui-terminal` (`lico-gui-terminal 0.0.1`): extract all 9 files from `src/host/gui/src/gui/terminal/`, split `view.rs` (`791` lines) into `view.rs` (`688` lines) + `paint.rs` (`165` lines), introduce `TermHost` port trait with thin `App` adapter in `src/host/gui/src/gui/terminal_host.rs` (`176` lines), and keep `call_watch` self-contained (depending only on `lico-gui-primitives`, `lico-vt`, `cosmic-text`, `serde_json`).
   - `components/gui-transcript` (`lico-gui-transcript 0.0.1`): extract pure `blocks.rs`, `blocks_tests.rs`, `transcript.rs`, `transcript_look_tests.rs`, `tool_fold.rs`, `block_fold.rs`, `times.rs`, `times_tests.rs`, and `header.rs`, introduce `TranscriptHost` port trait with thin `App` adapter in `src/host/gui/src/gui/transcript_host.rs` (`194` lines) + `transcript_host_tests.rs` (`376` lines) (depending on `lico-core`, `lico-gui-primitives`, `lico-text`, `lico-util`, `cosmic-text`, `serde_json`).
3. **Integration, Version Bump (`0.9.81`), NVMe Cleanup, and Benchmarks:**
   - Bump `0.9.80 -> 0.9.81` (`src/host/{hostd,gui,lico}/Cargo.toml`, `Cargo.lock`, `tests/test_control_parity.py`, `tests/test_single_executable.py`).
   - Update `tests/testmap.toml` (map `gui_terminal_host`, `gui_transcript_host`, `gui_transcript_host_tests`; remove moved module entries), `tests/test_selection.py` (`expected` list and `lico-core` / `lico-text` dependent assertions), and `spec/host-gui.md`.
   - Clean stale unused NVMe target directories (`cargo-target/lico/{m27p01,m28p07,m28p07g,p41,engine_probe_a,engine_probe_b,p9len}` under the NVMe target mount) after verifying none are open via `fuser`/`lsof`.
   - Record all 5 component `xtask` receipts (`0` stale, `0` cycles, `0` two-way pairs), measure `lico-gui` LOC and unit test / incremental build timings, run `lico_measure.suite run --changed --receipts`, build clean `--release` binary (`~/bin/lico --version` == `0.9.81`, no `-dirty`), verify `test_size_ratchet.py` + `test_single_executable.py`, commit locally through all hooks, and tag `backup/pre-hostd-split-0-9-81` at `HEAD`.
