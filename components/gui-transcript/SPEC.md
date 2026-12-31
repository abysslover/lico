# lico-gui-transcript 0.0.14: the specification

**Purpose.** Provide the pure transcript model (`transcript`, `header`), conversation block boundaries and timestamp formatting (`blocks`), collapsible tool/command card folding (`tool_fold`), conversation block folding state (`block_fold`), and timestamp query cache and gutter painting (`times`), with zero dependency on `lico-gui`, `lico-host`, or window/event-loop state.

The code was extracted from `src/host/gui/src/gui/` (`blocks.rs`, `blocks_tests.rs`, pure `transcript.rs`, `transcript_look_tests.rs`, pure `tool_fold.rs`, pure `block_fold.rs`, pure `block_fold_tests.rs`, pure `times.rs`, pure `times_tests.rs`, and `header_look` from `sendto.rs`) without changing behaviour. Host-side callbacks (`strip_call_done_display_line`, `request_fast_times`) cross the `TranscriptHost` port trait.

## Public API

### `TranscriptHost` (`src/lib.rs`)
| Name | Meaning |
|---|---|
| `TranscriptHost::strip_call_done_display_line(&self, line) -> Option<String>` | Host-supplied marker stripping during visible-transcript computation (default keeps `line`). |
| `TranscriptHost::request_fast_times(&self)` | Wakes the host event loop when visible lines have unknown timestamps (default no-op). |

### `transcript` & `header`
| Name | Meaning |
|---|---|
| `LineKind`, `classify(text)` | Classifies raw records (`ControlEvent`, `ErrorNote`, `User`, `Tool`, `Agent`); lines prefixed with `lico_text::leads::TAG` are always `Agent`. |
| `HeaderLook`, `header_look(text)` | Parses inter-session / peer-reply / call-card / person transfer headers without host state. |
| `is_user_prompt(text)`, `default_role(text)` | Identifies user prompts (excluding transfer headers) and computes default style/role bitmasks (`STYLE_*`, `ROLE_*`). |
| `compute_visible_transcript`, `compute_visible_transcript_with`, `filter_chat_only` | Scans raw `(seq, text)` entries to hide internal control/unsolicited-peer turns, assigns `ROLE_BOX_*` borders, and filters out `ROLE_BOX` cards in chat-only mode. |
| `tint`, `tint_role`, `Look`, `Canvas`, `paint_transcript_decorations` | Applies per-role ink/badge spans to `AttrsList` and paints prompt/reply/peer/command backgrounds and borders. |

### `blocks`
| Name | Meaning |
|---|---|
| `TEXT_MIN_COLS`, `Form` (`Full`, `Short`, `Clock`) | Gutter column budget and 19/14/8-char timestamp forms (`of_gutter`, `chars`, `cols`, `word`). |
| `Kind`, `kind_of(role)`, `starts_block(prev, role)`, `block_span(roles, pos)` | Maps role bits to speaker kind and computes contiguous conversation block spans. |
| `stamp_form(form, secs, offset)`, `stamp_text(secs, offset)`, `form_for`, `gutter_px` | Formats timestamps (capped at `9999-12-31 00:00:00`) and computes responsive gutter width. |

### `tool_fold`
| Name | Meaning |
|---|---|
| `PILL_HEAD_CHARS` (84), `clip_chars`, `format_folded_pill` | Formats single-line summary pills for folded tool/command cards. |
| `apply(entries, expanded, session)`, `card_head_seq_for_raw(entries, raw_idx)` | Folds `ROLE_BOX` cards unless expanded in `(session, head_seq)`, and maps any card line back to `head_seq`. |

### `block_fold`
| Name | Meaning |
|---|---|
| `MAX_FOLDED` (512), `Entry`, `State` (`folded`, `start_open`, `before`) | Tracks blocks turned over from their initial state (`start_open` defaults to `true`, so answers start open unless `fold_answers` is enabled). |
| `foldable`, `pill`, `begins_folded`, `apply` | Folds eligible multi-line or overlong blocks into one summary row keeping the first line's raw index, `seq`, and role colour. |

