# M25-P34 Plan: Chats Cards For The Compressed Codex Conversations, That Work Like The Plain Ones

- Status: built and tested, local, not pushed (2026-12-01); open: the owner's hands-on check G3 with a real Codex program (approved by the owner's answer A to the dashboard card OD-178 of 2026-12-01: "Cards for all of them, and they work like plain ones: the list, the click that resumes the conversation in a terminal, the tab that shows what was said (read through the stream reader, read-only), and Continue in.... One phase, product 0.9.18."; the branch prefix `phase/M25-P34-` is taken from that answer, as the prefix of P33 was taken from the owner's "proceed")
- Version: 1.1.0 (this document's own version; the product is `0.9.18` since the last step, the owner's rule of 2026-11-28: every phase raises the patch by one)
- Branch: `phase/M25-P34-compressed-codex-cards` from `7ca4099` (the tip of M25-P20, P20f; local, nothing is pushed without the owner's word)
- Approved: OD-178 (2026-12-01T02:21:31+09:00)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P20](../../202611/20261128/20261128_11_M25-P20_records_of_the_programs_own_files_plan.md) (P20e/P20f: the compressed records of Codex are read by a decoder of our own, `records/zstd/`; the adapters and `session.continue` already reach them). This phase gives the **Chats list** the same reach.

## Why

The owner (2026-11-28): "네가 2000여개 codex 세션이 있다고 했는데 안 보이는 것 같은데;;" -- the survey found 2,427 Codex records on this machine, 2,365 of them `.jsonl.zst` (Codex compresses a record that has been cold for seven days), and the Chats list shows **62**: it looks only at `*.jsonl`. Continuing such a conversation in another program works since P20 (by its number), but the person cannot see or click it. The answer to OD-178 is to show all of them.

## What the owner will be able to do

1. See a card in **Chats** for every Codex conversation of the home, compressed or not (this machine: about 2,437 instead of 62), with its folder, its title (the first thing asked), its age and its number of turns, like any other card.
2. Click a compressed card: Lico resumes the conversation in a terminal exactly as for a plain one (`codex resume <id>`: Codex reads its own compressed record, and writes a plain one again when the conversation goes on, which then wins), and the tab opens with the end of what was said, read from the compressed record through the stream reader, read-only.
3. Choose **Continue in...** on such a card: unchanged since P20 (by conversation, from the compressed record).

## Design (the lead's defaults; the owner may change any)

