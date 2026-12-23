# M30-P10 Report: What a person is told before a chat that another computer also opened is deleted

- Status: done (2026-12-23, `lico 0.10.9`)
- Version: 1.0.0
- Plan: [M30-P10 plan](../../../plans/202612/20261223/20261223_20_M30-P10_told_before_a_shared_chat_is_deleted_plan.md) (1.1.0)
- Branch: `phase/M30-P10-told-before-a-shared-chat-is-deleted`
- Base: `main` (`4051533`, `lico 0.10.8`)
- Asked by: the owner's word of 2026-12-23 after the close of M30 (improve what was not done and the limits, then go on); the report of M30-P02 and the milestone note named the limit.

## What a person sees

A Local LLM chat over ssh is kept in the home of the computer where its work is done, so deleting it removes it for every computer of the person that opened it. Three things changed in the window:

1. **The question says it.** `Delete "NAME"? This cannot be undone.` is followed by `Its conversation is kept on HOST. It is removed there, for every computer that opened it.` Every other question reads as before.
2. **A chat another Lico has open is not deleted.** After `Y` the question stays open with `Not done: another Lico has this conversation open right now; close it there, or try again in a minute.` Nothing changed here or there, and the other Lico goes on writing.
3. **A computer that does not answer is named.** The session goes here and the window says `Session deleted here. Its conversation stays on HOST: that computer did not answer.` The record is not removed behind that sentence later. The card of the chat stays in the Chats tab, no longer marked as open, and it can be opened and deleted when the computer is back.

Before `0.10.9` the window said `Session deleted.` in all three cases; in the second and third the record stayed, and the only word of it was a line in the host's own output half a minute later.

Pictures of the real window (a stand-in for `ssh`, two hosts): `screens/shared_delete_1_the_question_names_the_computer.png`, `screens/shared_delete_2_refused_while_another_lico_has_it_open.png`, `screens/shared_delete_3_deleted_here_and_said_to_stay_there.png` in the scratch folder. All three were looked at.

## What was built

| Where | What |
|---|---|
| `lico-ssh` 0.0.9, `ssh_record` | `held(shared, host, kind, name, wait_secs, secs)`: the far end takes the lock of the record, waiting at most `wait_secs` by the far system's own wait, and lets go at once. `Ok(false)` free, `Ok(true)` held for the whole wait, `record_not_found` (nothing is made), the refusals of `hold` for a record that is a link or open to others, `ssh_unreachable` within `secs`. Nothing is written or removed, and the holder loses nothing. |
| `lico-core` 0.0.13, `hooks`, `core` | `Part::before_purge`, empty by default. `session_purge_with` asks the parts under the lock first (`check_removal`, as before), then lets go of the lock and asks `before_purge`, then locks again and checks the generation again before anything is marked. A refusal leaves the session as it was. What a part says is a key of the answer. |
| Host, `local/kept_there` | The part of the record there. A session of its own that is not running is asked about (`held`, wait 2 s, bound 5 s): held is the refusal `record_held`; free or not there goes on; any other fault is `kept_there: {ssh_host, error}` in the answer, and the removal that follows a deletion is not made for that session. |
| Protocol, `v1.py` | The answer of `session.purge` may hold `kept_there` (`ssh_host`, `error`). |
| Window, `confirm` | The sentence of the question, the words for `record_held`, the line after a deletion whose record stays, and `chats_forget`: the Chats tab is made true from what the window knows, with no new list (the card of a removed conversation goes, the card of one that stays names no tab). |
| The manual, the changelog, the specifications of the two components | Say the three cases, the times and the limits. The title of the specification of `lico-core` said `0.0.11` since M30-P08 raised the component to `0.0.12`; it says `0.0.13` now. |

Not changed: the command line (it prints the answer of the host, the new key with it), where Claude and Codex write their conversations, the removal itself and its wait of 30 s. No record is moved or deleted without the person's own deletion (card OD-239).

## Verification

| What | Result | Where (scratch folder `00022_m30_p10_told_before_a_shared_chat_is_deleted`) |
|---|---|---|
| Unit tests of `lico-ssh`, the record | 9 passed (1 new) | `host_test_1.log` |
| Unit and contract tests of `lico-core` | 77 and 11 passed (1 contract test new, with a case added after the red runs) | `core_test_2.log` |
| Unit tests of the host, `local::` | 32 passed, 4 ignored (1 new, two hosts on one stand-in computer) | `host_test_2.log` |
| Unit tests of the window, the questions | 18 passed (3 new) | `gui_test_3.log` |
| The real window, two hosts | 8 tests of the file passed, 21.1 to 21.3 s (1 new); the three pictures | `window_test_5.log`, `window_test_6.log`, `checks_1.log` |
| Red runs: a rule broken once in the source, the tests must fail, the source put back byte for byte | 14 of 14 noticed in the third run (9 in the first, 13 in the second: see below) | `red.py`, `red_1.log`, `red_2.log`, `red_3.log` |
| The real shared server | see the next table | `measure_p10.py`, `measure_1.log` |
| The module graph | 98 modules, cycles 0, two-way pairs 0 | `checks_1.log` |
| Fan-out of the host's source files | over 100 suite files: 7 of 60; 21 to 100: 28; 20 or fewer: 25: as after M30-P08 and M30-P09 | `fanout_after_1.log` |
| The gate (`suite run --changed --receipts`) | 813 tests in 177 files on 5 workers, 813 passed; 12 skipped by receipt (the file of the window test of this phase, run just before with the same inputs, and 11 component tests); with `cargo xtask verify`; 170.5 s and the build of 46.5 s (27.4 s more for the test build); peak 1,128.0 MiB of the tests and 1,296.5 MiB of the build (limit 1,536 MiB); no test over its budget of 15 s | `gate_1.log` |

