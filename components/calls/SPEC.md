# lico-calls 0.0.42: the specification

**Purpose.** Implement session transfers, handoff formatting, agent `send` and `history` tools, pending human approvals, session input and mention routing, persistent Call Rooms, and continuation file builders, decoupled from `lico-host` via `CallsHost`.

The code was extracted from `src/host/hostd/src/` (`transfer_words.rs`, `peer_reply.rs`, `mention.rs`, `mention_route.rs`, `transfer/`, `continuation/`, `call_room/`, `calls/`, `pending.rs`, `input.rs`, `history/`) with zero dependency on `lico-host` or edits to `lico-core`.

## Public API

### `port`
| Name | Meaning |
|---|---|
| `CallsHost` | Host-implemented trait supplying `on_approval_needed`, `rename_session`, `claude_home`, `pasted_take`, `pasted_echo`, `pasted_echo_many`, and `resolve_image_tokens` (`ResolvedImages`) without depending on `lico-host`. |
| `register_host` | Registers the host's `CallsHost` implementation once at startup. |

### Modules
| Module | Key Exports |
|---|---|
| `transfer_words` | `By`, `INLINE_MAX`, `MAX_BODY`, `label`, `session_label`, `id7`, `header`, `notice`, `failure_line`, `log_line`, `line_count`, `lines_word`, `hhmm_now`, `defused`, `stamp` |
| `transfer` | `send`, `hand_over` (plus `transfer_words` re-exports) |
| `peer_reply` | `try_defer_peer_reply`, `flush_deferred` |
| `mention` | `parse_slash_rename`, `parse_leading_mentions`, `find_inline_mentions`, `resolve_session_token`, `resolve_agent_target`, `resolve_explicit_named_peer`, `resolve_call_room_targets`, `build_recent_context`, `consume_at_token` |
| `mention_route` | `route_person_input` |
| `call_room` | `CallEntry`, `CallRoom`, `of`, `call_id7`, `strip_call_done`, `strip_call_done_display_line`, `status_json`, `op_list`, `op_get`, `dispatch_op`, `sync_labels`, `advance_burst`, `refuse_hung_up`, `is_owner_authorized`, `peek_pair_call_id`, `record_session_transfer`, `record_peer_reply`, `settle_call_idle`, `connect_inline_mention`, `dispatch_leading_mentions`, `append_call_summary_card` |
| `calls` | `send`, `perform_send`, `before_peer_deliver`, `format_explicit_peer_reply`, `after_peer_deliver`, `dispatch_assistant_mentions`, `deliver_peer_reply`, `flush_deferred` |
| `pending` | `PER_SESSION`, `TOTAL_TEXT`, `MAX_KEPT`, `PAGE`, `held_text`, `now`, `Request`, `Asked`, `kept`, `ask`, `answer`, `text_page`, `notify`, `sweep`, `sweep_all`, `annotate` |
| `input` | `send`, `send_led`, `send_with_attachments`, `status`, `approval_answer`, `interrupt`, `changed`, `changed_in_a_turn`, `send_pending_notice`, `notice`, `carry_on` |
| `history` | `DEFAULT`, `MOST`, `BYTES`, `history`, `perform` |
| `continuation` | `HEAD_RESERVE`, `Head`, `Times`, `Built`, `Verdict`, `build`, `read` |

## Invariants

- **I1 (Zero host dependency).** `lico-calls` has zero dependency on `lico-host` or `lico-gui` and never modifies `lico-core`; host-owned notifications, folder renames, Claude homes, and pasted picture helpers cross `CallsHost`.
- **I2 (Header and defuse integrity).** Every host header is written by the host; user/agent text lines starting with `[from ` are defused (`leads::defuse`), and how many sessions in a row passed a text on is counted (`HOPS_MEMORY`) and limits nothing.
- **I5 (The person stops an exchange).** After `call.hangup` or `call.close` a send between the two sessions is refused (`call_paused`) until the person writes to the one that sends, or in the room; no agent opens it again.
- **I3 (Human approval gate).** `calls::send` and `history::history` never act without the person's word: the setting that allows the talk between sessions (`talk_allowed`), prior human approval (`pending`), or an explicit `keep` / `OWNER-AUTHORIZED` call room grant, and `hand_over` rejects agent callers.
- **I4 (Bounded persistence).** Call rooms persist to `registry/calls.json` with `0600` permissions, bounded room/entry counts, and bounded prompt envelopes.

## Dependencies

`lico-claude-record`, `lico-core`, `lico-driver`, `lico-host-guard`, `lico-text`, `lico-util`, `serde_json`, `std`. Zero dependency on `lico-host`.

## Versioning

