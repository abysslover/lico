# M29-P09 Plan: Local LLM Working Directory Grounding and Vision Hallucination Block

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P09-local-llm-cwd-grounding`
- Base: `phase/M29-P08-local-llm-tool-details-fold` (`6750a849`, `lico 0.9.84`)
- Target release: `0.9.85`

## Problem

1. When a person opens a new Local LLM session while browsing an SSH host directory (e.g., `ssh:<host>:~/`) or a local directory, the Local LLM `session.create` request receives no `cwd`, so `path_bar` reports `(chat only, no folder)` and the model is told it has no working directory.
2. Text-only Local LLM sessions were still offered screenshot/image tools (`capture`, `computer`). When `capture` returned `Answer::Blocks`, `lico-local` mapped it to `ToolOutcome::Done("The result is a picture or another kind of block; a local session reads text only.")`, causing models to treat the tool call as a successful capture and hallucinate unrelated local paths or screen contents.
3. Calling `pane(action="open", kind="terminal")` from an SSH/grounded Local LLM session ignored the caller session's `ssh_host` and `cwd`.

## Deliverables

1. **`lico-driver` (`0.0.2 -> 0.0.3`):**
   - Add defaulted `Driver::accepts_cwd(&self) -> bool { false }`.
   - Update `SPEC.md`, `Cargo.toml`, and `src/tests.rs`.
2. **`lico-local` (`0.0.5 -> 0.0.6`):**
   - Add `pub cwd: Option<String>` to `Begin`.
   - Replace static `SYSTEM_PROMPT` with `system_prompt(target, cwd.as_deref())` grounding authoritative `(ssh_host, cwd)` (or chat-only when absent) and forbidding path/hostname/screen/image fabrication.
   - Map `Answer::Blocks` to `ToolOutcome::Refused(...)` warning that text-only sessions cannot see images and must not guess screens or paths.
   - Update `SPEC.md`, `Cargo.toml`, and `tests/contract.rs`.
3. **`hostd` (`0.9.85`):**
   - Enable `accepts_cwd()` on `local` and pass `cwd` in `Begin`.
   - Validate optional `cwd` for `accepts_cwd()` drivers via `check_remote_folder` (when `target.ssh_host` is present) or `check_folder` (local), skipping remote `cwd` when writing local `recent_folders.json`.
   - Exclude and directly refuse `capture`/`computer` on Local LLM sessions without queuing approval cards.
   - Default `pane(action="open", kind="terminal")` parameters from caller `(ssh_host, cwd)` and expose non-empty `ssh_host` in `pane list_answer`.
4. **`lico-gui` (`0.9.85`) and tests:**
   - Pass matching sidebar `(ssh_host, cwd)` (or `"~"` when targeting another SSH host) in Local LLM `session.create`, update footer copy and `path_bar`, and verify end-to-end in `tests/test_local_ssh_window.py`.
   - Bump `0.9.85`, record all stale component receipts, verify `xtask check/verify/stale/graph`, host/gui/suite tests, commit locally, and build clean `0.9.85` release binary.
