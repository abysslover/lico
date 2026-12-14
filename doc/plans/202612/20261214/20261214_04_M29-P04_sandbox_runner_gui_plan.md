# M29-P04 - GUI Sandbox Runner Modal, Terminal TUI Launch, and 0.9.76 Release

- Status: done (2026-12-14)
- Parent milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Target version: `0.9.76`

## Scope

1. Terminal TUI launch (`terminal/view.rs`): add `TermJob::OpenAndRun`, `App::terminal_open_and_run`, overlay/IME guards when the Sandbox Runner modal is open (`self.ui.sandbox.is_some()`).
2. GUI Sandbox Runner (`sandbox_rows.rs`, `sandbox_ui.rs`, wired into `mod.rs`, `ui.rs`, `ui_compose.rs`, `controls.rs`, `jobs.rs`, `panel.rs`, `editor/app.rs`, `menu.rs`):
   - `More -> Tools -> Sandbox Runner...` opens the centered admin modal (`sandbox_open`).
   - Profile picker, network-mode toggle (`off` / `allowlist` / `web`), job list, `New`, `Push`, `Run`, `Inspect`, `Open TUI`, `Pull`, `Clean`, `Refresh`, `Close`.
   - `SBX-05`: explicit confirmation step (`ConfirmTransfer`) showing job ID and path before any `sandbox.put` or `sandbox.pull` call is sent; `Cancel` aborts with zero host RPC.
   - `Open TUI`: requests `sandbox.tui_cmd`, closes the modal cleanly, and launches the command in a new Terminal tab.
   - Text prompt supports keyboard input, IME commit (`sandbox_put_text`), and clipboard/primary paste (`sandbox_paste`).
3. End-to-end GUI test `tests/test_sandbox_window.py` and `tests/testmap.toml` area entry, plus `menu_tests.rs` and `tests/test_menu_tree.py` updates.
4. Update `doc/manual_end_to_end.md`, `PLAN.md`, `CHANGELOG.md`, `README.md`, `M29` milestone/report docs, and bump `lico` to `0.9.76`.

## Verification

- `cargo check --workspace --offline` (0 warnings)
- `cargo test -p lico-gui --offline`
- `cargo xtask check && cargo xtask verify && cargo xtask graph` (`15` modules / `7` two-way pairs)
- `cargo xtask system`
- `tests/test_sandbox_window.py`, `tests/test_menu_tree.py`, `tests/test_local_ssh_window.py`, `tests/test_sandbox_cli.py`, `tests/test_control_parity.py`, `tests/test_single_executable.py`, `tests/test_selection.py`, `tests/test_size_ratchet.py`, `tests/test_version_rules.py`, `tests/test_no_hidden_characters.py`
- Clean release build, local install (`~/bin/lico`), and isolated live smoke verification (holding push, PR, and merge for owner G3/G4)
