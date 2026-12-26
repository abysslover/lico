# lico-claude-record 0.0.2: the specification

**Purpose.** The whole conversation of a Claude Code session, read from the program's own record and turned into the text a receiver reads: who said what and when, every tool call and its result whole, an image by its size, and what was left out said in the head by name and count, so that a shortened record never looks whole. It finds the one file of a session id under a home, reads it line by line with a bound, and never writes. It owns no account, no session and no policy: which home a session has is a question for the host's accounts (`claude_home` in the host).

The code is `provider_record` of the host library, moved with its tests (M28-P05d). The only change in the code is that the two `open` flags it used to define came down to `lico-util` (`flags`), and that `home_of`, the one name that reached the host's accounts, stayed in the host. It is the Claude one of the three readers that the owner's picture names: the reader of Codex's rollouts is `records::codex`, that of agy's store is `lico-agy-store`.

## Public API

| Name | Meaning |
|---|---|
| `READ_VERSIONS`, `versions_text()` | The program versions whose record layout this reader knows (`2.1.310`, `2.1.311`), and the words `2.1.310 and 2.1.311` for a refusal. A message of any other version refuses the whole read. |
| `locate(home, id) -> Result<File, Fault>` | The record file of the session `id` under `home`: `projects/*/<id>.jsonl`, exactly one match, a regular file, no link at any hop below the home; an id that is not a plain name (`lico_util::shape::valid_provider_session`) opens nothing. |
| `read(home, id, limit) -> Result<String, Fault>` | `locate`, then `render` of what was in the file when it was opened (a line the program is writing now is the cut-off one). A file over `MAX_RECORD` is `TooLarge`. |
| `render(reader, limit) -> Result<String, Fault>` | The text of a record: a head (what it is, the messages shown with their range, the compaction, `Not shown:` by name and count, `Skipped:`, the hidden characters removed) and the conversation, every word cleaned as an agent's text and indented by two spaces so that nothing in it can pass for a line of the host. A text that would come to more than `limit` is refused whole. |
| `next_line(reader, buf)`, `next_line_at(reader, buf, at)`, `Line::{Whole, Unended, Long, End}` | The line reader of a record: one line in memory; a line over `MAX_LINE` has its long strings cut as the host's own reader does (`lico_text::lines`), one that is too long even so is read past and counted. `next_line_at` also moves an offset past the line (a record is cut into pieces by the offset at which each line starts). |
| `Fault::{NotFound, Ambiguous, Format, TooLarge, Unreadable}` + `code()` | The refusals and the error names the host answers with (`record_not_found`, `record_ambiguous`, `record_format`, `too_large`, `busy`). |
| `MAX_LINE` (4 MiB), `MAX_RECORD` (1 GiB), `MAX_PROJECTS` (20,000) | The bounds. |
| `testing::{ID, T1, T2, T3, user, assistant, results, bytes, put}` | Feature `testing` only: the lines of a record as the program writes them and a record put in a home, for the host's transfer tests. |

## Invariants

- A record with one message of a version not in `READ_VERSIONS` is refused whole (`Format`), even with known ones after it.
- Two files of one id are `Ambiguous`, never chosen between; a link is not followed at the file, at the project folder or at `projects`; an id with a slash, a dot, a leading dash, a space, a non-ASCII character or more than 64 bytes opens nothing.
- What is not shown is counted by name in the head (`Not shown:`), at most 64 names with the rest as `other`; nothing is dropped without a count; a last line with no line end that does not parse is dropped with a marker.
- Every word of the conversation is cleaned (no escape sequence, no control or hidden character) and indented; a line of an agent never reads as a line of the host.
- A line over `MAX_LINE` is read past and counted, and the lines after it are read; 20,000 lines come out as a bounded text in a short time.
- Nothing is written; the file is opened without following a link and without waiting for a pipe.

## Dependencies

`lico-text` (cleaning, the bounded line reader), `lico-util` (the open flags, the shape check of an id, the size text) and `serde_json`. Nothing of the host.

## Versioning

A program version added to `READ_VERSIONS`, a change of what is shown, cut or said in the head, or of a bound, is a new version of the component; the host and the window pin `=0.0.2` (the path dependency and the receipt).

## Tests

The unit tests next to the code (the text, the head, the counts, the cut strings, the refusals, finding the file and the links, the line reader, 20,000 lines, two records of the real program 2.1.310 and 2.1.311 scrubbed, `fixtures/README.md` says how) and `tests/contract.rs` (through the public names). The tests that go through the host's transfer, and the one that pins `READ_VERSIONS` against the adapter's capabilities note, are host tests (`transfer/conversation_tests.rs`), because a test of a component reads nothing outside it.

## Changes

0.0.2: what Claude says to the person before a tool is shown; its thinking is counted, as before (M31-P07w).
