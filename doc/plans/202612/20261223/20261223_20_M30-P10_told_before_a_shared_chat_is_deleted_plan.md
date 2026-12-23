# M30-P10 Plan: What a person is told before a chat that another computer also opened is deleted

- Status: done
- Version: 1.1.0
- Branch: `phase/M30-P10-told-before-a-shared-chat-is-deleted`
- Base: `main` (`4051533`, `lico 0.10.8`)
- Target release: `0.10.9`
- Approved: the owner's word of 2026-12-23 after the close of M30 (go on as recommended, improve what was not done and the limits, then go to the next step).

## Problem

A Local LLM chat whose work is done on another computer is kept in the home of that computer (M30-P01). Two computers with Lico can open the same conversation, one after the other. The report of M30-P02 names the limit: deleting such a chat on one computer deletes it for the other too.

Read in the code before this plan (`confirm.rs`, `core.rs`, `local/kept_there.rs`, `ssh_record.rs`), three things are wrong or missing:

1. **The question does not say it.** The window asks `Delete "NAME"? This cannot be undone.` and `Its record is removed for good.` Nothing says that the conversation is kept on another computer, and that it goes for every computer that opened it.
2. **A chat that another computer has open now is not deleted, and the person is told it was.** The session is forgotten here at once and the window says `Session deleted.` The removal of the record runs afterwards, waits 30 s for the record to be let go of, and gives up: the record stays, and the only word of it is one line in the host's own log. The chat then shows again as a card in the Chats tab.
3. **The same when that computer does not answer** at that moment: the session is gone here, the record stays there, and the window says `Session deleted.`

## What is built

1. **The question says where the conversation is and whom the deletion reaches.** For a Local LLM chat kept on another computer, the second line of the question is `Its conversation is kept on HOST: it is removed there, for every computer that opened it.` (with the words about a running turn before it, as today).
2. **A chat that another computer has open now is not deleted.** Before a session is deleted, and only when it is not running here (a session that runs here holds its record itself, so no other can), the host asks that computer whether the record is held. When it is, the deletion is refused with the word `record_held`, the session stays as it was, and the window says why: another Lico has it open right now; close it there, or try again in a minute (a connection that was lost lets go of the record after 75 s).
3. **A computer that does not answer is said.** The session is deleted here (a session of a computer that is gone for good must not become one that cannot be deleted), the answer of the deletion says that the record stays there (`kept_there`, with the name of the computer and the word of the cause), nothing is removed there afterwards, and the window says it in the line it shows after a deletion.
4. **The question is asked where nobody is kept waiting by a lock.** The kernel gets one hook, `before_purge`, asked with no lock held, after the parts that are asked under the lock agreed (the worktree question), so that nothing is asked of another computer for a deletion that is refused anyway. The far question has 5 s; the window waits 8 s for the host.

## Where the code goes, and what it selects

Measured before any code (`selection_1.log`): a change of the kernel's hooks selects 151 of the 209 files of the suite, the protocol's file 103, the record module of `lico-ssh` 15, the host's file of the record there 13, the window's file of the questions 35. The window's sentence alone would select 73 files with the files beside it; the refusal and the said outcome need the hook and one key of the answer, and select 174 together.

It was weighed whether the sentence alone would do, with the two silent cases named in it. It would not: a window that says `Session deleted.` of a conversation that is still there says something false, and a longer question does not make it true. The refusal cannot be given by the part that is asked today (`check_removal`): that one is asked under the lock of the session (asking another computer there would stall the status of every window for seconds), and it is asked for a close as well as for a deletion. A second registry in the host, beside the kernel's, only to keep the selection small, would be a way around the structure of M28. So the kernel gets the hook, and this phase runs the wide gate once. The adapter, the far question and the window's words do not pass through the kernel again when they change.

| Part | File | What |
|---|---|---|
| `lico-ssh` `0.0.9` | `ssh_record.rs` | `held(shared, host, kind, name, secs)`: the far end tries the lock without waiting and lets go at once; nothing is made, written or removed |
| `lico-core` `0.0.13` | `hooks.rs`, `core.rs` | `Part::before_purge`, asked by `session_purge_with` with no lock held; what the parts say is put in the answer |
| host | `local/kept_there.rs` | the part asks `held` for a session of its own that is not running; `record_held` refuses; another fault is `kept_there` and no removal after |
| protocol | `v1.py` | the answer of `session.purge` may hold `kept_there` (`ssh_host`, `error`) |
| window | `confirm.rs`, `row.rs` | the sentence of the question, the word for `record_held`, the line after a deletion whose record stays |
| command line | `lico session purge` | prints the answer of the host as it does today (the new key is in it) |

