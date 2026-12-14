# M29-P09 Report: Local LLM Working Directory Grounding and Vision Hallucination Block

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_08_M29-P09_local_llm_cwd_grounding_plan.md](../../../plans/202612/20261215/20261215_08_M29-P09_local_llm_cwd_grounding_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P09-local-llm-cwd-grounding`
- Base: `phase/M29-P08-local-llm-tool-details-fold` (`6750a849`, `lico 0.9.84`)
- Program version: `0.9.85`

## Root-Cause Diagnosis

Inspection of the recorded Local LLM session logs revealed why opening a Local LLM session while viewing an SSH directory appeared to inspect an unrelated local downloads folder instead:

1. `local_rows::request` never included `cwd` and `new_session::prepare_driver_kind` rejected `cwd` for `local` sessions, leaving `scratch: true` with `cwd: None` while `components/local/src/model.rs` always sent a static `SYSTEM_PROMPT` claiming the session had no working directory.
2. Text-only Local LLM sessions were still offered screenshot/GUI tools (`capture`, `computer`). When `capture(target="screen")` returned `Answer::Blocks` (an image block), `components/local/src/lib.rs` dropped the image and returned `ToolOutcome::Done("The result is a picture or another kind of block; a local session reads text only.")`, causing the model to treat it as a successful screen read and fabricate unrelated local filenames/spreadsheet tabs.
3. Calling `pane(action="open", kind="terminal")` from an SSH/grounded session passed an empty option map instead of inheriting the caller's `(ssh_host, cwd)`.

## What Was Done

1. **`lico-driver 0.0.3` and `lico-local 0.0.6`:**
   - `components/driver/src/lib.rs`: added defaulted `Driver::accepts_cwd(&self) -> bool { false }` and updated `Cargo.toml`, `SPEC.md`, and `src/tests.rs`.
   - `components/local/src/lib.rs` and `components/local/src/model.rs`: added `Begin.cwd: Option<String>`, replaced static `SYSTEM_PROMPT` with dynamic `system_prompt(target, cwd)` grounding authoritative `(ssh_host, cwd)` (or explicit chat-only mode when absent) and forbidding path/hostname/screen/image fabrication, and changed `Answer::Blocks` to `ToolOutcome::Refused(...)`.
   - Updated `components/local/tests/contract.rs`, `Cargo.toml`, and `SPEC.md`.

2. **Host daemon (`src/host/hostd/`):**
   - `src/local/mod.rs`: enabled `accepts_cwd() -> true` and forwarded `s.settings.cwd.clone()` into `Begin`.
   - `src/local/hosttools.rs`: filtered out `"capture"` and `"computer"` from `tool_defs` and directly refused them in `call` without creating approval cards.
   - `src/new_session.rs`: permitted optional `cwd` for `accepts_cwd()` drivers, validating remote directories via `ssh_remote::check_remote_folder` (when `target.ssh_host` is present) and local directories via `folder_check::check_folder`, while omitting remote SSH `cwd` entries from local `recent_folders.json`.
   - `src/pane.rs`: added `caller_terminal_defaults` so `pane(action="open", kind="terminal")` inherits `(ssh_host, cwd)` from the caller session (`ssh_host` + `cwd.unwrap_or("~")` on remote sessions, or `cwd` on local sessions), and surfaced non-empty `ssh_host` in `list_answer`.
   - Updated `src/local/tests.rs` and `src/pane_tests.rs`.

3. **GUI and window integration (`src/host/gui/`, `tests/`):**
   - `src/gui/local_rows.rs`, `src/gui/newsession_local.rs`, `src/gui/newsession.rs`, and `src/gui/newsession_wizard.rs`: tracked `sidebar_host` and `sidebar_cwd`, forwarded matching `(ssh_host, cwd)` (or `"~"` when selecting a different SSH host) on Local LLM `session.create`, and updated `context_footer` copy.
   - `src/gui/pathbar.rs`: updated `path_local_place` to render `ssh:<host>:<cwd> (local://...)` or `<cwd> (local://...)` when `cwd` is non-empty, keeping `(chat only, no folder)` when empty.
   - Updated `src/gui/newsession_tests.rs`, `src/gui/pathbar.rs` unit tests, and `tests/test_local_ssh_window.py` (`_dual_chat_server` verifying `opened["cwd"]`, `path_bar`, system prompt grounding, and exclusion of `capture`/`computer` from `tools`).

4. **Version bump (`0.9.85`):**
   - Bumped `src/host/{lico,hostd,gui}/Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `PLAN.md`, `tests/test_single_executable.py`, `tests/test_control_parity.py`, and [M29 milestone](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md).

## Verification

- `cargo check --workspace --offline`: exited `0` with `0` warnings.
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: exited `0` (empty).
- `cargo xtask graph`: `87` modules, `47` nodes, `101` production edges, `75` test-only edges, `cycles: 0`, `two-way pairs: 0`.
- Re-recorded and verified `16` component receipts (`cargo xtask test lico-local --record`: `23` passed, `0` failed, `0` ignored; `2.06 s`, peak `8.4 MiB`).
- `cargo test -p lico-host --lib --offline -- local ipc pane driver_hubs parts`: `212` passed, `0` failed, `4` ignored (`11.03 s`); post-fixture re-run `-- pane local`: `47` passed, `0` failed, `4` ignored (`7.31 s`).
- `cargo test -p lico-gui --lib --offline`: `709` passed, `0` failed (`20.53 s`); post-fixture re-run `-- pathbar newsession`: `91` passed, `0` failed (`1.92 s`).
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: `687` passed across `147` files (`6` receipt-skipped); `2` parallel-load timing races (`tests/test_picture_input.py`, `tests/test_agy_peers.py`) confirmed `15` passed in `3.74 s` when re-run directly.
- Every modified `.rs` file is `<= 800` lines (largest touched `.rs` file: `src/host/gui/src/gui/newsession.rs` at `795` lines).
