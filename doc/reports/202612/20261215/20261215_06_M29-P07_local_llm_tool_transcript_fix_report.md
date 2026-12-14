# M29-P07 Report: Local LLM Tool Line Folding and Pre-Tool Buffer Flush

- Status: done (holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_06_M29-P07_local_llm_tool_transcript_fix_plan.md](../../../plans/202612/20261215/20261215_06_M29-P07_local_llm_tool_transcript_fix_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P07-local-llm-tool-transcript-fix`
- Base: `phase/M28-P14-hostd-component-split` (`1616ab9`, `lico 0.9.82`)
- Program version: `0.9.83`

## What was done

1. **Pre-tool buffered text flush (`lico-local 0.0.4`):**
   - `components/local/src/lib.rs` (`Worker::turn`): flushed any non-empty `pending` text buffer via `surface.agent_line` inside `Out::Tool` before emitting `[tool <name>] <outcome>` via `surface.note`, preventing round-1 streamed prose without a trailing newline from concatenating onto round-2 text.
   - `components/local/tests/contract.rs`: added `buffered_agent_text_without_newline_flushes_before_tool_note_and_next_round_text` asserting exact chronological `Surface` ordering (`agent:` -> `note:[tool alpha] done` -> `agent:`).
   - Updated `components/local/Cargo.toml` (`0.0.3 -> 0.0.4`) and `components/local/SPEC.md` (`I11`).

2. **Anti-forgery `[tool <name>]` stem reservation (`lico-text 0.0.2`, Python mirror, fixture):**
   - `components/text/src/leads.rs` and `src/lico_protocol/codex_mapping.py`: added `"tool "` to `NOTE_STEMS` so agent-emitted `[tool <name>] ...` lines receive `[agent] ` tagging consistently with `[tool]`.
   - `tests/fixtures/provider_text.json`: added named-tool row (`[tool pane] done` -> `[agent] [tool pane] done`).
   - Updated `components/text/Cargo.toml` (`0.0.1 -> 0.0.2`) and `components/text/SPEC.md`.

3. **GUI transcript tool-card classification and folding (`lico-gui-transcript 0.0.2`):**
   - `components/gui-transcript/src/transcript.rs`: added pure helpers (`is_named_tool_note`, `named_tool_bracket_end`, `is_named_tool_refused`, `pill_named_tool_badge_end`, `badge_span`) so `[tool <name>] done|waiting for the person|refused` lines classify as `LineKind::Tool` cards (`starts_new_card`, collapsible `tool_fold` pill, `TOOL_BADGE_INK` span on normal and folded/expanded headers, `STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW` error styling on `refused`) and stay cleanly separated from subsequent assistant `Kind::Response` blocks, while preserving `[tool error]` as `LineKind::ErrorNote` inside its preceding `[tool]` card.
   - `components/gui-transcript/src/transcript_tests.rs`: added classification and foldable-card / badge-tint tests (`local_named_tool_lines_form_foldable_cards_separate_from_assistant_replies_and_highlight_refusals`).
   - Updated `components/gui-transcript/Cargo.toml` (`0.0.1 -> 0.0.2`) and `components/gui-transcript/SPEC.md`.

4. **Continuation handoff alignment (`lico-calls 0.0.2`):**
   - `components/calls/src/continuation/mod.rs` and `tests.rs`: classified non-error `[tool <name>] ...` notes as `Kind::Tool` alongside `[tool]` while keeping `[tool error]` unchanged.
   - Updated `components/calls/Cargo.toml` (`0.0.1 -> 0.0.2`) and `components/calls/SPEC.md`.

5. **Workspace version bump (`0.9.83`) and documentation:**
   - Bumped `src/host/{lico,hostd,gui}/Cargo.toml`, `Cargo.lock`, `tests/test_single_executable.py`, and `tests/test_control_parity.py` to `0.9.83`.

## Verification

- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: exit `0` (no stale components).
- `cargo xtask graph`: `87` modules, `47` nodes, `100` production edges, `73` test-only edges, `cycles: 0`, `two-way pairs: 0`.
- Re-recorded component receipts (`RECEIPT.json`): `lico-text 0.0.2` (`44` passed), `lico-local 0.0.4` (`21` passed), `lico-gui-transcript 0.0.2` (`88` passed), `lico-calls 0.0.2` (`132` passed), plus all dependent components (`17` total refreshed).
- `cargo test -p lico-host --lib --offline -- local lead_table`: `16` passed, `0` failed, `4` ignored (`0.89 s`, `0` warnings).
- `cargo test -p lico-gui --lib --offline -- transcript`: `23` passed, `0` failed (`1.18 s`, `0` warnings).
- `private/venv/bin/python -m pytest tests/test_selection.py tests/test_reference_mapping.py`: `58` passed (`30.74 s`).
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: `858` passed across `195` files (`+13` skipped via receipts), followed after cleaning extra unpacked non-Linux registry dirs by `2 passed` (`tests/test_single_executable.py`, `208` skipped via receipts).
- Every touched Rust file remains `<= 800` lines (`lico-local/src/lib.rs` `292`, `lico-local/tests/contract.rs` `591`, `lico-text/src/leads.rs` `330`, `lico-gui-transcript/src/transcript.rs` `595`, `lico-gui-transcript/src/transcript_tests.rs` `199`, `lico-calls/src/continuation/mod.rs` `347`, `lico-calls/src/continuation/tests.rs` `345`).
