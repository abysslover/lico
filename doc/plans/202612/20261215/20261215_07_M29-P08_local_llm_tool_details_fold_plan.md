# M29-P08 Plan: Expandable Local LLM Tool Arguments and Results

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P08-local-llm-tool-details-fold`
- Base: `phase/M29-P07-local-llm-tool-transcript-fix` (`b62f790`, `lico 0.9.83`)
- Target release: `0.9.84`

## Problem

In `lico-local`, `Out::Tool` only carried `name`, `call_id`, and `outcome`, so every tool invocation emitted a single header line (`[tool <name>] <outcome>`). When a Local LLM session invoked multiple calls to the same tool (e.g., `pane` `open` / `type` / `key` / `read`), the collapsed cards were indistinguishable and expanding a card revealed no arguments or tool results.

## Deliverables

1. **`lico-toolloop` (`0.1.0 -> 0.1.1`):**
   - Extend `Out::Tool` with `arguments: serde_json::Value` and `result: String` (already clipped to `limits.max_result_bytes`), without changing top-level public symbols.
   - Update `components/toolloop/tests/contract.rs`, `Cargo.toml`, and `SPEC.md`.
2. **`lico-local` (`0.0.4 -> 0.0.5`):**
   - Add bounded detail helpers in `components/local/src/lib.rs`: optional safe `(<action>)` suffix on `[tool <name>] <outcome>` when `arguments["action"]` is a non-empty string, followed by `> args: ...` (`MAX_TOOL_DETAIL_BYTES = 2048`) and `> result: ...` / `> ...` (`MAX_TOOL_RESULT_LINES = 20` with truncation note).
   - Flush any `pending` streamed line before emitting tool header and details.
   - Update `components/local/tests/contract.rs`, `Cargo.toml`, and `SPEC.md` (`I12`).
3. **`lico-gui-transcript` (`0.0.2 -> 0.0.3`), `lico-gui-primitives` (`0.0.1 -> 0.0.2`), and `lico-host-fs` (`0.0.1 -> 0.0.2`):**
   - Extend `is_named_tool_refused` in `components/gui-transcript/src/transcript.rs` to match both `[tool <name>] refused` and `[tool <name>] refused (<action>)`, and add `filter_chat_only` to hide all `ROLE_BOX` tool/command/patch/pane execution cards in default `"chat"` mode.
   - Add `Icon::ChatOnly` (`chat_only`) and `Icon::ChatDetail` (`chat_detail`) to `components/gui-primitives/src/icons.rs` (moving inline tests to `icons_tests.rs` to keep both files well under 800 lines).
   - Add persisted `chat_verbosity` (`"chat"` default / `"detail"`) setting to `components/host-fs/src/host_settings/mod.rs` and `src/host/hostd/src/ipc.rs`.
   - Wire `chat_verbosity` toggle icon directly to the left of `Theme` (`toolbar.rs`), View menu `Show` group (`menu.rs`), transcript filtering (`transcript_host.rs`), and settings sync (`attn.rs`, `ui.rs`).
4. **Release `0.9.84`, receipts, and verification:**
   - Bump `lico`, `lico-host`, `lico-gui`, `tests/test_single_executable.py`, and `tests/test_control_parity.py` to `0.9.84`.
   - Update `Cargo.lock` safely via `cargo check --workspace --offline`, record stale receipts via `cargo xtask test <name> --record`, run `xtask check/verify/stale/graph`, host/gui unit tests, and `lico_measure.suite run --changed --receipts`, commit locally with real hooks, build clean `0.9.84` release binary, and verify `test_single_executable.py` + `test_size_ratchet.py`.