`0.0.13` (`Cargo.toml` and `RECEIPT.json`): what the person writes reaches a turn that runs (`Link::join_input`, `Program::make_way`), and what another session writes does unless that turn already answers a session (M31-P07u). 0.0.12: `[auto-allowed] ...` is a tool line in a conversation that is continued (M31-P07s). 0.0.11: `input::interrupt` ends the turn that runs in a session (M31-P07r). 0.0.10: the words of `input::carry_on` also fit a program that was started again to give its memory back (M31-P07p). 0.0.9: `input::send_with_attachments` gives Claude up to four pictures with one message, in their order; it refused more than one (M31-P07o). 0.0.8: `input::carry_on` added, the notice to a session whose turn a new version of the host cut (M31-P07l). 0.0.7: `CallsHost::talk_allowed` added, `false` unless the host says otherwise: a `send` and a `history` go through with no question while the person's setting `agent_talk` allows it, and a Call Room does not become the person's own by it (M31-P07j). 0.0.6 (M29-P21): the title of a Call Room and the note of a connection join their parts with a slash (`A / B`, `connected @B / owner-authorized`); the middle dot is written nowhere. 0.0.5 (M29-P20): an input or a leading mention of the person in a session whose tab was dismissed makes it a tab again through `lico_core::core::open_tab`, so the session stands last in the list.

## Tests

Unit tests across `transfer`, `continuation`, `call_room::ops`, `calls`, `pending`, `mention`, and `history`, plus public contract tests in `tests/contract.rs`.

## Changes

0.0.42: `Origin::Host` notices (and waiting `[from lico |` notices in `gives`) join running turns even when `peer_turn.answers_a_session()` is true without setting `turn.own`, and `flush_deferred` hoists `s.resting` before its loop so every deferred reply flushed while resting uses `join_input` (M33-P99).

0.0.40: `transfer::send` and `transfer_words::kind_word` accept `kind == "broadcast"` (`broadcast` header tag), skip `before_peer_deliver`/`after_peer_deliver` Call Room and `peer_turn` hooks, and queue cleanly (`held`) on busy recipients via `PeerReply`/`PeerReplySession` origin without triggering Call Rooms or inline-mention fan-out (M33-P74).

0.0.39: added `ResolvedImages` and `CallsHost::resolve_image_tokens` hook called before the session lock on `Origin::Person` inputs so inline `[image_NNNNNNNN]` tokens expand on the wire (and optionally attach fitted `local_images` for vision-enabled `local` sessions) while keeping clean `[image_NNNNNNNN]` tokens in transcripts and preserving legacy CLI `attachments` (M33-P65).

0.0.38: added `transfer::hand_over_full` (`full: true`) to export full conversation text from Lico's session log (`continuation::build`, with earlier context IDs noted) as a handoff file for `claude`, `agy`, `codex`, and `local` sessions while keeping `transfer::hand_over` M25-P09 defaults unchanged (M33-P64).

0.0.37: agy goes on in its conversation: the words of the hand-over say "a short context", that the earlier requests above are done, and never that work was stopped; a swarm that goes on is not told to add its workers again. While the conversation is made short agy gets no input but the answer to a question of its own, and a `/compact` is never that answer. `input::changed_in_a_turn`: what waited goes into the turn that is open, and what another session asked behind it. `continuation::smooth::rests`: work in the background is no hindrance for agy, also in a turn that only waits for it. The words leave out what agy says to its own shortening (`[after the summary]`, `⚠ agent executor error`). What waits is given when the conversation is short, or when the program was started again, as it was written: into one row, with a turn of its own for a `/compact` and for what another session asked, answered or wrote after its question, and never as the answer to a question that came after it. A picture is refused as `busy` while the conversation is made short. `interrupt` stops the `/compact` also when no turn is open (M36-P08).

0.0.36: `handoff::unfinished` and `handoff::unfinished_since` (`handoff::Interrupted`) detect unfinished work at the tail of a session record (a failed or refused turn before any completed/stopped turn, or an unanswered person message, peer reply, peer turn, or non-opening host notice) while honoring explicit `[turn stopped]` / `[turn interrupted]`; `Handoff::failed` carries this into `handoff::words` so `Way::Press` and `Way::Pressed` immediately resume unfinished work (and `Way::Press` with ended background tasks resumes without contradicting itself) while clean idle sessions keep the 3-line summary and wait; `handoff::whole` filters raw host status/failure notes (`[account issue]`, `[turn failed]`, `[turn stopped]`, `[turn interrupted]`, `[error]`, `[input refused]`) and collapses consecutive identical program lines so repeated billing/auth failures do not crowd out real work context.

0.0.35: `handoff::Way` says how a new context came about (pressed and begun anew, pressed in the program that stays, by itself, or given to another), and the words name only what really ended; `input::unseen` counts the inputs that the program that stayed has in its own line, and `input::hand_over` does not give it those again. While it is not known whether a program has emptied its conversation it is given one input at a time and no `/compact` (`peer_reply::one_at_a_time`), and `input::turn_ended` gives it the next. `Handoff::lost`: the words are for a program that is started later, which has nothing of the work that ran. `handoff::since_then` gives what was said after the words were made: the newest sayings of the program and those of the person each have a room of their own, message by message, and a notice of the host counts as one, but for the words that began a conversation. The words that open a new conversation are asked for (`hooks::opening`) when an input is given, not before, and count as given when it was taken (M36-P02).