Red runs (third run):

| Broken | What failed |
|---|---|
| The parts are asked while the session is locked | the contract test of the deletion (1) |
| No part is asked before a deletion | the same (1) |
| A session that changed while the parts were asked is deleted all the same | the same (1; no test noticed in the first run) |
| The question about a record that is not there makes it | the test of `held` (1) |
| A record that another holds is said to be free | the same (1) |
| A conversation another Lico has open is deleted | the test of the host (1) |
| A record that was said to stay is removed when the computer answers | the same (1; no test noticed in the second run) |
| A computer that cannot say is taken for one that holds nothing | the same (1) |
| A session that runs here is asked about on the other computer | 2 tests of the host |
| The question of a deletion does not name the computer | 1 test of the window |
| A refusal for a held record is said as a code | 1 test of the window |
| A deletion whose record stays says only that the session is deleted | 1 test of the window |
| The card of a conversation that stays goes with the session | 1 test of the window |
| The card of a deleted session still names its tab | 1 test of the window |

The real measure (two hosts of their own on this machine with private sockets, state folders and homes; a real `ssh` to the shared server; one real turn each of the model server that runs there; the gate build of this tree, which printed `lico 0.10.8 (commit 4051533-dirty, ...)` because the version was raised after the measure):

| Step | Result |
|---|---|
| The first Lico makes the chat, says one thing and closes it; the second opens it by its name and holds it | opened in 1.17 s |
| The first is asked to delete it, three times | `{"error": "record_held", "ok": 0, "v": 1}` three times of three, 2.29 s each; the session of the first as it was (disconnected, the same generation); the record and the note there byte for byte as they were (SHA-256) |
| The second goes on after the refusals | one real turn, the model knew the word |
| The second lets go; the first deletes right after | `{"ok": 1, "session": ...}` in 0.29 s; the record and the note gone there 0.58 s after the answer |
| The second deletes its session of a record that is gone | ok in 0.29 s |
| Left on the shared server | nothing: 0 files in the folder of the kept chats, and the folders the measure made were removed (there was no Lico folder there before) |

Not measured on the real server: a computer that does not answer (the server cannot be made silent from here). That case is shown by the host test and the window test with the stand-in, and by the third picture.

## What the measures corrected

- **A just-closed session holds its record for a moment.** The first form of the question tried the lock without waiting, and the deletion right after a close was refused as "another Lico has it open", by the test of the host. The question waits there for a holder that is letting go (2 s at the most, by the far system's wait for the lock).
- **The picture showed a card that was not true.** After the deletion with a silent computer the card of the chat kept its green dot and its state line said `open`, of a tab that was gone. The window asked for the list again only when the tab was changed. Repaired in the window (`chats_forget`), with a unit test and a line of the window test; the picture was taken again and looked at.
- **Two of the red runs found tests that did not notice.** No test noticed that the generation is checked again after the parts were asked: a case was added. The stand-in computer was silent for everything, so a removal behind "it stays there" could not run and could not be seen: it is silent for the question only now, and the break is noticed.
- **My filter in the first red run selected no test of the host** (`local::kept_open` in place of `local::tests::kept_open`): four breaks were printed as "not noticed" with zero tests run. The script prints how many tests ran now.

## What the change selects, said openly

Measured before any code (`selection_1.log`): the kernel's hooks select 151 of the 209 files of the suite and the protocol's file 103; together with the other files of this phase 174. The window's sentence alone would have selected 73. The wider way was taken because a window that says `Session deleted.` of a conversation that is still there says something false, and the part that is asked today is asked under the lock of the session, for a close as for a deletion, so it cannot ask another computer. One hook in the kernel and one key in the protocol are the price. The version lines of two component manifests and the lock file then select nearly everything by themselves, which M30-P12 is planned to repair.

## Limits

- **Between the question and the removal** a second computer can still open the chat (well under a second on the real server). The removal then waits 30 s and gives up; the record stays with the session gone here, said only in the host's own output.
- **A session that runs here is not asked about**, and so neither is one that runs here with a lost connection.
- **The window offers nothing for a record that stayed**: the person opens its card when the computer is back and deletes it from there.
- **A refusal takes a little over two seconds** (2.29 s measured), the wait for a holder that is letting go; the window waits 8 s for the host.
- **A card removed by `chats_forget` comes back** if the removal there failed and the list is asked for again; it is then a card that can be opened.
- **The silent computer was not measured on the real server.**

## Next

M30-P11 (`0.10.10`): every stand-in program of a test is written through a child, with a rule that refuses a test that writes one itself. M30-P12 (`0.10.11`): the version line of a component's manifest selects the tests its sources select.