### `marks`
| Name | Meaning |
|---|---|
| `mark(entries, opens)` | The lines as they are drawn: `>>` (`<<`) stays in the first line of a block that folds or that `opens` says leads somewhere; every other lead is drawn as `|` and a space, the same two bytes. |
| `written(drawn, role)` | The line as it was written, whose colours the drawn one has. |

### `times`
| Name | Meaning |
|---|---|
| `SPAN` (2000), `Times`, `GutterArea`, `GutterPainter` | Single-piece `lico_core::stamps::Stamps` query cache and gutter rendering state (`at`, `marked`, `next`, `look_at`, `on_reply`, `json`, `paint`). |
| `screen_of`, `stamp_rows`, `gutter_clear`, `gutter_draw` | Computes on-screen sequence bounds, block-start timestamp rows (prefixing `~` on estimates), and clears/draws the right gutter. |

## Invariants

- **I1** Zero dependency on `lico-gui` or `lico-host`; all host interactions run through `TranscriptHost`.
- **I2** `compute_visible_transcript` always scans raw lines in order so hidden `[exit 0]` notes still close open `$` command cards.
- **I3** Gutter timestamp layout preserves at least `TEXT_MIN_COLS` (60) columns for transcript text before reserving `Clock` (10 cols), `Short` (16 cols), or `Full` (21 cols).
- **I4** `Times` keeps one contiguous `[lo, hi)` span at most `SPAN` lines per request and prioritizes visible on-screen sequence ranges before background backfill.

## Errors

All pure computations are total or return `Option`/`bool`; malformed `stamps` replies or out-of-range indices are ignored without panicking.

## Dependencies

`lico-core` (`lico_core::stamps::Stamps`), `lico-gui-primitives` (`controls::Controls`, `theme::tone`, `BACKGROUND`), `lico-text` (`lico_text::leads::TAG`), `lico-util` (`lico_util::time::{civil, utc_offset}`), `cosmic-text`, and `serde_json`. Zero dependency on `lico-gui` or `lico-host`.

## Versioning

`0.0.7` (`Cargo.toml` and `RECEIPT.json`). 0.0.6 (M31-P07s): `[auto-allowed] ...` is a tool line and a card of its own, so the chat view leaves it out. 0.0.5 (M29-P21): the one line of a folded tool call joins its head and its count with a slash (`[tool] name  / 3 lines`, `/ error (3 lines)`); the middle dot is written nowhere.

## Tests

Unit tests (`blocks_tests.rs`, `transcript_tests.rs`, `transcript_look_tests.rs`, `tool_fold.rs`, `block_fold_tests.rs`, `times_tests.rs`) plus public contract tests (`tests/contract.rs`).

## Changes

0.0.13: `[not compacted] ...` is shown as an error, not on the band of a shortened conversation (M36-P08).

0.0.12: Where the program itself shortened the conversation (`[compacted]`) is said on sky blue, and where Lico let it go on with an empty context (`[new context]`) on light green as before: `LineKind::WentOn`, `STYLE_WENT_ON`, `WENT_ON_BG`, `WENT_ON_INK` (M33-P35).

0.0.11: Where a conversation was shortened, or goes on with an empty context, is said on a band of light green, the same in both themes, and is seen in every view. The words of the person after the note `[person]` are never hidden, and a message of another session does not hide the answer to the person (M33-P15).

0.0.10: `ROLE_SENT_BG`, `Kind::Sent` and `HeaderLook::Sent`: the yellow card of what was sent to another session; the band of the person is pale orange; `marks`: `>>` only where a click leads to more, `|` elsewhere; one short line under a header is not folded; the head of an answer is known with `round 5` alone, as the Call tab writes it (M33-P14).

0.0.9: The reader of a call sees its one line `[lico call ...]` in the chat view; before, nothing told of it (M33-P11).

0.0.8: The head of a reply is known with `round 5` too, and with `round 1/4` as before (M33-P08).

0.0.7: A turn of another session shows its one header line in the chat view, and `[turn stopped]` is said and ends it (M31-P07y).