## What differs from the first design (1.1.0)

- **The far question waits for a holder that is letting go.** The first design tried the lock without waiting. A session that was closed a moment ago still holds its record for that moment, on this Lico and on another: the deletion right after a close was refused as "another Lico has it open". `held` takes the seconds it may wait (the far system's own wait for the lock, 2 s in the host; no clock is asked again and again) and a bound for the whole question (5 s). A refusal therefore takes a little over 2 s (measured: 2.29 s).
- **The words of the question** are two sentences: `Its conversation is kept on HOST. It is removed there, for every computer that opened it.`
- **Only the file of the questions changed in the window** (`confirm.rs`): the row already carried the computer of a session, so `row.rs` was not touched.
- **Found by the picture of the window and repaired here**: after a deletion whose record stays, the card of the chat in the Chats tab kept its green dot and the tab that was gone (the list is asked for again only when the tab is changed). The window now changes what it shows from what it knows, with no new list: the card of a removed conversation goes, the card of one that stays names no tab (`chats_forget`).
- **Found by the red runs and repaired here**: no test noticed that the generation is checked again after the parts were asked (a case was added to the contract test: a session brought back meanwhile stays), and the stand-in computer of the host test was silent for everything, so a removal behind the sentence "it stays there" could not be seen; it is silent for the question only now, as a computer that is back a moment later.
- **The protocol key is pinned by the window test** (the real answer of the host is checked against the schema, and four wrong shapes are refused), not by a test file of its own: a new test file would select the whole suite at its first run.
- **Not asked about**: a session that runs here (as designed), and so also one that runs here with a lost connection. Named in the limits.

## Personal data and security

- The far question opens the record as its holder does (a regular file of that user, closed to others, no link) and reads and writes nothing. It holds the lock for the time of one system call and lets go before it answers.
- The name of the record goes in the arguments as today (a session number or a name the far end gave, never a path, never words of the conversation).
- Nothing is removed on another computer before the deletion here is sure: the question only asks. The card OD-239 is kept (no record is moved or deleted without the person's own deletion).

## Steps

1. `lico-ssh`: the far word `held`, `ssh_record::held`, its test (held only under a holder, changes nothing, keeps the next holder out for no moment, the refusals, a silent computer within its time).
2. `lico-core`: `before_purge` in `Part` and `hooks`, `session_purge_with` asks it with no lock held; contract test (asked without the lock, a refusal leaves the session whole, a said key is in the answer, a refusal under the lock comes first).
3. Host: the part of the record there; unit tests with the stand-in computer (held by another: refused and nothing changed; free: deleted and removed there; silent computer: deleted here, `kept_there`, nothing removed after; a running session is not asked).
4. Protocol: `kept_there` in the answer of `session.purge`, with its test.
5. Window: the sentence, the word for `record_held`, the line after; unit tests and the window test with two hosts on one stand-in computer; the pictures are looked at.
6. Red runs: each rule broken once, the test that notices named.
7. Real measure on the shared server with two private hosts of this machine (one holds, the other deletes; then the first lets go): times, and everything removed there.
8. Documents (manual, specification of the components, changelog, milestone, `PLAN.md`), version `0.10.9`, gate, report, commit, publication.

## Acceptance

| # | What | Checked by |
|---|---|---|
| A1 | The question of a chat kept on another computer names that computer and says the deletion reaches every computer | window unit test, window test, picture |
| A2 | A chat held by another computer is not deleted: `record_held`, the session and the record are as before | host unit test, window test, real measure |
| A3 | After the other lets go, the same deletion removes the session and the record | host unit test, real measure |
| A4 | A silent computer: deleted here within 8 s, the answer and the window say that the record stays | host unit test, window unit test |
| A5 | A session that runs here is deleted without the far question | host unit test |
| A6 | The hook is asked with no lock held and after the refusals under the lock | kernel contract test |
| A7 | The question of every other session reads as before | window unit test |

## Manual inspection

The pictures of the window test (the question with the new line; the refusal; the line after a deletion whose record stays) under `private/scratch/202612/20261223/00022_m30_p10_told_before_a_shared_chat_is_deleted/screens/`, and the log of the real measure beside them.
