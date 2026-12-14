# M29-P08 Report: Expandable Local LLM Tool Arguments/Results and Chat Verbosity Toggle

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_07_M29-P08_local_llm_tool_details_fold_plan.md](../../../plans/202612/20261215/20261215_07_M29-P08_local_llm_tool_details_fold_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P08-local-llm-tool-details-fold`
- Base: `phase/M29-P07-local-llm-tool-transcript-fix` (`b62f790`, `lico 0.9.83`)
- Program version: `0.9.84`

## What was done

1. **Tool arguments and bounded results in `lico-toolloop 0.1.1` and `lico-local 0.0.5`:**
   - `components/toolloop/src/lib.rs`: added `arguments: serde_json::Value` and `result: String` (clipped to `limits.max_result_bytes`) to `Out::Tool` while preserving the exact top-level public API surface and limits (`components/toolloop/tests/contract.rs`).
   - `components/local/src/lib.rs`: added `tool_action_tag`, `clip_detail`, and `emit_tool_details` (`MAX_TOOL_DETAIL_BYTES = 2048`, `MAX_TOOL_RESULT_LINES = 20`) to emit optional `(<action>)` headers (`[tool <name>] <outcome> (<action>)`), `> args: ...`, and bounded `> result: ...` / `> ...` lines after flushing any pending streamed line.
   - Updated `components/local/tests/contract.rs`, `Cargo.toml`, and `SPEC.md` (`I12`).

2. **Transcript classification and `"chat"` vs `"detail"` filtering (`lico-gui-transcript 0.0.3`):**
   - `components/gui-transcript/src/transcript.rs`: updated `is_named_tool_refused` to accept `refused (<action>)` and added `filter_chat_only` keeping non-`ROLE_BOX` conversation entries (human prompts, assistant replies, peer replies, and non-tool notes).
   - Updated `components/gui-transcript/src/transcript_tests.rs`, `Cargo.toml`, and `SPEC.md`.

3. **Toolbar toggle icon and persisted `chat_verbosity` setting (`lico-gui-primitives 0.0.2`, `lico-host-fs 0.0.2`, `hostd`, `gui`):**
   - `components/gui-primitives/src/icons.rs`: split inline unit tests out to `icons_tests.rs` and added `Icon::ChatOnly` (`chat_only`) and `Icon::ChatDetail` (`chat_detail`), bumping `Icon::ALL` from `27` to `29` (`components/gui-primitives/tests/contract.rs`).
   - `components/host-fs/src/host_settings/mod.rs` and `src/host/hostd/src/ipc.rs`: added persisted `chat_verbosity` setting (`"chat"` default omitted on disk when `"chat"`, or `"detail"`) with strict `settings.set` validation and tests.
   - `src/host/gui/src/gui/`: wired `chat_verbosity` toggle button directly to the left of `Theme` (`toolbar.rs`), View/`More > Show` entry (`menu.rs`), live transcript toggling (`transcript_host.rs`), `sync_settings` (`attn.rs`), and `ui_dump()["settings"]` (`ui.rs`); updated `toolbar.rs` `icon_fit` budget (`edge - tx`) and right-edge multi-button stop calculation so Files panel at `14px` retains both right-edge icons with `accounts >= 34.0` px while `20px` drops them together before any Files button.

4. **Workspace version bump (`0.9.84`) and tests:**
   - Bumped `src/host/{lico,hostd,gui}/Cargo.toml`, `Cargo.lock`, `tests/test_single_executable.py`, `tests/test_control_parity.py`, `CHANGELOG.md`, `PLAN.md`, and aligned toolbar/menu/settings/verbosity assertions across GUI Rust tests and Python window tests.

## Verification

- `cargo check --workspace --offline`: exited `0` with `0` warnings.
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: exited `0` (empty).
- `cargo xtask graph`: `87` modules, `47` nodes, `100` production edges, `73` test-only edges, `cycles: 0`, `two-way pairs: 0`.
- Re-recorded component receipts (`11` total): `lico-gui-primitives 0.0.2` (`36` passed), `lico-host-fs 0.0.2` (`56` passed), `lico-toolloop 0.1.1` (`24` passed), `lico-local 0.0.5` (`22` passed), `lico-gui-transcript 0.0.3` (`90` passed), `lico-gui-terminal` (`67` passed), `lico-screen` (`49` passed), `lico-screen-tools` (`49` passed), `lico-chats` (`68` passed), `lico-cli` (`36` passed), and `lico-calls` (`132` passed).
- `cargo test -p lico-host --lib --offline -- local ipc`: `158` passed, `0` failed, `4` ignored (`1.98 s`).
- `cargo test -p lico-gui --lib --offline`: `708` passed, `0` failed (`0` warnings).
- `private/venv/bin/python -m pytest tests/test_agent_tools.py tests/test_menu_tree.py tests/test_workspace_files.py`: `21` passed (`18.95 s`), preceded by `750` passed in `suite run --changed --receipts`, followed by `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: `33` passed in `7` files (`182` skipped via receipts, `0` failed, `8.3 s`).
- Every modified/created `.rs` file is `<= 800` lines (largest touched `.rs` file: `src/host/gui/src/gui/scroll_oracle.rs` at `757` lines).
