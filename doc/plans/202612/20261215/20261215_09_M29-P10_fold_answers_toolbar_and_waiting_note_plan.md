# M29-P10 Plan: Fold Answers Toolbar Toggle and Hidden Waiting Note

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P10-fold-answers-toolbar-and-waiting-note`
- Base: `phase/M29-P09-local-llm-cwd-grounding` (`443506f3`, `lico 0.9.85`)
- Target release: `0.9.86`

## Problem

1. `lico-local` writes `[waiting for the person]` as a turn-end control note when pausing for tool approval (`TurnEnd::Waiting`), matching `[turn completed]`'s lifecycle role. Unlike `[turn completed]`, `lico_gui_transcript::transcript::classify` omitted `"waiting for the person"`, so it fell through to `LineKind::Agent` and leaked into normal chat transcripts.
2. Toggling whether assistant/peer replies start folded (`fold_answers`: folded by default, vs expanded) was only reachable through `More > Settings > Start answers folded`, with no toolbar icon beside `chat_verbosity`.

## Deliverables

1. **`lico-gui-primitives` (`0.0.2 -> 0.0.3`):**
   - Add `Icon::Fold` (`"fold"`) and `Icon::Unfold` (`"unfold"`), update `Icon::ALL` (`29 -> 31`), `SPEC.md`, `icons_tests.rs`, and `tests/contract.rs`.
2. **`lico-host-fs` (`0.0.2 -> 0.0.3`) and `lico-gui-transcript` (`0.0.3 -> 0.0.4`):**
   - Flip `fold_answers` default to `false` (`State::default().start_open = true`), so every new session/restart opens in expanded chat-only mode (`fold_answers = false`, `chat_verbosity = "chat"`).
   - Classify `[waiting for the person]` as `LineKind::ControlEvent` so normal transcripts hide it (keeping `.seg` logs, `show_events = true`, and `detail`-mode `[tool ...] waiting for the person` cards unchanged).
3. **`lico-gui` and tests (`0.9.86`):**
   - Add right-edge `fold_answers` toolbar button (`Cmd::ToggleFoldAnswers`) directly to the left of `chat_verbosity`, updating `toolbar.rs` (`fold_answers`, `chat_verbosity`, `theme`), `attn.rs`, GUI unit tests, Python toolbar/block-fold tests, version bump `0.9.86`, `CHANGELOG.md`, `PLAN.md`, and milestone docs.
