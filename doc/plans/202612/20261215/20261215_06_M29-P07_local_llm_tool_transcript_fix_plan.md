# M29-P07 Plan: Local LLM Tool Line Folding and Pre-Tool Buffer Flush

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P07-local-llm-tool-transcript-fix`
- Base: `phase/M28-P14-hostd-component-split` (`1616ab9`, `lico 0.9.82`)
- Target release: `0.9.83`

## Problem

1. In `lico-local`, `Worker::turn` buffers streamed model text in `pending` until a newline arrives. When `Out::Tool` arrives mid-line without a trailing newline, `pending` is not flushed before `surface.note("[tool <name>] <outcome>")`, allowing round-1 prose to merge onto round-2 prose without separation.
2. Transcript classifiers in `lico-gui-transcript` and `lico-calls` (`continuation`) only recognize exact `[tool]` and `[tool error]` bracket forms, causing `[tool <name>] done|waiting for the person|refused` lines emitted by `lico-local` to be classified as `LineKind::Agent` (`Kind::Response`) instead of collapsible tool cards, grouping them into the assistant's response block.
3. `lico-text` (`leads.rs`) and its Python parity mirror (`src/lico_protocol/codex_mapping.py`) do not reserve the `"tool "` bracket stem against agent forgery.

## Deliverables

1. **`lico-local` (`0.0.3 -> 0.0.4`):**
   - Flush non-empty `pending` text via `surface.agent_line` in `Out::Tool` before recording `[tool {name}] {how}` in `components/local/src/lib.rs`.
   - Add ordered contract test `buffered_agent_text_without_newline_flushes_before_tool_note_and_next_round_text` in `components/local/tests/contract.rs`.
   - Update `components/local/Cargo.toml` and `components/local/SPEC.md` (`I11`).
2. **`lico-text` (`0.0.1 -> 0.0.2`), Python mirror, and shared fixture:**
   - Add `"tool "` to `NOTE_STEMS` in `components/text/src/leads.rs` and `src/lico_protocol/codex_mapping.py`, plus unit tests (`leads.rs`) and fixture row (`tests/fixtures/provider_text.json`).
   - Bump `components/text/Cargo.toml` and `components/text/SPEC.md`.
3. **`lico-gui-transcript` (`0.0.1 -> 0.0.2`) and `lico-calls` (`0.0.1 -> 0.0.2`):**
   - Recognize non-error `[tool <name>] ...` lines as collapsible `LineKind::Tool` cards (`starts_new_card`, badge tinting for normal and folded/expanded pills) while preserving `[tool error]` as `LineKind::ErrorNote` attached to its preceding tool card, and highlight `[tool <name>] refused` as an error tool card row.
   - Align `components/calls/src/continuation/mod.rs` (`kind_of`) and `tests.rs` so `[tool <name>] ...` is counted as `Kind::Tool`.
   - Bump both crate versions and `SPEC.md` files.
4. **Workspace release bump (`0.9.83`), receipts, and verification:**
   - Bump `lico`, `lico-host`, `lico-gui` to `0.9.83`, update `tests/test_single_executable.py` and `tests/test_control_parity.py`, update `Cargo.lock`, record all stale component receipts via `cargo xtask test <name> --record`, verify `xtask check/verify/stale/graph`, `lico_measure.suite run --changed --receipts`, clean release build + atomic install to `~/bin/lico`, `test_single_executable.py`, and `test_size_ratchet.py`.
