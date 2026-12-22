# M30-P02 Plan: The chats kept on a computer are cards, and a card opens the chat again

- Status: done
- Version: 1.0.1
- Branch: `phase/M30-P02-chats-kept-there`
- Base: `main` (`d106329`, `lico 0.10.0`)
- Target release: `0.10.1`
- Approved: OD-239 = A (2026-12-23), the milestone M30; this is its second phase. Step S7: OD-240 = B (2026-12-23)

## Problem

Since M30-P01 the record of a Local LLM chat over ssh is a file in the home of the other computer. Two things are missing. A Local LLM chat is in no list: the Chats tab shows Claude, Codex and agy conversations only, so a chat is found by its tab alone, and a chat whose tab is gone (its session was deleted while the other computer did not answer, or it was made from a second computer of the same person) is found by nothing. And a second computer cannot open it: it knows neither the model server nor the model, which the record does not hold.

## What is built

1. **`lico-ssh` 0.0.5.** The far end of the held record also writes a small note beside the record when it is told one (`<session>.about`, `0600`, at most 2 KiB, written whole under another name and then renamed): the title, the model server address of that computer (a loopback address), the kind of its interface, the model, the size of its window, and the folder. A new bounded call, `ssh_record::list`, names the records kept there for a folder: at most 500, the newest first, each with its size, the time of its last change, its note, and the first words the person said (read from the first 64 KiB of the record) for a record with no title. It takes no lock. The removal of a record removes its note.
2. **`lico-chats` 0.0.2.** The list of the chats of another computer (`chat.list` with `ssh_host`) has the Local LLM chats kept there as items of the provider `local`: the number of the conversation is the name of the record, the title is the one of the note or else the first words, and an item whose session this host has names it as open.
3. **`lico-local` 0.0.9.** `Surface::earlier(messages)`: what the record held when the session started, given to the host once, so that a session opened from a record can show its lines.
4. **The host.** `session.create` of the kind `local` with `ssh_host` and `resume_id` and no model server opens the chat kept there: the model server and the model are read from the note, the record of the session is the one named, and a name with no record is refused with `record_not_found` (no empty record is made). The lines of the record are shown in the new tab: the last turns, as a conversation of Claude or Codex opened from its card shows them. A session of this host keeps writing the note when it starts.
5. **The window.** A card of a Local LLM chat in the Chats tab of a folder of another computer (the chip picture). A click goes to its tab when this host has one, and otherwise opens it.
6. **The command line.** `lico chat list --ssh-host HOST --cwd DIR` lists them; `lico session create --kind local --ssh-host HOST --resume-id NAME` opens one.

## Personal data and security

- The note holds no word of the conversation but its title (which the person or the first words gave), and facts of that computer: a loopback address, a model name, a folder. No key. It is owner-only like the record and is refused when it is a link, not a regular file, or open to others.
- What the note says is not trusted: the address must be a loopback address, the interface one of the known two, the model and the folder of the shapes every `session.create` request is held to. A note that fails is treated as missing, and the chat then cannot be opened from a second computer (it says so) but is still listed.
- The list is bounded: 500 records, 2 KiB of a note, 200 characters of first words, 512 KiB of answer, 20 s.
- Attacker's view: a record name from the list is checked on this side before it is used (the shape of a session number); the list reads only regular files of that user in the one folder, never through a link.

## Out of scope

- The chats of Local LLM sessions of this computer in Chats (they are not kept on another computer).
- The word search (M30-P03).
- The host's log of shown lines (the card OD-240; when its answer is B it becomes one more step of this phase or a phase of its own).
- Deleting a kept chat from its card.

## Checked by

