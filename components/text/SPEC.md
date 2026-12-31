# lico-text 0.0.7: the specification

**Purpose.** The text of what the programs say, before it is shown or kept: clean untrusted text of escape sequences and control and hidden characters, cut it on a character boundary, read a program's output line by line with a bound that names what it cut, and tell a line of an agent from a record of the host. It owns no file, no session, no socket and no policy of any program. Written for the three adapters (Claude, Codex, agy), which all read their program's output and all write the same kind of record; the rules belong to none of them.

The code is four modules of the host library that were already independent (`lines`, `marks`, `leads`, and the three functions `sanitize`, `strip`, `clip` that lived inside `codex.rs`), moved verbatim with their tests (M28-P05b). The only change in the text is that the names a neighbour needed (`strip`, `invisible`, `ignorable`, `RANGES`) are `pub`.

## Public API

| Name | Meaning |
|---|---|
| `sanitize(text)` | Remove terminal escape sequences (OSC, CSI, two-character escapes), control characters and characters that draw nothing or reorder text; a tab or a line break becomes a space (a record is one line). The two joiners stay (emoji sequences, Persian and Indic scripts). |
| `strip(text, keep_breaks)` | The same; with `keep_breaks` a tab and a line feed stay (text that a person reads and a session receives). |
| `clip(text, max)` | At most `max` bytes, cut back to a character boundary. |
| `lines::{read_line, lines, plain}` | Read a program's output one line at a time holding at most a limit. `read_line` gives `Next::{Whole, Over, Unended, End}`; `lines` gives `Line::{Text, Skipped}` of a stream; `plain` is the older reader of a child's plain text, which drops a line over the bound whole. |
| `lines::{CUT, HEAD, cut_info, split_cut, with_note, shown, has_cut, omitted_line}` | A JSON string that would take a line over the limit is cut to its first `HEAD` bytes and the count of bytes left out (`"head\u{1}15904"`): the line stays JSON. These read and show that mark. |
| `lines::{image_size, image_line}` | The one rule for the size of a base64 picture block (`[image 225.0 KiB]`, `... omitted]` when its data was cut). |
| `marks::{covers, opens, RANGES}` | The pinned (Unicode 15.0.0) table of format characters, nonspacing and enclosing marks and U+2800, and of the non-ASCII opening brackets and initial quotes. Both are data that was compared with the character database of that version; the unit tests hold their digests. |
| `leads::{TAG, reserved, agent_line, agent_record, defuse, agent_text, Cleaned, invisible, ignorable}` | A line of an agent that begins like a record of the host (`>> `, `$ `, `> `, a bracketed note) gets `[agent] ` in front, once, on a skeleton of the line with the invisible characters removed; a line that begins like the header of a message (`[from ...`, any bracket) gets a space; `agent_text` cleans a whole text and counts what it removed. |

## Invariants

- A cleaned text holds no escape sequence, no control character and no hidden or reordering character; clean text is not changed by a second cleaning. Nothing panics on any text, including one that stops inside a sequence.
- A clip never exceeds its bound and never cuts inside a character.
- A line that fits the limit comes back byte for byte; a line that does not is cut in its long strings and stays JSON, or comes back as `Over` with its length. A line is never dropped without a count.
- A line of an agent never reads as a record of the host: the decision is made on a skeleton (what draws nothing removed, leading white space removed), so it does not depend on a complete list of invisible characters; a lead is tagged once.

## Dependencies

`lico-util` (the size text, the `dropped` check of a character) and `serde_json`. Nothing of the host; no thread, file or socket.

## Versioning

A change of what is removed, cut or marked, or of a table, is a new version; the host and the window pin `=0.0.4` (the path dependency and the receipt). 0.0.7 (M33-P87): `voice` is a note of the host alongside `person`, so an agent's line that begins like `[voice]` is tagged. 0.0.6 (M36-P08): `not compacted` is a note of the host, so an agent's line that begins like it is tagged. 0.0.4 (M33-P14): `<<` is a lead of the host, of what a session sent to another one. 0.0.3 (M31-P07s): `auto-allowed` is a note of the host, so an agent's line that begins like it is tagged.

## Tests

The unit tests next to the code (the lines, the leads and their classes of hidden characters, the marks tables, the cleaning of a text) and `tests/contract.rs` (cleaning, clipping, the four ends of a stream, the cut string, a skipped line, the picture line, the marks, the tag and the defusing). The table of lines of provider text that the reference and the built program are also tested against (`tests/fixtures/provider_text.json`) is checked by the host (`lead_table_tests`), because a test of a component reads nothing outside it.
