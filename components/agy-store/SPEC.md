# lico-agy-store 0.0.5: the specification

**Purpose.** Read the conversation store that `agy` keeps without the program and without a SQLite library: where the store of a session is, a page of its steps with the numbers Lico gives them, the times of steps, a follower that reads only what is new, the list the program keeps of its conversations, and the small cursor files of the scroll. It owns no session, no socket and no policy, and it never writes the store. It is the reader of one of the three programs (Claude, Codex, agy) whose own files Lico reads; the reader of Claude's files and that of Codex's are separate parts (M28-P05d).

The code is the host library's own module `agy_store` (`M25-P26`, the write-ahead log `M25-P32`), moved with its tests and its fixtures (M28-P05c). The one edge it had to the host, the shape check of a session id, moved down to `lico-util 0.0.2` (`shape::valid_provider_session`). Two methods of the SQLite record reader that only the unit tests call are now `#[cfg(test)]`.

## Public API

| Name | Meaning |
|---|---|
| `store_path(home, id) -> Option<PathBuf>` | `<home>/.gemini/antigravity-cli/conversations/<id>.db`; `None` for an id that is not a plain session id (never a path) |
| `transcript_path(home, id) -> Option<PathBuf>` | `<home>/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`, the steps of a conversation as the program writes them, one JSON object on each line; `None` as for `store_path` |
| `read_page(path, before, Limits) -> Result<Page, Refused>` | what the person and the program said, oldest first, in a page that ends below the step `before` (`None`: the newest page), within the `Limits` (things said, bytes of their text, steps looked at); `Page.next_before` asks for the page above, `Page.top` is the newest step of the newest page |
| `layout(path) -> Result<Layout, Refused>` | the `user_version` and the text of the table of steps, for a caller that compares both with what it knows |
| `times(path, lo, hi) -> Result<Vec<(idx, at)>, Refused>` | the time of every step in `lo..hi` that has one |
| `Reader::{new, read_after, newest, rest, signature}` | one store followed over time: what was said after a step (`Follow`; its `running` says that the last saying of the store was taken as it is though the program had not finished it, which happens only without `hold`; `left` is the newest unfinished one that was taken because a later saying stands after it; `cut` says that a bound took something from what was read), the newest step, and the size and time of the file and its log; the part of the log that was read is kept between calls |
| `Reader::whole(path)` | the same reader for whoever keeps what was said: the bounds of a step are `MAX_WHOLE`, not those of the window (`MAX_TEXT`) |
| `Reader::read_on(after, mark, limits, hold) -> Result<(Follow, u64), Refused>`, `Reader::is_at(reached, mark) -> Result<bool, Refused>` | `read_after` with the mark of the place where it ended: what a later reading that goes on from `reached` knows the store by (`is_at`). The mark is made of the number and the type of the last step and of the last saying (at the place or up to 200 steps below it) with the words of that saying, not of what a tool gave, which changes while the tool runs; and it holds which step was `left`, so that it is no longer the mark of the place once that step is finished. 0: nothing is there, or the last saying of the store was taken unfinished; `is_at` with 0 asks only for the place |
| `summaries(folder) -> Result<HashMap<id, Summary>, Refused>`, `Summary { title, folder, parent, sub }` | what `conversation_summaries.db` in the program's own folder says of every conversation: its title (else the first line of its preview, else empty), the folder of this computer it works in, the conversation that started it, and whether it is that of a sub-agent (the list says so, names a parent, or gives it a depth above 0) |
| `seq_of(idx, line, cursor)`, `idx_of(seq, cursor)`, `LINES` | the number of a line of the store as the window holds it (below zero, in the order of the conversation) and back to the step |
| `cursor::{dir_for, write, read, write_pos, read_pos, forget, sweep}` | the small private files beside a session's log that keep where the tail began and where a follower goes on from |
| `Said`, `Page`, `Limits`, `Layout`, `Follow`, `Refused`, `MAX_TEXT`, `MAX_WHOLE`, `NOTE_URI`, `NOTE_HEADER` | the values the above exchange |
| `testing::{PAGED, PAGED_SAID, OTHER, RUNNING, WALLED, LOG, MEASURED, LAYOUT, FORMAT, SUMMARIES}` (feature `testing`) | the stores `make-agy-fixtures` writes with the real SQLite library, and the list `fixtures/summaries.sql` makes with it, for the tests of whoever reads through the component; never in the production build |
| `testing::store(&[(type, status, words)]) -> Vec<u8>`, `testing::TOOL` (feature `testing`) | a store of these steps, one of each on a page of its own, written without the library; the type of a step of a tool |

