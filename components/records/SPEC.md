# lico-records 0.0.1: the specification

**Purpose.** Read a conversation that began outside Lico from the program's own record into one shape: what was said, by whom and when, with the versions of the program that wrote it, the folder it worked in and the title it gave; and refuse by name what was not measured. The three records are Claude Code's `<home>/projects/<project folder>/<id>.jsonl`, Codex's `<home>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl` (or the same compressed, `.jsonl.zst`) and agy's `<home>/.gemini/antigravity-cli/conversations/<id>.db`. It reads and never writes, and it owns no account, session, name or command. It is written for the hand-over of a conversation to a new session, the opening of a tab, the search of the conversations of a machine and the command that checks the lists of measured versions.

The code is the host's `records` module (`M25-P20`, `M25-P28c-5`, `M25-P28e`, `M25-P34`), moved without a change of behaviour (M28-P05f): the registry and the types (`lib.rs`), one adapter for each program (`claude.rs`, `codex.rs`, `agy.rs`), the reading of a record in pieces (`window.rs`), the deadline of a read (`until.rs`) and the lists of measured versions (`versions.rs`). Only visibility changed (what the host used is `pub`). The programs' readers it joins are components already: `lico-claude-record` (where the file is and how a line is read), `lico-agy-store` (the store of agy), `lico-zstd` (the decoder of compressed records), `lico-sayings` (what a saying is) and `lico-text` (the cleaning of text).

What stays in the host is what is the host's: the name a new session takes from a conversation (`records::name_of`, a policy of the host about titles) and the command that reads every conversation of a machine through the adapters and prints counts (`lico records check|chats`, which also asks the Chats list how many cards it shows).

## Public API

| Name | Meaning |
|---|---|
| `PROGRAMS` | The three programs read here: `claude`, `codex`, `agy`. |
| `MAX_RECORD` | The longest record file that is read: 2 GiB (the longest conversation measured on this machine is 1.07 GiB). A longer file is `TooLarge`. |
| `Said { user, text, at }` | One thing said: whose (`true` = the person), what, and when (seconds; `None` when the record gives no time). |
| `Found { program, id, versions, folder, title, said, left_out, skipped }` | A conversation as the program's record tells it: the versions of the program in the order they first appear (none for agy), the folder it worked in (absolute, plain) and the title it gave, when it did; what was said, oldest first, within the bound; how much older was not kept (`left_out`: sayings for Claude and Codex, steps of the store for agy); the lines of the record that did not parse or were too long (`skipped`). |
| `Refusal` | `NotFound`, `Ambiguous`, `Unreadable`, `TooLarge`, `Busy`, `UnknownVersion { program, version }`, `Layout { program, what }`, `Compressed`, `Empty`; `code()` is the error name the host answers with, `words()` the refusal in words with the program and the version in them; `From<lico_zstd::Fault>` says what the decoder named in these words. |
| `read(program, home, id, cap) -> Result<Found, Refusal>` | The registry: conversation `id` of `program` from its own home (for agy the home that holds `.gemini`), the newest `cap` bytes of what was said. An odd id or a program that is not one of the three is `NotFound`; a record that holds nothing said is `Empty`. |
| `read_codex_bounded(home, id, cap, limit)` | The Codex adapter with a bound `limit` on the bytes of the record (the file as it is, and the decoded bytes of a compressed one), for the opening of a tab, which bounds the time as well as the memory. |
| `to_records(&Found) -> (records, runs)` | The sayings as the lines of the file of a session's record and the recorded times: the person's lines marked `>> `, the program's tagged where one would pass for a line of the host, at most 400 lines of a saying and 4,096 bytes of a line, the rest said in one line; a saying with no time has none of its own. |
| `piece(program, home, id, k, cap, limit, size)`, `pieces(program, home, id, cap, limit, size, each)`, `PIECE_BYTES` | A record read in pieces of `size` bytes (`PIECE_BYTES` = 32 MiB for the host): piece `k` is the lines that start in `[k * size, (k + 1) * size)` of the record (decoded, for a compressed Codex one), so no saying is cut. `pieces` reads the whole record once and gives each piece to `each`; `piece` reads one (a seek to the byte before it; a decode up to it for a compressed record). A piece is judged on its own: Codex's version is asked of the first piece, Claude's of every message. Only Claude and Codex records are cut (agy keeps its conversation in a store). |
| `until(deadline) -> Until` | While the guard lives, the records read on this thread stop at `deadline`: the next read of the stream fails and the reader takes it for an unreadable record. The check is made once for each read of the buffer in front of the parser (64 KiB). The deadline is the thread's own, and the one that stood before comes back when the guard is dropped. |
| `versions::{CLAUDE, CODEX, AGY_USER_VERSION, AGY_STEPS, known(program, version)}` | The versions of Claude Code and Codex that were measured (24 and 28 strings) and the layout of agy's store that was measured (`user_version` 1 and the text that made the table of steps). |
| `testing` (feature `testing`) | `ID`, the lines of a record as the programs write them (`claude`, `meta`, `message`, `event`), `put` (a file with a private mode), `said`, `Scratch` (a folder under the temporary directory), `until_now` (the deadline of this thread). Never in the production build. |