| Criterion | Checked by |
|---|---|
| The note is written owner-only beside the record and replaced whole; the list names the records of a folder, newest first, with note and first words, within its bounds; a link and a loose note are left out; the removal takes the note | `components/ssh/src/ssh_kept_tests.rs` |
| The list of another computer has the kept chats as `local` items, an open one named | `components/chats` unit test with the stand-in `ssh` |
| `Surface::earlier` is given the loaded messages once at the start | `components/local/tests/record_place.rs` |
| A second host opens the chat that the first made: the model server from the note, the lines of the record in the tab, the next turn goes on with the earlier ones; a name with no record is refused and makes nothing | `src/host/hostd/src/local/tests.rs`, `tests/test_local_ssh_window.py` |
| The card in a real window, and a click that opens it | `tests/test_local_ssh_window.py`, picture kept |
| The real shared server: note and list with scratch records, and a second private host that opens the chat of a first one | real measure, kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

What the owner can look at after this version: the Chats tab while the left side shows a folder of the other computer lists the Local LLM chats kept there; a click on one opens it with its earlier lines. The pictures of the window test are kept in the scratch folder of this phase.

## Progress

- [x] S0 the reading of the list, the card and the seeding code; the design above
- [x] S1 `lico-ssh`: the note, the list
- [x] S2 `lico-chats`: the kept chats in the list of another computer; the protocol
- [x] S3 `lico-local`: `earlier`; the host: open from a record, the lines, the refusal
- [x] S4 the window and the command line
- [x] S5 tests with a real host and window, red runs, the real measure
- [x] S7 (the owner's answer B to the card OD-240) no file of this computer holds a line of such a chat: the lines in memory, the conversation shown again from the record with its times, the log of an earlier version removed
- [x] S6 version, documents, receipts, gate, report

## Step S7: the owner's answer B to the card OD-240

His answer of 2026-12-23: for a Local LLM chat over ssh no log of shown lines is kept on this computer; when the chat is opened its lines are made from the record on the other computer; the log already kept here for such a chat is removed after the lines were shown from the record once. Claude and Codex sessions over ssh keep their log here.

1. **`lico-core` 0.0.10.** The log of a session can be kept in memory (`Session::lines_in_memory`): what it had in files is read into memory, every file of it is removed with its times file, and nothing is written from then on. Readers (history, times, search, the window) are answered the same way. Bounded: 16 MiB for one session, the oldest lines go first.
2. **`lico-convo` 0.1.3, `lico-local` 0.0.9.** A line of the record may say when it was said (`"at"`); a record in a place is written with it, and `Surface::earlier` is given the times.
3. **`lico-chats` 0.0.2.** `show_whole`: every saying and every line of a conversation that no file of this computer keeps.
4. **The host.** A start over ssh keeps the lines in memory from its first line. After a restart of the host the tab says where the conversation is; the next start shows it whole from the record, with its times. A log an earlier version kept goes at the first start that read the record there with the conversation in it, and stays while that computer does not answer or the record there is another conversation.

Checked by: `components/core/src/log_tests.rs`, `components/convo/tests/contract.rs`, `components/local/tests/record_place.rs`, `components/chats/src/chats/seed.rs`, `src/host/hostd/src/local/kept_lines_tests.rs`, `tests/test_local_ssh_window.py` (pictures kept), nine red runs, and the real measure.

## What the work changed

- The list is a module of its own, `lico_ssh::ssh_kept` (`list`, `one_of`), not `ssh_record::list`; the answer of one list is bounded at 2 MiB, not 512 KiB (500 records with a note of 2 KiB each do not fit into 512 KiB).
- The command line opens a chat with `--resume NAME` (the option the other kinds already have), not `--resume-id`.
- A session that made its own record is told the name of that record after its first start, and later starts open it without making one: a record deleted from elsewhere is `record_not_found` and not an empty new conversation.
- The lines of a record opened from its card were first shown as the last turns only; with S7 no other place keeps them, so the whole conversation is shown.
- Step S7 was added by the owner's answer to the card OD-240.
- Two causes of tests that failed now and then were found on the way and repaired (the report says how).
