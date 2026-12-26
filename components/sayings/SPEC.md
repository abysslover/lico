# lico-sayings 0.0.3: the specification

**Purpose.** Decide, for a record of Claude Code or Codex, what a saying is: whose it is, what it says and when it was said; leave out what a program wrote for the person (the markup of a slash command and its output, a background task's notice, a teammate's relay, Orca's wake-up sentence typed into a terminal, and the prompts Codex writes for itself); and collect the sayings of a stream of lines with a byte bound that counts what it dropped. It reads one parsed line at a time and owns no file, session, account, socket or policy. It is written for the readers of the Chats list, the opening of a tab, the follower, the hand-over and the adapters of the records, which all ask the same question and must not give different answers.

The code is the three places of the host that held it (`injected.rs`; `claude_msg_text`, `codex_msg_text` and `is_codex_system_text` of `chats/mod.rs`; `Turn`, `Sayings` and `read_turns` of `chats/seed.rs`), moved without a change of behaviour (M28-P05e). Only visibility changed (`pub(crate)` and `pub(super)` are `pub`). The one thing it took from a neighbour, the time parser of `quota`, is `lico_util::time::parse_iso8601_ts` (`lico-util 0.0.4`).

## Public API

| Name | Meaning |
|---|---|
| `injected::orchestration_wakeup(text)` | Orca's wake-up sentence: `You have`, a number, ` orchestration message` (or `messages`), and whatever follows. Told by its shape, not by one wording; leading white space is allowed. |
| `injected::person_text(text) -> Option<String>` | The words of a user record that stand for the person, or `None`: program markup (`<local-command-`, `<task-notification>`, `<teammate-message`) and the wake-up sentence are not words; a command with words after its name is the line the person typed (`/orchestration fix the bug`); a command without words (`/model`) is a control and says nothing; any other text is returned as it is, not trimmed. |
| `injected::written_by_a_program(text) -> bool` | Whether a user record was written by a program whatever follows its beginning: the wake-up sentence, or program markup. The beginning of the record is enough, so a reader that holds only a part of a long record (the word search on another computer, M30-P09) can ask it. A command is not such a record: it may hold words of the person. |
| `injected::not_a_title_line(line) -> bool` | A line that can never be the title of a chat: a slash command, a line the host wrote (`[from session ...]`, `[a long line ...]`), program markup, the wake-up sentence. |
| `claude_msg_text(line, is_user) -> Option<String>` | The words of a Claude Code `user` or `assistant` line. A sidechain line (`isSidechain` true) and a meta line (`isMeta` true) say nothing; string content or the joined `text` blocks (a user line whose blocks are only tool results or pictures says nothing). Only a user line goes through `person_text`; an agent's answer is kept as it is. |
| `codex_msg_text(line) -> Option<(bool, String)>` | Whether (`true` = the person) and what a Codex `response_item` message of role `user` or `assistant` says: the text of `input_text`, `output_text` and `text` blocks (or a string content), joined with line feeds, with the text Codex wrote for itself left out of the person's side. Another role, another payload type and another line type say nothing. |
| `is_codex_system_text(text) -> bool` | Text Codex put in a user message for itself (`<environment_context>`, `<permissions instructions>`, `<user_instructions>`, `<INSTRUCTIONS>`, `# AGENTS.md instructions`) and the wake-up sentence, told by the beginning after white space. |
| `Turn = (bool, String, Option<u64>)` | One thing said: by the person (`true`) or the agent, what, and when (seconds since the epoch; `None` when the line has no readable `timestamp`). |
| `Sayings::{new(provider, limit), feed(&Value), finish(fallback), dropped}` | The collector. `new("claude", n)` reads Claude lines, any other provider name reads Codex lines; only the newest `limit` bytes of text are kept, the oldest sayings go first and are counted in `dropped`. `feed` takes one parsed line. `finish(fallback)` gives the sayings oldest first; with `fallback` a record with no message of its own is read from its events (`user_message`, `agent_message`), without it the events are never used. |
| `read_turns(provider, reader, fallback) -> Vec<Turn>` | `Sayings` over the lines of a reader, with no bound; a blank line and a line that is not JSON are passed over. |

The public names are exactly these.

## Invariants

- Only what stands for the person is judged. A user line is cleaned of what a program wrote; an agent's answer is kept whole, even when it quotes the markup or the wake-up sentence.
- A person's text is kept as typed: it is not trimmed and not changed.
- A line says nothing rather than something wrong: an unknown shape, a missing field and a value of another type are `None`, never a panic.
- A message and its event are two lines of one record that may fall on two sides of a look. The events are only a fallback (`fallback`), never added to the messages, so a thing said is not shown twice.
- The bound drops the oldest first and nothing is lost without a count (`dropped`).
- The time of a saying is the `timestamp` of its own line as `lico_util::time::parse_iso8601_ts` reads it; a line with none, or with an unreadable one, says `None`. Filling the gaps is the caller's work (the host does it for the opening of a tab).

## Dependencies

`lico-util` (the time parser) and `serde_json`. Nothing of the host; no thread, file or socket.

## Versioning

A change of what counts as a saying, of what is left out, or of what `Turn` holds is a new version. The host pins `=0.0.3` (the path dependency and the receipt). 0.0.2 (M30-P09): `injected::written_by_a_program` gives the rule of the start of a text by itself, for a text whose beginning is all that is at hand; what counts as a saying did not change. Adding a program to read is a new version and a new `provider` name.

## Tests

The unit tests next to the code (the markup, the commands and the wake-up sentence; a Claude message; the wake-up sentence as Codex system text; the transcript of a resumed Claude chat and of a resumed Codex chat; the time of each saying) and `tests/contract.rs` (a Claude line, a Codex message, the system text of Codex, the three names of `injected`, the order and the time of the sayings, the lines that are passed over, the fallback to events, the bound and its count). The tests that join a rule with the title of a chat (`derive_auto_title`) or with the tail of a record (`tail_of`) belong to the host.

## Changes

0.0.3: `claude_update`: what Claude says to the person before a tool comes in a block of the kind `thinking` and is a saying (M31-P07w).
