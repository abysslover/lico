# lico-gui-editor 0.0.4: the specification

**Purpose.** Hold the display-free text-editor engine of the input box: draft text, cursor, selection, grapheme-safe movement and wrapping, paste normalisation, per-session drafts, sent-input recall, bounded per-session undo/redo, and `cosmic-text` layout hit-testing, with no window, host, or clipboard dependency.

The code was extracted from `src/host/gui/src/gui/editor/` (`mod.rs`, `selection.rs`, `tests.rs`) with zero behaviour change. The only host-side side-effect during `forget(session)` — dropping attached pictures for a deleted session — sits behind the minimal port trait `PictureStore`.

## Public API

| Name | Meaning |
|---|---|
| `PictureStore` | Minimal port trait (`fn forget(&mut self, session: &str)`) for session-scoped attachment state; implemented for `()`. |
| `Editor<P = ()>` | State machine for the input box: text, cursor, selection, wrap cache, per-session parked drafts, sent-input recall, bounded undo/redo (`can_undo`, `can_redo`), atomic range-replace-and-select (`replace_and_select`), layout hit boxes, and `pictures: P`. |
| `Parked` | Snapshot of a session's draft, cursor, recall state, and undo/redo stacks (`Parked::typed`, `Parked::text`). |
| `Prompt` | Rendered prompt rows (`rows`, `note`, `caret`) returned by `Editor::prompt`. |
| `Move` | Cursor/selection movement unit (`Left`, `Right`, `WordLeft`, `WordRight`, `Home`, `End`, `Up`, `Down`). |
| `MAX_TEXT`, `MAX_ROWS`, `PASTE_FETCH` | Input byte cap (`lico_core::wire::MAX_INPUT_TEXT`), max visible rows (`8`), and clipboard fetch cap (`4 * MAX_TEXT`). |
| `wide`, `hidden`, `normalise` | Display-width predicate, bidirectional/line-separator filter, and paste/text normaliser. |
| `tokens` | Atomic 16-byte `[image_NNNNNNNN]` helpers (`TOKEN_LEN`, `TOKEN_INK`, `TOKEN_ARGB`, `is_token_at`, `find_tokens`, `token_containing`, `token_at_byte`, `token_before`, `token_after`, `snap_cursor`, `tint`, `tint_ranges`) plus `Editor::{token_at_point, token_hit_at_point, prompt_token_spans}` and `Editor::token_rects`. |

## Invariants

- **I1** Text bytes never exceed `MAX_TEXT` via `put`, `paste`, or `replace_span` (returned host inputs via `give_back` may temporarily exceed `MAX_TEXT` and are refused by `prepare_send` with a note).
- **I2** Cursor and selection boundaries never split combining marks, ZWJ sequences (`prev_boundary`, `next_boundary`), or exact 16-byte `[image_NNNNNNNN]` tokens (`tokens::snap_cursor`).
- **I3** Recall history keeps at most 20 entries per session and 256 KiB total across all sessions; undo/redo keeps at most 32 snapshots per session and 128 KiB total across active and parked sessions.
- **I4** `forget(session)` removes the session's parked draft, sent history, and invokes `PictureStore::forget(&mut self.pictures, session)` without affecting other sessions.
- **I5** Zero dependency on `lico-gui` or `lico-host`.

## Dependencies

`lico-core` (`lico_core::wire::MAX_INPUT_TEXT`), `cosmic-text` (`Buffer` layout runs in `place`), and `serde_json` (`dump`).

## Versioning

Starts at `0.0.1`. Patch bumps for internal fixes; minor/major only on contract changes per `spec/versioning.md`.

## Tests

- Unit tests (`src/tests.rs`, 19 tests; `src/tokens_tests.rs`, 9 tests): grapheme boundaries, word/row movement, wide chars, paste normalisation and limits, per-session drafts/recall/forget, selection/shown-offset mapping, bounded undo/redo, `select_all`, and atomic `[image_NNNNNNNN]` token detection, Backspace/Delete, cursor snapping, undo/redo, mouse click/drag, wrapped-line `token_at_point`, and `#82CAFF` tinting.
- Contract tests (`tests/contract.rs`): exercises `Editor`, `PictureStore`, `Parked`, `Prompt`, `Move`, `wide`, `hidden`, `normalise`, and constants strictly through public crate items.

## Changes

- 0.0.4: Added `Editor::{can_undo, can_redo, replace_and_select}` in `selection.rs` for atomic UTF-8-safe single-undo range replacement with explicit selection/caret placement (`M33-P103`).

- 0.0.3: atomic inline `[image_NNNNNNNN]` tokens (`tokens` module, `Editor::{token_at_point, token_hit_at_point, prompt_token_spans}`, `Editor::token_rects`): exact 16-byte recognition, atomic Backspace/Delete/word-delete, cursor and selection snapping across token boundaries on Arrow, Word, Home, End, Up, Down, and mouse click & drag, wrapped-line hover hit-testing, and `#82CAFF` span tinting.

- 0.0.2 (M33-P19): the drafts that lie aside can be listed (`Editor::laid_aside`, `Parked::shown`) and one of an earlier window can be laid aside for its session (`Editor::lay_aside`: a draft that is there already stays, a cursor that is no place in the text goes to its end), so that the window keeps them over a restart.
