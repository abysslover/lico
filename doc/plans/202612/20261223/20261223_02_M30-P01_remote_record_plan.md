# M30-P01 Plan: The record of a Local LLM chat over ssh is kept on that computer

- Status: done
- Version: 1.0.1
- Branch: `phase/M30-P01-remote-record`
- Base: `main` (`30f8433`, `lico 0.9.99`)
- Target release: `0.10.0` (the carry of the patch at 99)
- Approved: OD-239 = A (2026-12-23)

## Problem

A Local LLM session over ssh reaches a model server of another computer through a tunnel the host holds. The conversation itself (what the model must get back to go on) is written by the host of this computer into its own state folder (`registry/local/<session>.jsonl`). The owner's rule is that a conversation lives in the home of the computer where the work was done; Claude and Codex over ssh follow it, this record does not.

## What is built

1. **`lico-ssh` 0.0.4, module `ssh_record`.** One held connection per record. Its far end is a short `python3` script that Lico sends: it makes the folder `<state>/lico/kept/local` (`0700`) under the home there, opens `<session>.jsonl` (`0600`, never through a link, a regular file of that user only), takes an exclusive lock that the system frees when the script ends, answers with the bytes the file holds, and then serves three requests until its input closes: add bytes at the end (written and synced before the answer), cut the file to a length, and say the SHA-256 of the file. A request that is not answered within 10 s ends the connection. A separate, bounded call removes a record (refused while another holds its lock).
2. **`lico-convo` 0.1.2.** The record no longer assumes a file of this computer: `Store` is the place its bytes are kept (`load`, `cut`, `add`), `Convo::open_in(store)` opens a record in any place, and `Convo::open(path)` stays the file of this computer, with the same checks as before. The line format, the limits and the repair of a torn last line are the same code for both. Two new errors: `Held` (another program has the record) and `Away` (the place does not answer).
3. **`lico-local` 0.0.8.** `Begin.record` says where the record is: a file, or a place the host gives. `purge` removes a file; a place the host gave is removed by the host.
4. **The host.** For a session whose target has an ssh computer, `begin` opens the held record there and gives it as the place. A record of an earlier version that is still in the state folder of this computer is moved first: its bytes are added to the empty record there, the SHA-256 said by the other side is compared with the one of the file here, and only an equal one removes the file here; the session says in one line that its record was moved. When both exist, the one there is used and the one here is left alone and named in a line. Deleting the session removes the record there.
5. **Words for the person** when the session cannot start: the other computer does not answer; another Lico has this conversation open; the other computer has no `python3`; the record there is damaged or open to others.

## Personal data and security

- The conversation text now lies in the home of the other computer, readable by its owner and by an administrator of that computer. This is the cost the owner accepted (OD-239 A). The folder is `0700` and the file `0600`; a folder or file that is open to group or others, a link, or a file of another user is refused, never repaired silently.
- No key, no server address and no model name is in the record (unchanged format).
- The script is sent as an argument of the connection, runs with `python3 -I`, reads no file but the record, and takes the session number only in the shape the host makes (`s` and 16 hex digits); anything else is refused on this side before a connection is made.
- Attacker's view: a record name cannot leave the folder (shape check here, `O_NOFOLLOW` and a regular-file check there); a second writer cannot interleave lines (the lock); the answer of the other side is bounded (the record limit of 8 MiB plus a header) and a silent far end is cut off at 10 s.

## Out of scope

- Listing and opening the chats kept there from another computer (M30-P02), the word search (M30-P03).
- The host's own log of the lines a window showed (a card for the owner after this phase).
- One connection for both the tunnel and the record.

## Checked by

| Criterion | Checked by |
|---|---|
| The far end: folder and file modes, the bytes answered, add/cut/hash, a second holder refused, a link and a loose mode refused, a silent far end cut off, removal | `ssh_record_tests.rs` (the stand-in `ssh` of the component's tests runs the same script on this computer in a private home) |
| The record in a place: every contract test of the file runs against a place in memory as well; a place that fails an add leaves the record as it was | `components/convo/tests/contract.rs` |
| A Local LLM session with a place the host gives: the turns are written there, a stop and a start go on with them, purge leaves the place to the host | `components/local/tests/contract.rs` |
| A session over ssh in a real host and window: the record is under the home of the other computer and not in the state folder of this one; a restart of the host goes on with the conversation; a second host on the same record is refused in words; deleting the session removes it there | `tests/test_local_ssh_window.py` |
| A record of an earlier version is moved, compared, and removed here only after the comparison | `tests/test_local_ssh_window.py` |
| The same against the real shared server: a record written through the held connection, read back, removed (a scratch name, nothing left there) | real measure, kept in the scratch folder of this phase |
| The limits of the suite hold | `suite run --changed --receipts` |

## What the work changed in this plan (1.0.1)

- Four new errors of the record, not two: `Changed` (another program wrote to the record while the connection was lost) and `NoRoom` (the disk there is full) beside `Held` and `Away`.
- A connection that was lost is made again once at the next line. The length of the record must be the one this side knows; a last line that this side cannot know to be written is cut and written again; any other length ends the session's writing with `Changed`.
- The removal of a record waits for the lock (30 s when a session is deleted), because the far end of the session that is just ending lets go a moment later.
- The request that is not answered within 10 s: the far end is also asked a word every 20 s so that a connection that died is noticed, and it leaves by itself after 75 s of silence, which frees the lock.
- The record of a place in the component `lico-local` is tested in a file of its own (`tests/record_place.rs`), the contract file being near the size limit.

## Manual inspection

What the owner can look at: a Local LLM chat on the other computer after this version, the file under `~/.local/state/lico/kept/local/` there, and no file for it under `registry/local/` here. The pictures of the window test are kept in the scratch folder of this phase.

## Progress

- [x] S0 the measure of the other computer (read only) and the choice of the held connection with a lock
- [x] S1 `lico-ssh`: the held record and its far end
- [x] S2 `lico-convo`: the place; `lico-local`: the record in a place
- [x] S3 the host: the place for a session over ssh, the move of an earlier record, the removal
- [x] S4 the tests with a real host and window, the red runs, the real measure
- [x] S5 version, documents, receipts, gate, report

Report: [20261223_03_M30-P01_remote_record_report.md](../../../reports/202612/20261223/20261223_03_M30-P01_remote_record_report.md)
