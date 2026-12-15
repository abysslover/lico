# M29-P10 Report: Default Expanded Chat-Only, Fold Answers Toolbar Toggle, and Hidden Waiting Note

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_09_M29-P10_fold_answers_toolbar_and_waiting_note_plan.md](../../../plans/202612/20261215/20261215_09_M29-P10_fold_answers_toolbar_and_waiting_note_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P10-fold-answers-toolbar-and-waiting-note`
- Base: `phase/M29-P09-local-llm-cwd-grounding` (`443506f3`, `lico 0.9.85`)
- Program version: `0.9.86`

## Root-Cause Diagnosis

1. **`[waiting for the person]` leak:** `components/local/src/lib.rs` writes `[waiting for the person]` to the session log on `TurnEnd::Waiting` when pausing for tool confirmation, matching `[turn completed]`'s lifecycle role. `lico_gui_transcript::transcript::classify` omitted `"waiting for the person"` from the `LineKind::ControlEvent` match arm, so normal and `detail` transcript views rendered `[waiting for the person]` as an Agent reply line alongside `[tool <name>] waiting for the person`.
2. **Transcript view defaults and toolbar discoverability:** `fold_answers` defaulted to `true` (`start_open: false`) and was only exposed inside `More > Settings > Start answers folded`. Per owner direction, default chat mode must start all expanded in simple chat mode (`fold_answers: false`, `chat_verbosity: "chat"`), with a toolbar toggle directly beside `chat_verbosity`.

## What Was Done

1. **`lico-host-fs 0.0.3` (`components/host-fs/`):**
   - `src/host_settings/mod.rs`: flipped `fold_answers_enabled` default to `false` (omitted from `settings.json` and `status` when `false`, persisted as `true` when toggled on, and removed when cleared back to `false`).
   - Updated `Cargo.toml`, `SPEC.md`, and `src/host_settings/theme_tests.rs`.
2. **`lico-gui-primitives 0.0.3` (`components/gui-primitives/`):**
   - `src/icons.rs`: added `Icon::Fold` (`"fold"`) and `Icon::Unfold` (`"unfold"`) with `draw_fold_toggle`, growing `Icon::ALL` from `29` to `31`.
   - Updated `Cargo.toml`, `SPEC.md`, `src/icons_tests.rs`, and `tests/contract.rs`.
3. **`lico-gui-transcript 0.0.4` (`components/gui-transcript/`):**
   - `src/transcript.rs`: classified `"waiting for the person"` as `LineKind::ControlEvent` so normal chat transcripts hide the internal turn-waiting marker while `.seg` logs, `show_events = true`, and `detail`-mode `[tool ...] waiting for the person` cards keep their behavior.
   - `src/block_fold.rs`: defaulted `State::start_open` to `true` (`impl Default`).
   - Updated `Cargo.toml`, `SPEC.md`, `src/transcript_tests.rs`, `src/block_fold_tests.rs`, and `tests/contract.rs`.
4. **`lico-gui` and host/harness updates (`0.9.86`):**
   - `src/host/gui/src/gui/toolbar.rs`: added right-edge `fold_answers` button (`Cmd::ToggleFoldAnswers`) directly left of `chat_verbosity` (`fold_answers`, `chat_verbosity`, `theme`), showing `Icon::Unfold` (`active = false`) when expanded and `Icon::Fold` (`active = true`) when folded, and preserved open panels on toolbar click.
   - `src/host/gui/src/gui/attn.rs` and `src/host/gui/src/gui/scroll_oracle.rs`: aligned `sync_settings` and initial `block_fold` state to `fold_answers: false` (`start_open = true`).
   - Updated `src/host/gui/src/gui/{ui_tests,toprows_tests,transcript_host_tests}.rs`, `src/lico_protocol/v1.py`, `src/lico_measure/captures.py`, and Python GUI/parity/version tests (`tests/test_block_select.py`, `tests/test_first_view.py`, `tests/test_toolbar_icons_and_bottom_rows.py`, `tests/test_icon_toolbar_wizard.py`, `tests/test_bots_tab_window.py`, `tests/test_theme.py`, `tests/test_toolbar_and_nav.py`, `tests/test_session_comms_and_ux_fixes.py`, `tests/test_workspace_files.py`, `tests/test_directory_pagination.py`, `tests/test_single_executable.py`, `tests/test_control_parity.py`).
   - Bumped workspace host packages to `0.9.86` (`Cargo.lock`, `CHANGELOG.md`, `PLAN.md`, M29 milestone).

## Verification

- `cargo check --workspace --offline`: exited `0` with `0` warnings.
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: exited `0` (empty).
- `cargo xtask graph`: `87` modules, `47` nodes, `101` production edges, `75` test-only edges, `452` use sites, `cycles: 0`, `two-way pairs: 0`.
- Recorded and verified all affected component receipts (`cargo xtask test <pkg> --record`):
  - `lico-gui-primitives 0.0.3`: `37` passed, `0` failed (`0.01 s`)
  - `lico-gui-terminal 0.0.1`: `67` passed, `0` failed (`0.01 s`)
  - `lico-host-fs 0.0.3`: `57` passed, `0` failed (`2.75 s`, peak `13.6 MiB`)
  - `lico-gui-transcript 0.0.4`: `91` passed, `0` failed (`0.36 s`, peak `18.2 MiB`)
  - `lico-calls`: `132` passed, `0` failed (`1.37 s`, peak `9.2 MiB`)
  - `lico-chats`: `68` passed, `0` failed (`1.64 s`, peak `81.7 MiB`)
  - `lico-cli`: `36` passed, `0` failed (`0.10 s`, peak `4.1 MiB`)
  - `lico-screen`: `49` passed, `0` failed (`21.97 s`, peak `179.2 MiB`)
  - `lico-screen-tools`: `49` passed, `0` failed (`3.01 s`, peak `8.6 MiB`)
- `cargo test -p lico-host --lib --offline -- ipc`: `143` passed, `0` failed (`2.31 s`).
- `cargo test -p lico-gui --lib --offline`: `710` passed, `0` failed (`28.57 s`).
- Release build `cargo build --release --locked --offline -p lico -p lico-host --bins`: `16,813,824` bytes (`lico 0.9.86`).
- Affected Python suite across `17` test files (`test_block_select`, `test_first_view`, `test_toolbar_icons_and_bottom_rows`, `test_icon_toolbar_wizard`, `test_bots_tab_window`, `test_theme`, `test_toolbar_and_nav`, `test_session_comms_and_ux_fixes`, `test_workspace_files`, `test_directory_pagination`, `test_collapsible_tools_and_create_tab`, `test_peer_reply_copy_and_dir_nav`, `test_agent_tools`, `test_menu_tree`, `test_control_parity`, `test_single_executable`, `test_size_ratchet`): `58` passed, `0` failed, `1` deselected (`101.81 s`).
- Every modified `.rs` file is `<= 800` lines (largest touched `.rs` file: `src/host/gui/src/gui/scroll_oracle.rs` at `757` lines).
