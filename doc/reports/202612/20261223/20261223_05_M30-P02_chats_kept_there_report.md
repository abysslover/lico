# M30-P02 Report: The chats kept on a computer are cards, and no file here holds their lines

- Status: done
- Version: 1.0.0
- Plan: [20261223_04_M30-P02_chats_kept_there_plan.md](../../../plans/202612/20261223/20261223_04_M30-P02_chats_kept_there_plan.md) (1.0.1)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P02-chats-kept-there`
- Base: `main` (`d106329`, `lico 0.10.0`)
- Program version: `0.10.1`
- Approved: the owner's answer A to the card OD-239 (2026-12-23); step S7 by his answer B to the card OD-240 (2026-12-23)

Since M30-P01 the record of a Local LLM chat over ssh is a file in the home of the other computer. This phase makes such a chat findable and openable from there, and, by the owner's second answer, takes its shown lines out of the files of this computer.

## What the person sees now

| | Before (`0.10.0`) | Now (`0.10.1`) |
|---|---|---|
| The Chats tab while the left side shows a folder of another computer | Claude and Codex conversations of that folder | the Local LLM chats kept on that computer as well, with the chip picture, titled by their first words |
| A click on a Local LLM chat that this Lico has a tab of | | comes back to that tab |
| A click on one that this Lico has no tab of (made on another computer of the person, or its tab was deleted) | nothing could open it | a new tab: the model server and the model come from a note beside the record, the earlier sayings are shown, the conversation goes on in the same record |
| A chat that was deleted from elsewhere | the session began again, empty, without a word | `[the conversation kept on HOST is no longer there: ...]`, and nothing is made |
| The lines the tab of such a chat showed | written into the host's log files of this computer | kept in the memory of the host only; no file of this computer holds one |
| After the host was started again | the tab showed its earlier lines from the files here | the tab says in one line where the conversation is; when it goes on (typing and Enter, or Ctrl+R) the whole conversation is shown again from the record there, each saying with the time it was said |
| A log an earlier version kept here for such a chat | | removed at the first start that read the record there with the conversation in it; the lines stay on the screen |
| A chat with a server of this computer; Claude and Codex over ssh | log files of this computer | the same |

## How

| Step | What | Where |
|---|---|---|
| S1 | `lico-ssh 0.0.5`. The far end of a held record writes a note beside it when told (`<name>.about`, `0600`, at most 2 KiB, written under another name and renamed). `ssh_kept::list` names the records of a folder in one bounded call without a lock (500 records, 20 s, 2 MiB), `one_of` reads one by its name; `hold_existing` holds a record only when it is there. The removal takes the note | `components/ssh/src/ssh_kept.rs`, `ssh_record.rs` |
| S2 | `lico-chats 0.0.2`. The list of a folder of another computer has the kept chats as items of the provider `local`; an item whose record a session of this host holds names that session. The protocol lets `session.chats` answer `local` and has the new error word `record_not_found` | `components/chats/src/chats/kept.rs`, `src/lico_protocol/v1.py` |
| S3 | `lico-local 0.0.9`: `Surface::earlier`. The host: `session.create` of the kind `local` with `ssh_host` and `resume_id` and no model server is completed from the note (held to the rules of a request); the session holds the record under the name it was given and makes none; a session that made its own record is told its name after the first start | `src/host/hostd/src/local/kept_there.rs`, `local/mod.rs`, `new_session.rs` |
| S4 | The window: the card, the click, each refusal in a whole sentence. The command line: the usage text | `src/host/gui/src/gui/sidebar_chats.rs`, `components/cli/src/cli.rs` |
| S5 | Tests with a real host and window, red runs, the real measure | below |
| S7 | The owner's answer B to OD-240. `lico-core 0.0.10`: the log of a session can be kept in memory (module `log`). `lico-convo 0.1.3`: a line may say when it was said. `lico-local`: a record in a place is written with times and `earlier` is given them. `lico-chats`: `show_whole`. The host: a start over ssh keeps the lines in memory; after a restart the tab says where the conversation is and the next start shows it whole; a log of an earlier version goes when the record there was read | `components/core/src/log.rs`, `components/convo/src/lib.rs`, `src/host/hostd/src/local/mod.rs`, `kept_there.rs`, `registry.rs` |
| S6 | Version, documents, receipts, gate | |

### How "after the lines were shown from the record once" was built

The owner's answer says that the log already kept here is removed after the lines were shown from the record once. A chat of an earlier version has its lines on the screen already (from that log) when it starts. Showing the whole conversation a second time below them only to be allowed to remove the log would double every line on the screen. So the log goes at the first start that read the record there with the conversation in it: at that moment the record is proven to hold the conversation, the lines are on the screen, and they stay there from memory. From the next restart of the host on the conversation is shown from the record. The log is not removed while that computer does not answer, when the earlier record of this computer cannot be read, or when the record there is not the conversation of this computer. This reading is the builder's, and it is said here so that the owner can judge it.

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00005_m30_p02_chats_kept_there/`).

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| Nine red runs, each with one piece of the product taken away (`red_runs.py`; `red_2_...log` to `red_10_...log`): the lines not moved into memory; the log removed although the record was left; the title not found in the record; the conversation never shown from the record; no word after a restart; a log moved into memory that keeps its files; a times file that stays; a record line without its time; a record in a place written without times | the test group of each | **each failed, as it must** (1 to 4 tests) | under 1 min each |
| The read that is not taken up again (`red_1_read_not_taken_up_again.log`) | `tests/interrupted_read.rs` | **failed, as it must**: "a quiet server, and it was read as Closed" | 1 s |
| `cargo test -p lico-ssh` (`ssh_all_4.log`) | 43 + 2 + 1 tests | all passed | 5.71 s |
| `cargo test -p lico-core -p lico-convo -p lico-chats -p lico-local` (`components_2.log`, `chats_whole_1.log`) | core 77 + 10, convo 19, chats 68 + 2, local 7 + 17 + 3 | all passed | under 2 s each |
| `cargo test -p lico-host --lib local::` (`host_local_8.log`) | 27 tests (8 new), 4 ignored as before | all passed, no process left behind | 1.14 s |
| `cargo test -p lico-host --lib` for `registry::`, `search`, `new_session`; `lico-gui --lib sidebar_chats`; `lico-cli` (`targeted_1.log`) | 1 + 27 + 7; 4; 39 + 3 | all passed | under 1 s each |
| `cargo check --workspace --all-targets` (`targeted_1.log`) | every target | no warning | |
| `tests/test_local_ssh_window.py` with a real host and a real window on a private display (`suite_ssh_window_8.log`) | 7 tests, 1 new and 1 extended | **7 passed** | 16.3 s, 326.5 MiB |
| `tests/test_selection.py`, `tests/test_no_hidden_characters.py`, `tests/test_version_rules.py` (`rules_1.log`) | 64 tests | all passed | 24.9 s |
| The gate of the changed files, `python -m lico_measure.suite run --changed --receipts` (`gate_1.log`, run `20261223-040533`) | 852 tests in 193 files on 5 workers, 13 files skipped by receipt, and `cargo xtask verify` | **852 passed, 0 failed** | 186.6 s with the build of 53.3 s that the limit of 180 s does not count; highest 1,093.9 MiB of 1,536 |