0.0.34: an input to a session whose program is being changed waits, also with the generation before the change, and a picture is refused as `busy`; `input::changed` hands over all that waited, or keeps it for the next start; `input::started`; `call_room::goes_on_in` moves the calls of a session to the one that goes on with its work, with what the person had allowed for it and nothing more; a session that the person closes during the change takes no input and starts later with none of what waited; a session that is made for another one takes no input (`unknown_session`), and one whose change was asked for does not go on by itself (`continuation::smooth`); no loop holds the list of the sessions while it works on them; `input::again` asks the parts (`hooks::sends_again`) before it sends, so that a hand-over stands in front whichever way the program was started; the words of a hand-over say of Claude and agy that a background command may still run; `input::send_led` is gone (M36-P01).

0.0.33: `handoff::recent` tells a conversation that goes on by itself about 4,000 tokens of its last sayings (it was 20,000), for the folder is the same and holds the work; the last words of the person are always among them, also when other sessions wrote more than that since (M33-P57).

0.0.32: `Handoff::given`: the words for a session that was off and goes on in an empty context with the work another session gives it; they stand before that message (M33-P51).

0.0.31: built for Windows: whether a path is a whole one is asked of `lico-os` (M34).

0.0.30: a reply of another session reaches an agent that only waits for its own work at once, where it waited for the end of the turn (M33-P47).

0.0.28: `continuation::handoff` names what a change ended although the person did not (`Handoff::{ended, goal, swarm}`): the background work that is started again, the goal in the words of another program, and the swarm of agy, whose words begin with `/swarm` (`Swarm`, `asked_for_a_swarm`, `leads`); `input::send_led` sends a text whose first word is a command of the program (M33-P40). `Handoff::cut` with `by_itself`: the work was stopped between two steps, and the words say that it goes on (M33-P41).

0.0.27: `peer_reply::flush_deferred` gives the program of a driver what was held back at every end of a turn, also when another input is there already, and loses nothing when its line is full. The answer of `transfer.send` and of the tool `send` has `held` when the text waits for the end of a turn (`transfer_words::HELD`) (M33-P43).

0.0.26: long texts and histories are kept in the project they came from, their heads name both folders, and the notice says that such a file is not removed by itself (`project_of`, `folder_of`) (M33-P30).

0.0.25: `continuation::smooth` lets a session of Claude or Codex go on by itself while something runs in its background, `Handoff::tasks` names what goes on, and `handoff::output_of` finds where a task writes its output (M33-P24).

0.0.24: `resolve_agent_target` finds a session by what a header of the host shows of it (`s1234567`, `NAME (s1234567)`), and says `several_sessions` when more than one is meant (M33-P22).

0.0.23: `continuation::smooth` says when a conversation goes on by itself, `handoff::recent` gives the last 20,000 tokens of it, and `input` keeps what is written during the change and hands it to the new program (M33-P17).

0.0.22: The note `[person]` ends what was said by another one, for the hand-over and for the context of a mention (M33-P15).

0.0.21: What a session sends to another one is recorded in its own history (`transfer::note_sent`), and the program is told under an answer of another session that its next words are read by the person only (`transfer_words::ONLY_THE_PERSON`) (M33-P14).

0.0.20: A message that was allowed before the person hung up and written after it stays in the call and no longer opens it again (M33-P11).

0.0.19: `continuation::naming::session_name`: the name of a session that has none, learnt from the names the person gave the others; `Handoff::moved`: the words when the work goes on in another program; `Last::fit` shortens them for a small model (M33-P09).

0.0.18: How often sessions write to each other has no limit: `MAX_HOPS`, `MAX_CALL_ROUNDS`, `chain_depth` and `call_round_limit` are gone, the steps and the rounds are only counted. `call_room::refuse_hung_up`: after a hang-up or a close no agent opens the exchange again, only the person (M33-P08).

0.0.17: `input::notice`: the host says something of its own to a session, under a head line that names what it is about (M31-P10).

0.0.16: `history` takes `before`, the number of a record, and says when older ones are not shown; an input to a session at rest leaves no turn waiting; an answer is delivered to each session whose question its turn took, and two questions of one session get two answers (M31-P07y).

0.0.15: `input::again` sends once more what waited for a program that was started again; `pending::unasked`: every request of a session goes through without a question unless the person wants to be asked (M31-P07x).

0.0.14: `continuation::handoff`: the words that a new context of the same session begins with; `/compact` waits for the end of the turn (M31-P07v).
