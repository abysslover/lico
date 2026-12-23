# M30-P06 Report: A chat kept on another computer is shown when its tab is looked at

- Status: done
- Version: 1.0.0
- Plan: [20261223_12_M30-P06_shown_when_looked_at_plan.md](../../../plans/202612/20261223/20261223_12_M30-P06_shown_when_looked_at_plan.md) (1.0.1)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P06-shown-when-looked-at`
- Base: `main` (`8a91191`, `lico 0.10.4`)
- Program version: `0.10.5`
- Approved: the owner's word of 2026-12-23 (go on as recommended, improve what was not done and the limits, then go to the next step)

## The limit this phase takes away

When M30 closed, one of its written limits was: after the host is started again, the tab of a Local LLM chat that is kept on another computer shows one line, and the conversation comes back only after the person types the next words or presses Ctrl+R. A person who opens the tab to read what was said sees nothing of it.

Now the tab that is looked at shows the conversation, with nothing typed.

## What changed

| Step | What | Where |
|---|---|---|
| S1 | `look`: reads a record on the other computer as it is. No lock is taken, and nothing is made, written or removed there. The checks on the folder and the file are the ones of a record that is held | `components/ssh/src/ssh_record.rs` (`lico-ssh` `0.0.7`) |
| S2 | The look of a tab. When a view of such a session is asked for and its conversation is not on the screen, the host reads the record on a thread of its own and shows it whole, with the times the record says. The session is not started. One look at a time; a conversation that is on the screen is not read again | `src/host/hostd/src/local/kept_there.rs` (`looked_at`, `view_of`), `components/core/src/session.rs` (`Looked`, `lico-core` `0.0.11`) |
| S2 | The start after a look. It holds the record and reads it again: what was said since the look (from another computer) is shown, and only that | `src/host/hostd/src/local/mod.rs` |
| S2 | A look that fails says why once; a later one that fails says nothing more. A session of an earlier Lico whose record is still on this computer is shown from here, and nothing is moved by the look | `src/host/hostd/src/local/kept_there.rs` |
| S3 | Both ways a tab is asked for are a look: `view.attach` (the window, the HTTP door) and `subscribe` (a program that follows a session) | `src/host/hostd/src/ipc.rs`, `src/host/hostd/src/http_api.rs` |
| S4 | The line of the tab after a restart, the guide, the changelog | `doc/manual_end_to_end.md`, `CHANGELOG.md` |

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00014_m30_p06_shown_when_looked_at/`).

### The real measure (`measure_e2e_p06.py`, `measure_e2e_p06_1.log`)

Two hosts of their own (private sockets, state folders and homes) as two computers of the person, a real `ssh` to the shared server and the model server that runs there. The program was `lico 0.10.5`, build `d82acb783c0c5514`.

| Step | Result |
|---|---|
| The first Lico makes the chat, one turn, ends the way a crash does, is started again | the tab says where the conversation is; state `disconnected` |
| A view of the tab is asked for, nothing is typed | **the conversation is on the screen 0.31 s later**, the same sayings as before the restart |
| The session, the files, the record | still `disconnected`; no file of this computer holds a line; the record there is byte for byte as it was |
| The view is asked for a second time | each saying is shown once |
| The second Lico opens the chat while the first only shows it | **opened at the first asking** (1.03 s), and the model knew the word |
| The first goes on while the second has it | refused: `record_held` |
| The first goes on after the second let go | 0.45 s; the tab shows the two sayings of the look and, below them, the two the second added; **each saying once**; the model knew the word |
| The first deletes the chat | record and note there are gone; the folders this measure made were removed; nothing is left there |

### Tests and red runs

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| Ten red runs of the rules (`red_runs.py`; `red_runs_first.out`, `red_runs_second.out`): a look takes the lock; a look does not say what it showed; a look leaves the conversation unshown; a failed look said every time; a failed look never said; an earlier record here not looked at; the start shows nothing of what was said since; the start shows all of it again; the start forgets that a look showed it; a look begun for a conversation that is on the screen | the test of the record component, or the 8 host tests | **all ten failed as they must**; the source was put back | |
| Two red runs of the wiring (`red_window.sh`, `red_window.out`): a view of the window is no look; a `subscribe` is no look | the window tests, twice | **both failed as they must** | |
| `cargo test -p lico-ssh --lib ssh_record` (`ssh_2.log`) | 8 unit tests (1 new) | passed | 5.7 s |
| `cargo test -p lico-host kept_lines` (`unit_3.log`) | 8 tests (4 new) | passed | 0.4 s |
| The window tests (`files_5.log`): after a restart of the host a click on the tab shows what was said, nothing typed, the session not started; a second Lico reads and opens the chat that was only looked at; the chat whose record is still here is shown from here and moved only by the start | `tests/test_local_ssh_window.py`, 7 tests (1 changed) | 7 passed | 16.4 s, 325.9 MiB |
| The picture of the window (`screens/record_kept_there_1_after_a_restart_the_tab_shows_what_was_said_there.png`) | looked at | the line of the tab, the question and the answer with the times they were said, `disconnected` in the state line, the box empty | |
| The receipts (`receipts_1.log`) | `cargo xtask stale`, `verify`, `cargo check --workspace --all-targets` | 12 components recorded again, none stale, every receipt matches, no warning | |
| The gate of the changed files, `python -m lico_measure.suite run --changed --receipts` (`gate_1.log`, run `20261223-101057`) | 804 tests in 172 files on 5 workers (the change of `lico-core` selects nearly the whole suite), 12 files skipped by receipt, and `cargo xtask verify` | **804 passed, 0 failed** | 166.5 s of the 180 allowed, and the build of 45.8 s with 27.3 s for the test build; highest 1,183.6 MiB of 1,536 |

## Mistakes of this phase, said as they are

- **The look was first tied to the wrong request.** The host tests called the look themselves and passed, and the first build tied it to `subscribe` only. The real window asks for a tab with `view.attach`: in the window nothing was shown. The window test caught it (`files_1.log`), a probe showed that a `subscribe` from another connection did show the conversation (`files_probe2.log`), and the look is now tied to both. Each tie has a red run.
- **The first design would have told a person a wrong thing.** For a session of an earlier Lico whose record is still on this computer, the look found nothing on the other computer and would have said that the conversation "is no longer there". The existing window test of that case showed it before any build ran. Such a record is now shown from here.
- **Two of the first thirteen red runs did not fail.** One was a line of the far end that changed nothing a caller can see (leaving at once after a look); it was removed. The other was a rule without a test (a conversation that is on the screen is not read again, which saves a connection for every view of every such tab); it has a test now.
- The plan is in the same commit as the code, as in M30-P05: the hook that guards a commit refuses one while other changes of `src/` or `tests/` are in the tree.

## Limits

- **The look reads once.** A tab that stays in front while another computer writes to the conversation does not follow it: what was said since is shown when the conversation goes on here.
- **It costs a connection per look.** Each tab of such a chat that is opened after a restart is one `ssh` connection, once; a tab whose conversation is on the screen costs none.
- **While that computer does not answer**, the tab says so once and shows nothing of the conversation: no line of it is on this computer (the owner's answer B to the card OD-240).
- **Not shown again, as before**: lines of tool calls, and notices that are not part of the conversation.
- The heading line `[provider reconnected] resumed NAME` is written before the sayings of a look too, as for every conversation that is brought back; the window does not draw it. The word "reconnected" is not true of a look for a program that reads the lines themselves.