`wal`, `sqlite` and `proto` are private.

## Invariants

- **I1** The store and its log are opened read-only and never changed; reading leaves no file beside them.
- **I2** Only a regular file of the asking user with no group or other permission bit is opened, never a link (`Refused("not_private")`, `Refused("not_a_file")`); the log beside it is held to the same rule; `summaries` alone also takes a file that others can read, because the program leaves its list so; a rollback journal with something in it is `being_written`.
- **I3** Every refusal is a named `Refused`: a file that is not SQLite, not UTF-8, of a page size that cannot be, cut in the middle of its tree, a tree that points back, a store of another shape (`columns`, `no_table`), a log that is not this file's (`wal_header`).
- **I4** Only the words of the person (step type 14) and of the program (type 15) are returned, never the output of a tool and never the thinking; the note the host puts into the words of the person (`NOTE_URI`) is cut out.
- **I5** A page holds at most the `Limits` asked; the pages above it, followed by `next_before`, give every saying once and in order.
- **I6** A store that a program is writing is read as that program sees it (the pages of the last committed transactions of the log win); the last saying of the store, when its status says it is still being written, is waited for (`hold`) and is not on the page the conversation is opened with. When it is taken without waiting that is told (`Follow.running`): it may be half of what will be said. One with a later saying after it is waited for by nobody, for a program that was ended leaves it so for ever: it is taken as it is, and a reading that goes on by its mark learns when it was finished after all.
- **I7** A text of one step longer than the bound is cut at a character boundary and says so (`cut`): `MAX_TEXT` (64 KiB) for the window, `MAX_WHOLE` (16 MiB) for `Reader::whole`, and then the page says it too (`Follow.cut`), also when a whole step is over the bound and is left out.
- **I8** The number of a line of the store is below zero, keeps the order of the conversation, names its step again (`idx_of(seq_of(..))`) and never overflows; only a step below the cursor has a line.
- **I9** A cursor file lives in a folder of mode 0700 and has mode 0600; an id that is not a plain name is never a file name; a file that holds anything but a positive number, or is a link, reads as nothing.
- **I10** The columns of the list are found by their names in the text that made the table; a row that has no value for a column that was added later has the default (nothing, 0), and so has a row over the bound of a payload for what is not in its page.

## Errors

`Refused(&'static str)`; nothing panics on a damaged file (the tests cut and change bytes of the fixtures).

## Dependencies

`lico-util` (the shape check of a session id), `lico-os`, `serde_json` (the folders of the list are a JSON list) and the standard library. Nothing of the host.

## Versioning

A change of what is read or refused, of a limit, of a number or of a name is a new version; the host pins `=0.0.1` (the path dependency and the receipt).

## Tests

The unit tests next to the code (the SQLite pages and records, the protobuf fields, the write-ahead log and its checksum chain, the cursor files; 32, and one that is ignored and counts the list of this computer) and `tests/contract.rs` (19: the path of a store, everything said in order, the limits and the pages above, the layout, the refusals, the private-file rule, no write, the times, a store with its log, the follower and a saying still being written, one that was left unfinished before a later one, the mark of a place, the bounds of the whole, the numbers of lines, the cursor files, the list of the conversations and its refusals). The tests of the host that read through the component (`records/tests.rs`: the adapter of agy's record) take the stores from `testing`. `make-agy-fixtures` (`tests/stage/src/bin/make_agy_fixtures.rs`) makes the stores with the real SQLite library via `lico_stage::agy_store`.

## Changes

0.0.5: `transcript_path`: where the program writes the steps of a conversation as they come (M36-P08).

0.0.4: `summaries`: the title, the folder and the parent of every conversation; `Follow.running`: the last saying was taken though it is not finished (M33-P52). `serde_json` is a dependency. Only the last saying of a store is waited for: before, one that a program had left unfinished held back everything after it. `Reader::{whole, read_on, is_at}`, `Follow.{left, cut}`, `MAX_WHOLE`.

0.0.2: `Reader::rest`: whether the newest step of a store is a finished saying of the program, and the words of it (M31-P07z).