- **D1 One list, one rule for the name.** A record of a Codex home is `rollout-<time>-<id>.jsonl` or the same with `.zst`. When both of one name exist the plain one is the record (Codex's own rule, as `records/codex.rs` has it); the compressed one is not listed twice. Claude has no compressed records: its listing is unchanged.
- **D2 The head of a compressed record is read through the stream.** `head_codex` opens the file, takes the first `MAX_CODEX_HEAD_BYTES` (512 KiB) **decoded**, and goes on as for a plain one (the first 60 lines, the folder, the id, the first question). Nothing is decoded into a file, nothing beyond the head is decoded, and the memory is the window of the frame plus a megabyte (`records/zstd/`). The heads are read one after the other by the one background thread of `prewarm`, which the owner asked for (fewer things in parallel).
- **D3 The turns of a compressed card** are counted through the stream with the same bounds as for a plain record (`MAX_BYTES` 8 MiB, here of **decoded** bytes, and `MAX_LINES`): a record over them has no count (`None`), never a wrong one. A compressed file that is itself over 8 MiB is over it decoded too, and is not opened.
- **D4 The tab of a resumed compressed card** takes the newest `MAX_SEED_BYTES` of what was said from the stream with the adapter that P20 made (`records::read`, which bounds the memory by the text kept): a record whose decoded length is over `MAX_SEED_DECODED` (256 MiB, about two seconds) shows nothing of the past (as a record that cannot be read does today) and says what is said from here on. A record of a version that was not measured is refused by name by the adapter and shows nothing of the past either; the program itself still resumes it.
- **D5 Nothing follows a compressed record.** The follower (`follow.rs`) goes on from a byte position of a plain file that another process holds; a compressed file is never held and has no such position. `locate_codex_file` stays plain only, so the follower cannot be pointed at a compressed file.
- **D6 What does not change.** The bounds of P20 (2 GiB decoded in the adapters, a window of 8 MiB), the cap of the index (`MAX_SCAN_FILES` 2,500: this machine has 2,437, so the list is near it and the oldest conversations will be left out as new ones are added, which the response already says with `left_out`; raising the cap is the owner's), the files of Codex (nothing is written, moved or deleted, nothing is decompressed to the disk), and the window.

## Steps

**P34a - the stream for the Chats list** (host, `records/`)
1. [x] (2026-12-01) `records/mod.rs`: a `pub(crate)` stream of the decoded bytes of a compressed record (`compressed_stream(source, limit)`), and `read_codex_bounded` (the adapter with a bound of its own), so that `chats/` reads a compressed record through the code that was measured, with no second decoder.

**P34b - the list** (`chats/index.rs`)
2. [x] (2026-12-01) `walk` takes the suffixes of the kind (Codex: `.jsonl` and `.jsonl.zst`); `list` drops a compressed file whose plain one is in the listing (D1).
3. [x] (2026-12-01) `head_codex` reads a compressed record's head through the stream (D2); the id comes from `session_meta`, else from the name without `.jsonl.zst`.

**P34c - the count and the tab**
4. [x] (2026-12-01) `chats/turns.rs`: `count` of a `.jsonl.zst` through the stream (D3).
5. [x] (2026-12-01) `chats/seed.rs`: when no plain record of the resumed id is found, the compressed one is read by the adapter (D4); the follower stays on plain files (D5).

**P34d - the check**
6. [x] (2026-12-01) Unit tests (at most 100 in the turn; each pins one relationship) with records made by the real `zstd` program where the format matters (`tests/fixtures/zstd/`), mutation checks on the new lines, the changed-files suite, a run on this machine: the numbers and the first listing time of the real home (read-only), then `~/bin/lico` rebuilt.
7. [x] (2026-12-01) Documents (`CHANGELOG`, the manual, the plan, the survey note), and the product `0.9.18` (`Cargo.lock`, `Cargo.toml` of the host, `README.md`, `tests/test_control_parity.py`, `tests/test_single_executable.py`).

## Acceptance

| Acceptance | Checked by |
|---|---|
| A home with compressed and plain records lists all of them, each once; a compressed record whose plain one exists is not listed twice | the unit tests of `chats/index.rs` with records made by the real `zstd` program |
| The folder, the id, the title and the sub-agent mark of a compressed record are those the plain record gives | the same tests: one record, both ways, equal |
| A compressed record that is cut off, is no zstd or is not a chat is a card of nothing (remembered, not opened again until it changes), never a crash and never a half card | the unit tests |
| The turns of a compressed record equal the count of its plain form; one over the bound has none | the unit tests |
| A resumed compressed card opens with the end of what was said, read-only; one over the decoded bound or of an unknown version opens without the past | the unit tests of `seed.rs` |
| The follower never reads a compressed file | the unit test of `locate_codex_file` |
| On this machine: the list shows the compressed conversations (counts and the first listing time are in the report; counts only, no text of any record) | `lico chats` / the Chats request on the real home, read-only, in a private copy of the control socket (never the owner's live host) |

## Personal data and security

- Read-only; nothing of a record's text is written to a second place (the index is in memory, as before). A file is opened once without following a link (`O_NOFOLLOW`, regular files only), as the plain ones are.
- The decoder is bounded in output and in window (P20f); a record that is not zstd, is cut off or is hostile is refused by name and the card is simply not made.
- Counts only in the report and the tests; fixtures use `/work/proj`.

## Manual inspection

The owner's own: the Chats tab shows the old Codex conversations; a click opens one and shows the end of it (G3, the real program and account).

## Not in this phase

- Raising `MAX_SCAN_FILES`, the 2 GiB bound of the adapters or the 8 MiB window (the owner's).
- Writing, moving or deleting any Codex record, or decompressing records into files (not approved by OD-178).
- Reading the whole record of every conversation at listing time (only the head, and the turns of the newest page).
- A pinned Bot for each directory (P21, P28, OD-176).

## Report

**What is built.** `records/mod.rs` gives the Chats list the stream of the decoder of P20f (`compressed_stream`) and the adapter with a bound of its own (`read_codex_bounded`): no second decoder. `chats/index.rs` walks `.jsonl` and `.jsonl.zst` for Codex (`Walk`, `plain_wins`), reads the head of a compressed record through the stream (`head_codex`, first 512 KiB decoded) and has `list_size` (cards, sub-agent records, left out) for `lico records chats [claude|codex]` (`records/check.rs`). `chats/turns.rs` counts the turns of a compressed record from the decoded bytes (`count_packed`: over 8 MiB or 100,000 lines, or any error, is no count). `chats/seed.rs` opens a resumed compressed card with the end of what was said (`packed_turns`, `MAX_SEED_DECODED` 256 MiB). The follower is untouched (`locate_codex_file` stays plain only, D5).

**On this machine** (the real home, read-only, `lico records chats`, counts only): Codex **1,693 cards** and 744 records of sub-agents (no card), 2,437 records in all, none left out of the index (cap 2,500: near it; raising it is the owner's), first listing **3.8 s** on one thread; before the phase the list showed 62. Claude gave 0 on this run (the profile keeps `projects` as a link, which the readers do not follow).

**Tests** (8 Rust and 1 Python written, at most 100 in the turn): `chats/index.rs` 3 (the list shows plain and compressed records once each and the plain one wins over its compressed twin; the folder, the id, the title and the sub-agent mark of a compressed record equal those of the plain one; a cut off, no-zstd or not-a-chat record is no card and is remembered) and one line more in the test of the suffixes; `chats/turns.rs` 1 (the turns of a compressed record equal those of its plain form, one over the bound has none); `chats/seed.rs` 2 (a resumed compressed card opens with the end of what was said; one over the decoded bound or of an unknown version opens without the past); `records/tests.rs` 1 (`lico records chats` counts); `records/zstd_tests.rs` 1 (the adapter's bound of its own); `tests/test_chats_compressed_codex.py` 1 (through the real host: list of four records, each conversation once, the broken one no card, a click resumes the compressed one and the tab shows its end). Suite: unit tests of `chats::` and `records::` 103 passed; cycle guard of the hubs unchanged (56).

**Mutation checks**: 15 mutants of the new lines (walk without the compressed suffix, Claude taking it, the plain one not winning or always dropped, the head read raw or unbounded, the turns read raw or with an ignored error or unbounded, the follower accepting `.zst`, the seed bound ignored or not wired, the adapter's limit ignored, the stream's limit ignored, the sub-agent count zero): **15 of 15 caught**, none needed a test of its own.

**Deviations and things to know.** `lico records chats` is not called `list` because an existing test fixes `["list"]` as a usage error (not weakened). The branch prefix was taken from the owner's answer A to OD-178. The decoder is bound by output and window; the head of each compressed record is a decode of at most 512 KiB, so the first listing is read-bound by the disk, not by the decoder. A compressed record is decoded again at every opening of its tab (no cache), at most 256 MiB, about two seconds. Not done: G3 with a real Codex program and account on a compressed card (the owner's); the acceptance run before any merge (the owner's word for publication stays).