The pictures of the real window are in `screens/`: `kept_there_1_the_card_of_a_chat_another_lico_made.png` (the card in the Chats tab), `kept_there_2_the_chat_goes_on_in_this_lico.png`, `record_kept_there_1_after_a_restart_the_tab_says_where_it_is.png` (one line, no word of the conversation) and `record_kept_there_2_the_conversation_goes_on.png` (the conversation back from the record, each saying with its own time; the name of the computer is the one of the test's stand-in).

## Real measure: two hosts as two computers, the real shared server

`measure_e2e_p02.py`, log `measure_e2e_p02_2.log`. The program of this tree (`lico 0.10.0 (commit 096e830-dirty, build 81d0edd94ccc4247)`, before the version line was raised) as two hosts of their own, each with a private home, state folder and socket (the owner's running host was not touched), real ssh, and the model server that already runs on the shared server. Before the measure the home there had no `lico` folder under its state folder; after it none again.

| Step | Result |
|---|---|
| The first host makes the chat | ok in 0.74 s; turn 1 (a word to remember) answered in 0.68 s |
| The record there | 162 bytes in 2 lines, each line says when; the note is `600`, 101 bytes, and holds no word of the answer |
| Files of this computer that hold a line of it | none; no record here either |
| The first host ends the way a crash does and is started again | the tab holds the one line that says where the conversation is; state `disconnected`; no file here |
| Resume | ok; the conversation is back from the record in 0.46 s, the same sayings as before the restart; still no file here |
| A second host that never saw the chat lists the folder there | ok in 0.56 s; one Local LLM chat, titled by its first words |
| The second opens it while the first has it | refused with `record_held`; nothing made |
| The second opens it after the first let go | ok in 1.04 s; it shows the earlier sayings; its own session number differs; no file of the second holds a line |
| Turn 2 in the second host (which word) | the answer is the word of turn 1 |
| The second deletes the chat | record and note there are gone 0.59 s later |
| The first goes on with it | refused with `record_not_found`; its tab says that the conversation is no longer there |
| Left there | 0 files; the folders the measure made were removed |

## A mistake of this phase, kept

The first run of this measure (`measure_e2e_p02_1.log`) took an older build from the default build folder, the same mistake as in M30-P01. Its lines gave it away (the version line, and a record without times), it stopped at the missing note and left one record of 131 bytes on the shared server, which was removed at once together with the folders it had made. The script now says which build root it must be given and removes what it made when a run does not come to its end.

## Tests that failed now and then: two causes found and repaired, one open

While the tests of this phase ran, the unit tests of `lico-ssh` failed now and then. The causes were looked for, not passed over.

1. **An interrupted read taken for a closed connection (a defect of the product).** `llm::http` reads from a model server with a time limit. A read that the system interrupts returns the error `Interrupted`, and the code took every error but a timeout for the end of the connection: a quiet server was read as one that had closed (`ssh_probe_4_what_was_read.log`, `ssh_probe_5_how_the_read_ended.log`). The read is now taken up again until its time is over (`read_until`). `tests/interrupted_read.rs` stops and continues its own process fourteen times during a read: without the repair it fails, with it it passes. All unit tests of the crate, repeated: 5 to 6 failures of this kind in 100 runs before, none in 120 after (`ssh_probe_9_after_the_read_repair.log`) and none in 150 more (`ssh_probe_11_how_long_the_first_add_took.log`).
   - **Not found: what interrupts the read in the test program.** No code of the workspace installs a signal handler. The http tests alone: 0 of 200 (`ssh_probe_6_http_tests_alone.log`). The http tests with one other test group at a time: 0 of 60 for each of 8 groups (`ssh_probe_7_http_with_one_group.log`). All tests under `strace`: 0 of 40 (`ssh_probe_8_strace.log`). Only all tests together showed it.
   - **A follow-up**: about thirty other reads with a time limit in the product take an interruption the same old way. They were not changed in this phase.
2. **A stand-in program started while still open for writing (a defect of the tests).** Tests wrote a shell script and started it at once. When another thread of the same test program started a child between the write and the close, that child held the file open for writing for a moment and the system refused to run it (`Text file busy`): 3 of 60 runs. `lico_ssh::testing::stand_in` writes under another name and renames: 0 of 120 (`ssh_probe_3_after_repair.log`).
3. **Open: the first add of one test.** `ssh_record_tests.rs`, the test of a far end that goes silent: its first `add`, which must succeed, answered `ssh_unreachable` twice in some 300 runs of all tests of the crate (once in `ssh_probe_9_after_the_read_repair.log`), and in none of the 150 runs of `ssh_probe_11`. That word means an answer that did not come within the one second the test gives, or a far end that ended. Measured since: the add takes 2 to 53 ms (150 runs), and 2 to 12 ms while another program writes and syncs large files on the same disk (`ssh_probe_12_first_add_quiet_and_busy_disk.log`), so a slow disk is not shown to be the cause. The cause is not found. The test now says how long the add waited when it fails, which tells the two cases apart the next time.

## Tests added, and what each pins

| Test | The relationship it pins |
|---|---|
| `ssh_kept_tests.rs`: `the_holder_writes_a_note_beside_the_record_whole_and_owner_only_and_the_removal_takes_it` | the note and the far end: its mode, that it is replaced whole, that a removal takes it |
| `ssh_kept_tests.rs`: `the_records_of_a_folder_are_named_newest_first_with_their_note_or_else_their_first_words` | the list and the folder of a record, the order, the first words |
| `ssh_kept_tests.rs`: `a_link_a_record_open_to_others_a_note_that_is_no_note_and_a_name_that_is_none_are_left_out_or_read_as_missing` | what the list refuses to read |
| `ssh_kept_tests.rs`: `more_records_than_the_list_names_are_said_so_and_a_computer_without_python_or_without_an_answer_is_said_so` | the bounds of the list and its refusals |
| `ssh_kept_tests.rs`: `one_record_is_read_by_its_name_whatever_its_folder_and_one_that_is_not_there_is_none` | `one_of` |
| `ssh_record_tests.rs`: `a_record_asked_for_by_its_name_is_held_only_when_it_is_there_and_nothing_is_made_for_one_that_is_not` | `hold_existing`: no record is made by an opening |
| `tests/interrupted_read.rs` | an interrupted read and the end of a connection |
| `chats/kept_tests.rs`: `a_kept_chat_is_an_item_of_its_folder_with_the_title_of_its_note_or_its_first_words_and_its_record_name_as_its_number` | the list of the other computer and the items of the Chats tab |
| `chats/seed.rs`: `a_conversation_brought_back_shows_its_last_sayings_cut_short_and_one_kept_nowhere_else_is_shown_whole` | `show_turns` against `show_whole` |
| `convo/tests/contract.rs`: `a_line_may_say_when_it_was_said_and_a_record_without_times_is_read_as_before` | the line format with and without `at` |
| `local/tests/record_place.rs`: `a_start_tells_the_host_once_what_the_record_held_and_tells_nothing_of_a_record_that_held_nothing` | `Surface::earlier`, with the times of a record in a place |
| `core/log_tests.rs`: four tests | a log in memory: no file, the same answers to readers, the move from files, the bound, the purge |
| `kept_there_tests.rs`: the note, a record given by its name, a creation completed from its note | what the note may say and how a request is completed from it |
| `kept_open_tests.rs`: `a_second_lico_opens_the_conversation_the_first_made_shows_what_was_said_and_goes_on_with_it` | two hosts and one record |
| `kept_lines_tests.rs`: `no_file_of_this_computer_holds_a_line_of_it_and_a_host_started_again_shows_it_whole_from_the_record_with_its_times` | the lines in memory, the restart, the times of the record |
| `kept_lines_tests.rs`: `a_log_an_earlier_lico_kept_here_goes_once_a_start_read_the_record_there_and_its_lines_stay_on_the_screen` | the log of an earlier version and the record there |
| `kept_lines_tests.rs`: `a_log_stays_while_the_record_there_cannot_be_read_or_is_not_the_conversation_of_this_computer` | what must not be removed |
| `kept_lines_tests.rs`: `a_host_that_ended_before_it_wrote_the_title_or_the_name_of_the_record_shows_the_conversation_and_finds_the_title_in_it` | a host that ended a moment after the first words: the title and the conversation come from the record |
| `sidebar_chats.rs`: `a_local_llm_chat_kept_on_another_computer_is_asked_for_by_its_record_and_that_computer_and_its_refusals_are_said_in_words` | the card, the request of the window and its sentences |
| `tests/test_local_ssh_window.py`: `test_a_local_llm_chat_another_lico_kept_on_that_computer_is_a_card_of_its_folder_and_a_click_goes_on_with_it` | a real host and window: the card, the click, the same record, the deleted chat |
| `tests/test_local_ssh_window.py`: the test of M30-P01, extended | no file here holds a line; a chat of this computer keeps its log file; after a restart the one line, then the conversation from the record |

## Personal data and security

- The note holds the title (the first words, or the name the person gave) and facts of that computer: a loopback address, the kind of interface, a model name, a folder. No other word of the conversation and no key. It is `0600` like the record, written by the holder only, and a note that is a link, not a regular file or open to others is read as missing.
- What a note says is not trusted: a request completed from it is held to the rules of every `session.create` request (a loopback address, a known interface, the shapes of a model name and a folder). A note that fails is treated as missing: the chat is listed and cannot be opened from a second computer.
- A record name from the list is checked on this side (the shape of a session number) before it is used. The list reads only regular files of that user in the one folder, never through a link, and is bounded in records, bytes and time.
- With S7 the words of such a chat are in no file of this computer: not in the record (M30-P01) and not in the log of shown lines. They are in the memory of the running host and in the record on the other computer, where its owner and an administrator can read them. The title of the tab stays in the host's list of its sessions on this computer.
- The log of an earlier version is never removed before a start read the record there with the conversation in it.

## Limits

- **Nothing of such a chat can be shown while that computer is off**, and after a restart of the host its tab shows one line until the conversation goes on. Reading the record when the tab is opened would show it at once; it costs a connection for every such tab at every start of the window and was left out.
- **Not shown again after a restart**: the lines of tool calls and their results (the record holds them for the model, the tab shows the sayings), and the notices that are not part of the conversation.
- **The lines in memory are bounded at 16 MiB for one chat**; the oldest go first. The record there keeps all of it, up to its own limit of 8 MiB.
- **A record written by `0.10.1` is not opened by `0.10.0`** (a line that says its time is refused by the older reader). The computers that share a chat need one version.
- **Deleting a chat that was opened from a second computer deletes it for the first too.** The first is told that the conversation is no longer there.
- A host that ends within a moment of the first words of a new chat may not have written the title of the tab; the title is found again in the record at the next start.
- The list asks the other computer each time the Chats tab of its folder is read; a computer that does not answer adds no Local LLM chat to the list and says nothing of it there.
- The window test uses a stand-in for `ssh` that runs the same far end in a private folder of this computer; the real computer was measured by the real measure above.
- Not tried on the owner's desktop: his running host and window change when he restarts them himself. At the first start of each of his three chats over ssh its record moves to the other computer (M30-P01), and the log of shown lines this computer kept of it is removed by that same start.

## Open

- The cause of the interruptions in the test program, and the first add of one test (above).
- The other reads with a time limit that take an interruption for an error.
- M30-P03: the word search reads the chats kept on the computer the person is connected to.
