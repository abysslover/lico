# lico-bots 0.0.4 - specification

Written for: `lico-bots 0.0.1` (M28-P04). The code is the three modules that lived in the host library as `bots`, `bot_memory` and `bot_cli`, moved verbatim with their 49 unit tests (`bots` 27, `bot_memory` 14, `bot_cli` 8). One assertion of one test, the one that reads `slash::ask_text`, went to the host as a test of its own (`slash_tests`).

## Purpose

Keep the record of the pinned Bots of this machine (one for each work directory, an address made once and never reused or changed by a move, the former folders of a moved Bot), the memory note of a Bot (one text, written whole), the words of the start note that tells a program it is a Bot, and build the request of `lico bot ...` from the arguments. It owns no session, no socket and no operation of the host: the operations that make, resume and keep alive the sessions (`ipc/bots_*.rs`) call it.

## API

The three modules are `pub`; the names a caller outside the component may name are below (SEEN IN CODE: the names the host used on the day of the move; `tests/contract.rs` names the main ones). Anything else in a module is the component's own.

| Module | Names | Meaning |
|---|---|---|
| `bots` | `Bot`, `Pinning`; `load`, `add`, `remove`, `of_dir`, `of_session`, `set_dir`, `restore`, `move_record`, `forget_session`, `set_paused`, `find`, `annotate`, `unpinned`, `pinning`, `valid_text`, `valid_id`, `address`, `parse_address`, `path_address`, `parse_path_address`, `memory_address`, `parse_memory_address`, `note_for`, `note_for_agy`, `wait_ms`, `due`, `stayed_up`, `pace`; `ID_LEN`, `MAX_BOTS`, `MAX_FORMER`, `STABLE_MS` | the record `bots.json`, the addresses (`lico://bot/<id>` and `lico://bots/<path>`), the rules of a pin and of a move, and the pace at which a lost Bot is brought back |
| `bot_memory` | `Meta`, `Note`, `Saved`; `meta`, `read`, `write`, `check`, `words`, `ago`; `MAX_BYTES`, `CONDENSE_BYTES` | the note of a Bot, its version before, and the line that says what the note is |
| `bot_cli` | `request`, `finish` | the request of the command line from its arguments, and the printing of a reply |

## Invariants

All of them are what the 49 unit tests pin today and none changes with the move.

1. **The record is private and replaced atomically** (`bots.json`, 0600); a record that cannot be read is said once and is never replaced by an empty one: `load` is an error then and every operation that changes the record refuses.
2. **One Bot for each work directory**, with an address of twelve lowercase hex digits made once, never reused and not changed by a move of the folder; the place the person sees is the path (`lico://bots/<path>`).
3. **A moved Bot keeps its former folders** (newest first, at most `MAX_FORMER`, none twice, never the folder it is in), so the conversations held there are still its own.
4. **A note is written whole** with the version before it kept, within `MAX_BYTES`; a write of the very text changes nothing; a temporary file left by a crash never leaks into the next note; an id that is not twelve hex digits names no file.
5. **A pin and the places it came from**: an unpin takes the session back where it was, and a folder that is gone is the Bots place.
6. **The request of a command takes the flags it knows, each once**, and a usage error is returned, not printed.
7. **The record read is the record on the disk** (0.0.2, M28-P09): `load` keeps its last read so that a status call does not read the file for every session, and answers from it only while the file is the one that was read (its inode, its size and the time of its last change, which no program can put back) and had been still for more than two seconds when it was read. A file system counts time in steps, so a record written twice within one step has one time for two contents; 0.0.1 kept its read by the modification time and the size and answered such a record, or one whose time a program had put back, with the record of before (SEEN: a test failed 12 times in 200 runs for this reason). Two unit tests pin it.

## Errors

`Result<_, String>` for the load of the record, `Result<_, &'static str>` (the protocol codes, for example `settings_failed`) for the writes and the request; nothing new crosses the boundary and no function panics on input from outside.

## Dependencies

`serde_json` 1.0.154 and the standard library. No other component and no module of the host (SEEN: `bots` names `bot_memory` only; a test of the host pins the head of a note update against `slash`).

## Versioning

Adding a name is a patch, and so is a repair that makes a function do what an invariant above says (0.0.2: invariant 7). Changing the format of `bots.json` or of a note, a limit, or what a function returns for an input it already accepted is a minor and needs the owner's word. The host pins the version in its manifest and takes a new one on purpose.

## Contract tests

`tests/contract.rs` has six tests: the names the host uses with their shapes, the owner-only record and a pin in and out with one Bot for each directory, the unreadable record that is never replaced, the address rule, the note written whole with its version before, and the request of a command. The behaviour behind the names is pinned by the 49 unit tests that live with their module.

## Changes

0.0.4: `AGY_NOTE_HEAD`: how a note to `agy` begins, for the note of the Dashboard too (M31-P15).