The public names are exactly these. `plain`, `folder_of`, `title_of` and `open_regular` are private.

## Invariants

- **Pinned to what was measured.** A record written by a version of its program that is not in `versions` (every `user` and `assistant` line of Claude, every `session_meta` line of Codex, the first piece of a Codex record), a store of another layout, a link in place of a file, two files of one id and a file over `MAX_RECORD` are refused by name and nothing is guessed. A record that names no version is refused as `UnknownVersion` with an empty version.
- **Every file is opened once and never through a link.** The handle that was opened is the one that is checked. A plain Codex file and the compressed one of the same name are one record and the plain one is it (as Codex chooses); two places are `Ambiguous`.
- **Bounded.** A line over `MAX_LINE` is read past and counted in `skipped`; only the newest `cap` bytes of what was said are kept and the older are counted in `left_out`, so a record of a gigabyte is read in a bounded memory. A compressed record that decodes to more than the bound is `TooLarge` though its file is short.
- **A saying is what `lico-sayings` says it is**, so the Chats list, the opening of a tab, the follower and these readers agree. Claude's `ai-title` and `custom-title` lines give the title (the person's own beats the made one); the folder is the first one a record names.
- **A refusal of the decoder is told apart.** A compressed record that needs a dictionary or a window over the bound is `Compressed`; a file that is not one whole compressed record (cut, trailing bytes, not zstd) is `Unreadable`, never a shorter record.
- **A read that has passed its deadline fails**, as an unreadable record; a thread with no deadline reads as it always did, and nothing is shared with another thread.
- **Reads only.** Nothing is created, changed or removed; `lico records check` prints counts and names of versions only, never a text, a path or an id (it is the host's and has its own test).

## Dependencies

`lico-agy-store`, `lico-claude-record`, `lico-sayings`, `lico-text`, `lico-util` and `lico-zstd`, and `serde_json`. Nothing of the host; no socket and no thread of its own.

## Versioning

Adding a version of a program to `versions` is a patch of the component, after `lico records check` has read the conversations that carry it. A change of what a `Found` holds, of what is a saying, of what is refused or of what `to_records` makes is a new version. The host pins `=0.0.1` (the path dependency and the receipt).

## Tests

The unit tests next to the code (`tests.rs`: Claude, Codex and agy across the measured versions, the refusals by name, a record found by its id, the sayings as the lines of a file, the names of the refusals, a record over the bound; `window_tests.rs`: every way a line falls on the edge of a piece, against an oracle that counts the offsets and not the reader, for the three forms a record takes; `until_tests.rs`: the deadline; `zstd_tests.rs`: a record that the real `zstd` program compressed is the conversation of the plain one, the choice of the file, what a refusal of the decoder becomes for a record) and `tests/contract.rs` (the three programs in one shape, what is refused by name, the registry, the words of the refusals, `to_records`, a compressed record and the bound of a tab, the pieces, the deadline, the table of versions). The SHA-256 of what each frame decodes to needs the hash of the host and is the host's test, as are the name of a new session and the command `records check`.
