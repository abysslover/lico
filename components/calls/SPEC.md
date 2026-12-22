# lico-calls 0.0.6: the specification

**Purpose.** Implement session transfers, handoff formatting, agent `send` and `history` tools, pending human approvals, session input and mention routing, persistent Call Rooms, and continuation file builders, decoupled from `lico-host` via `CallsHost`.

The code was extracted from `src/host/hostd/src/` (`transfer_words.rs`, `peer_reply.rs`, `mention.rs`, `mention_route.rs`, `transfer/`, `continuation/`, `call_room/`, `calls/`, `pending.rs`, `input.rs`, `history/`) with zero dependency on `lico-host` or edits to `lico-core`.

## Public API

### `port`
| Name | Meaning |
|---|---|
| `CallsHost` | Host-implemented trait supplying `on_approval_needed`, `rename_session`, `claude_home`, `pasted_take`, `pasted_echo`, and `pasted_echo_many` without depending on `lico-host`. |
| `register_host` | Registers the host's `CallsHost` implementation once at startup. |

### Modules
| Module | Key Exports |
|---|---|
| `transfer_words` | `By`, `INLINE_MAX`, `MAX_BODY`, `MAX_HOPS`, `label`, `session_label`, `id7`, `header`, `notice`, `failure_line`, `log_line`, `line_count`, `lines_word`, `hhmm_now`, `defused`, `stamp` |
| `transfer` | `send`, `hand_over` (plus `transfer_words` re-exports) |
| `peer_reply` | `try_defer_peer_reply`, `flush_deferred` |
| `mention` | `parse_slash_rename`, `parse_leading_mentions`, `find_inline_mentions`, `resolve_session_token`, `resolve_agent_target`, `resolve_explicit_named_peer`, `resolve_call_room_targets`, `build_recent_context`, `consume_at_token` |
| `mention_route` | `route_person_input` |
| `call_room` | `MAX_CALL_ROUNDS`, `CallEntry`, `CallRoom`, `of`, `call_id7`, `strip_call_done`, `strip_call_done_display_line`, `status_json`, `op_list`, `op_get`, `dispatch_op`, `sync_labels`, `check_or_advance_burst`, `is_owner_authorized`, `peek_pair_call_id`, `record_session_transfer`, `record_peer_reply`, `settle_call_idle`, `connect_inline_mention`, `dispatch_leading_mentions`, `append_call_summary_card` |
| `calls` | `send`, `perform_send`, `before_peer_deliver`, `format_explicit_peer_reply`, `after_peer_deliver`, `dispatch_assistant_mentions`, `deliver_peer_reply`, `flush_deferred` |
| `pending` | `PER_SESSION`, `TOTAL_TEXT`, `MAX_KEPT`, `PAGE`, `held_text`, `now`, `Request`, `Asked`, `kept`, `ask`, `answer`, `text_page`, `notify`, `sweep`, `sweep_all`, `annotate` |
| `input` | `send`, `send_with_attachments`, `status`, `approval_answer`, `send_pending_notice` |
| `history` | `DEFAULT`, `MOST`, `BYTES`, `history`, `perform` |
| `continuation` | `HEAD_RESERVE`, `Head`, `Times`, `Built`, `Verdict`, `build`, `read` |

## Invariants

- **I1 (Zero host dependency).** `lico-calls` has zero dependency on `lico-host` or `lico-gui` and never modifies `lico-core`; host-owned notifications, folder renames, Claude homes, and pasted picture helpers cross `CallsHost`.
- **I2 (Header and defuse integrity).** Every host header is written by the host; user/agent text lines starting with `[from ` are defused (`leads::defuse`), and transfer chain depth is bounded by `MAX_HOPS` with `HOPS_MEMORY` hysteresis.
- **I3 (Human approval gate).** `calls::send` and `history::history` never act without prior human approval (`pending`) or an explicit `keep` / `OWNER-AUTHORIZED` call room grant, and `hand_over` rejects agent callers.
- **I4 (Bounded persistence).** Call rooms persist to `registry/calls.json` with `0600` permissions, bounded room/entry counts, and bounded prompt envelopes.

## Dependencies

`lico-claude-record`, `lico-core`, `lico-driver`, `lico-host-guard`, `lico-text`, `lico-util`, `serde_json`, `std`. Zero dependency on `lico-host`.

## Versioning

`0.0.6` (`Cargo.toml` and `RECEIPT.json`). 0.0.6 (M29-P21): the title of a Call Room and the note of a connection join their parts with a slash (`A / B`, `connected @B / owner-authorized`); the middle dot is written nowhere. 0.0.5 (M29-P20): an input or a leading mention of the person in a session whose tab was dismissed makes it a tab again through `lico_core::core::open_tab`, so the session stands last in the list.

## Tests

Unit tests across `transfer`, `continuation`, `call_room::ops`, `calls`, `pending`, `mention`, and `history`, plus public contract tests in `tests/contract.rs`.
