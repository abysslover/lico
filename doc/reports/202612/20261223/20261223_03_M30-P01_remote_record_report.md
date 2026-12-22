# M30-P01 Report: The record of a Local LLM chat over ssh is kept on that computer

- Status: done
- Version: 1.0.0
- Plan: [20261223_02_M30-P01_remote_record_plan.md](../../../plans/202612/20261223/20261223_02_M30-P01_remote_record_plan.md) (1.0.1)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P01-remote-record`
- Base: `main` (`30f8433`, `lico 0.9.99`)
- Program version: `0.10.0` (the carry of the patch at 99, no minor raise by choice)
- Approved: the owner's answer A to the card OD-239 (2026-12-23)

The owner asked on 2026-12-22 where a conversation over ssh is remembered, judged the place on this computer wrong, and answered the card OD-239 with A: the record of a Local LLM chat over ssh moves to the home of the other computer, the host of this computer appends to a file there over ssh, one rule for all three programs. This phase is the record itself. The list of the chats kept there (P02) and the word search there (P03) follow.

## What the person sees now

| | Before (`0.9.99`) | Now (`0.10.0`) |
|---|---|---|
| Where the record of a Local LLM chat over ssh is kept (what the model gets back to go on) | a file of this computer, in the state folder of the host | `<state>/lico/kept/local/<session>.jsonl` in the home of the other computer, folder `0700`, file `0600`; not written on this computer |
| A chat of the older version, at its next start | | its record is moved: copied, the SHA-256 there compared with the one here, then removed here; one line in the conversation says so |
| The same chat opened from a second computer while the first has it | both wrote their own file | the second is told `Another Lico has this conversation open...` and does not start |
| The session is deleted | the file here is removed | the record there is removed |
| The other computer has no `python3`, the record there is open to others, the disk there is full | | a whole sentence for each in the window |
| A chat with a server of this computer | a file of this computer | the same |

What stays on this computer: what the window remembers, the host's list of its sessions, every key, and the host's own log of the lines a window showed. **That log holds the words of the chat as the window showed them**, for every kind of session; so with this phase the record moved, and the text is not yet gone from this computer. See Limits and Open.

## How

| Step | What | Where |
|---|---|---|
| S0 | The measure of the other computer, read only: a new connection costs 0.27 to 0.32 s, a line over a held one 0.2 ms; the home there is a local file system that takes a lock | milestone note |
| S1 | `lico-ssh 0.0.4`, module `ssh_record`: one held connection per record. Its far end is a `python3` script sent each time (`python3 -I`). It makes the folder (`0700`), opens the file (`0600`, never through a link, a regular file of that user with one name), takes an exclusive lock, answers with the bytes, and then serves: add (written and synced before the answer; a failed write is cut back), cut, SHA-256. A thread of its own writes to the far end and says a word every 20 s; a request that is not answered in 10 s ends the connection; the far end leaves after 75 s of silence. A removal is a bounded call of its own that can wait for the lock | `components/ssh/src/ssh_record.rs` |
| S2 | `lico-convo 0.1.2`: the trait `Store` (`load`, `cut`, `add`) is the place of the bytes, `Convo::open_in(store)` opens a record anywhere, `Convo::open(path)` is the file as before; the line format, the limits and the repair of a torn last line are one code for both. `lico-local 0.0.8`: `Begin.record` is `RecordAt::File` or `RecordAt::Place` | `components/convo/src/lib.rs`, `components/local/src/lib.rs` |
| S3 | The host: for a target over ssh `Port::start` opens the held record and gives it as the place; an earlier record of this computer is moved in pieces of 256 KiB and compared; a connection that ended is made again once at the next line; the part `KeptRecord` removes the record there when the session is deleted (in the background, waiting up to 30 s for the lock). One new error word of the protocol, `record_held` | `src/host/hostd/src/local/kept_there.rs`, `local/mod.rs`, `parts.rs`, `src/lico_protocol/v1.py` |
| S4 | The window says each refusal in a whole sentence; tests with a real host and window; red runs; two real measures | `src/host/gui/src/gui/local_rows.rs`, `tests/test_local_ssh_window.py` |
| S5 | Version, documents, receipts, gate | |

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00002_m30_p01_remote_record/`).

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| The host test of a session over ssh, with the record written here as before (`red_host_tunnel_old_place.log`) | 1 test | **failed**, as it must: no record under the home of the other computer | under 1 s |
| The new window test, with the turns written here as before (`red_suite_old_place.log`) | 6 tests, 1 file | **1 failed** (the new one, "condition not reached"), 5 passed | 14 s |
| `cargo test -p lico-ssh --lib` (`rerun_components_1.log`) | 37 tests, 6 of them new | all passed | 5.67 s |
| `cargo test -p lico-convo` | 18 tests, 2 new | all passed | 0.32 s |
| `cargo test -p lico-local` | 7 + 17 + 2 tests, 2 new | all passed | 0.33 s |
| `cargo test -p lico-host --lib local::` | 19 tests (4 new in `kept_there_tests.rs`), 4 ignored as before | all passed | 0.44 s |
| `cargo test -p lico-host --lib parts` | 14 tests | all passed | 0.07 s |
| `cargo test -p lico-gui --lib local_rows` (`gui_local_rows_1.log`) | 9 tests, 1 new | all passed | under 1 s |
| `tests/test_local_ssh_window.py` with a real host and a real window on a private display, twice (`suite_ssh_window_3.log`, `suite_ssh_window_4.log`) | 6 tests, 1 new | **6 passed, twice** | 13.6 s and 13.8 s, 314 to 320 MiB |
| `cargo check --workspace --all-targets --locked --offline` | every target | no warning | under 1 min |
| `20261223-020956` (`suite run --changed --receipts`), first run (`gate_1.log`) | 642 tests, 163 files, 4 components left out by receipt | **641 passed, 1 failed** (the test of M29-P18 that read too early; see below) | 145.5 s, 1,139.7 MiB of 1,536 MiB |
| `20261223-021455`, the same after the repair (`gate_2.log`): what the first run had passed is left out by its receipt | 19 tests, 5 files; 165 left out by receipt | **19 passed, no guard raised** | 6.5 s, 282.5 MiB |

The picture of the real window is `screens/record_kept_there_the_conversation_goes_on.png`: both turns of the conversation and the line `[the record of this conversation was moved to gpu-box, where its work is done]` (the name is the one of the test's stand-in).

## Real measure 1: the far end on the real shared server

`measure_record.py`, log `measure_record_1.log`. The script the program sends, over real ssh, on a record with a scratch name. Before the measure the home there had no `lico` folder under its state folder; after it none again (the folders the measure made were removed).

| Question | Answer |
|---|---|
| A new record made and held | 0.285 s |
| Modes there | folder `700`, file `600` |
| A line added, written to the disk and answered (median of 20) | 200 bytes 0.3 ms; 8 KiB 0.6 ms; 1 MiB 12.9 ms |
| The SHA-256 said there of 5,410,720 bytes, against the one computed here | equal (12.7 ms) |
| A second holder | refused with `record_held` in 0.280 s |
| A removal while the record is held | refused at once (0.286 s); with a wait of 2 s refused after 2.291 s |
| A removal that waits while the holder lets go | went on 0.019 s after the holder let go |
| After the removal | the record is new again; 0 files left |

## Real measure 2: the real program end to end

`measure_e2e.py`, log `measure_e2e_1.log`. The program of this tree (`lico 0.10.0 (commit 0e6c0ef-dirty, build 261e2d0bdb47a124)`) as a host of its own with a private home, state folder and socket (the owner's running host was not touched), real ssh, and the model server that already runs on the shared server.

| Step | Result |
|---|---|
| `session.create` over ssh | ok in 0.47 s; the record there is `600`, 0 bytes, its folder `700` |
| Turn 1 (a word to remember) | answered in 0.24 s; the record there holds 130 bytes in 2 lines, the question among them; no file on this computer |
| Close, then resume | ok in 0.45 s |
| Turn 2 (which word) | the answer is the word of turn 1: the model got the first turn back from the record there; 269 bytes in 4 lines |
| `session.purge` | the record there is gone 0.59 s later; 0 files left, the folders removed |

## A mistake of this phase, kept

The end-to-end measure ran the wrong program twice before the run above: first the older build of the default place (`lico 0.9.98`), then the build that the red run had left (the record stayed on this computer, and the model forgot the word after the resume, which is what made it visible). Both logs are kept by their true names (`measure_e2e_old_program_0_9_98.log`, `measure_e2e_red_variant_build_not_the_work.log`). The rule taken from it: after a red run the program is built again from the restored code before anything is measured, and the measure prints the version line and the build number of the program it ran.

## A limit found passed, and repaired

`tests/test_selection.py` holds how many test files a change of one source file selects. For the toolbar the bound is 56, and the count was 65. It was read at each commit back (`fanout/toolbar_<commit>.txt`): 56 up to M29-P21, 65 from M29-P22 (`4876fe8`), where the tab strip took the picture of a program from the module of the chat card, so that every test of the tabs followed a change of the toolbar. The gate of M29-P22 did not select that rule test, so it went unseen for two phases. The bound was not raised: the picture and its colour (`icon_of`, `icon_argb`) moved to the module of a session row, which the card and the strip both use already. The count is 56 again, `cargo test -p lico-gui --lib` passes with 736 tests (`gui_lib_1.log`), and the rule test passes.

## A test that read too early, and repaired

The first run of the gate (`gate_1.log`: 642 tests in 163 files, **1 failed**, 145.5 s, 1,139.7 MiB) failed in `tests/test_tab_place.py` of M29-P18: the test read the place of the bar of a dragged tab and got none. The drag knows where the tab lands when the pointer moves; the place of the bar is set by the frame that draws it, a moment later. The test waited for the first and read the second. It now waits for the frame that has the bar (no pause was added, and no assertion was taken away); three runs in a row passed (`suite_tab_place_1.log` to `suite_tab_place_3.log`, 5 tests each, 8.9 to 9.0 s).

## Tests added, and what each pins

| Test | The relationship it pins |
|---|---|
| `ssh_record_tests.rs`: `a_record_is_made_in_a_folder_of_its_owner_only_and_what_is_added_is_there_when_it_is_opened_again` | the far end and the file system there: the modes, the bytes answered, add, cut, SHA-256 |
| `ssh_record_tests.rs`: `a_second_holder_is_refused_until_the_first_lets_go_and_a_removal_waits_for_it` | the lock between two holders and between a holder and a removal (at once, after its wait, and going on when the holder lets go) |
| `ssh_record_tests.rs`: `a_link_a_record_open_to_others_a_shared_folder_and_a_record_over_the_limit_are_refused_as_they_are` | what the far end refuses, and that it repairs nothing |
| `ssh_record_tests.rs`: `a_name_that_is_a_path_is_refused_before_anything_is_asked` | the shape of a record name and the connection: nothing is asked of the other computer |
| `ssh_record_tests.rs`: `a_computer_that_does_not_answer_has_no_python_or_goes_silent_is_said_so_within_the_time_given` | the bounds in time of the start and of every request |
| `ssh_record_tests.rs`: `a_far_end_that_hears_nothing_lets_go_of_the_lock_and_one_that_hears_the_word_keeps_it` | the word every 20 s and the 75 s of silence (with short times in the test) |
| `convo/tests/contract.rs`: `a_record_in_a_place_holds_the_same_bytes_as_the_file_and_is_read_and_repaired_the_same` | the record format and the place: a file and a place in memory hold equal bytes |
| `convo/tests/contract.rs`: `a_place_that_fails_an_add_leaves_the_record_as_it_was_and_its_refusals_are_said_as_they_are` | a failed add and the record in memory; the four new errors |
| `local/tests/record_place.rs`: two tests | a Local LLM session and a place the host gives: turns go there, a new start goes on with them, purge leaves the place to the host; a place that stops answering fails the turn in words |
| `kept_there_tests.rs`: `an_earlier_record_of_this_computer_is_moved_there_compared_and_only_then_removed_here` | the record of the older version and the one there: moved, part of the other, differing, unreadable |
| `kept_there_tests.rs`: `a_copy_that_the_other_computer_cannot_write_whole_changes_nothing_here_and_leaves_nothing_there` | a copy that fails half way (a file size limit there) |
| `kept_there_tests.rs`: `a_connection_that_ended_is_made_again_and_the_record_is_as_the_conversation_left_it_or_nothing_more_is_written` | a far end that was killed: made again, the doubtful line cut, `Changed` when another wrote or the record is gone |
| `kept_there_tests.rs`: `a_record_another_holds_is_said_in_plain_words_and_every_refusal_has_a_word_of_the_protocol` | each refusal of the far end, its sentence and its protocol word |
| `local/tests.rs`: the session over a tunnel (changed) | a real host session over ssh: the record under the far home, `0600`, none here, the earlier turn after a resume, gone within 10 s of a purge |
| `local_rows.rs`: `a_record_that_cannot_be_made_on_the_other_computer_is_said_in_a_whole_sentence` | the protocol words and the sentences of the window |
| `tests/test_local_ssh_window.py`: `test_a_conversation_over_ssh_is_kept_in_the_home_of_that_computer_and_an_earlier_record_of_this_one_is_moved_there` | a real host and window: where the record is, the move after a host that died, the line in the window, a second host refused, the removal |

## Personal data and security

- The text of the chat lies in the home of the other computer, where its owner and an administrator of that computer can read it. This is the cost the owner accepted with answer A. It is said in the manual.
- The folder is `0700` and the file `0600`. A folder or file open to group or others, a link, a file of another user, or a file with a second name is refused and not repaired.
- The record name is checked on this side (`s` and 16 hex digits) before any connection; the far end opens with `O_NOFOLLOW` and checks a regular file. The script reads no file but the record and is run with `python3 -I`.
- The answer of the far end is bounded by the record limit; a silent far end is cut off at 10 s; a far end that hears nothing leaves after 75 s, so a lock cannot stay for ever.
- No key, no address and no model name is in the record (the format is unchanged). Nothing of a keyring goes to the other computer.
- The move never removes the file here before the SHA-256 said there equals the one here.

## Limits

- **A record whose computer does not answer when its session is deleted stays there.** The host says so in its own output and does not try again. Nothing lists such a record until P02.
- **The other computer needs `python3`.** Without it the session does not start and says why.
- **A chat kept there cannot be read while that computer is off**, and its session does not start.
- **After a lost connection** the lock of the old far end is given up within 75 s; a resume inside that time is told that another Lico has the conversation open and to try again in a minute. The sentence names both causes because this side cannot tell them apart.
- The connection of the record is a second one beside the tunnel to the model server. One connection for both was left out of this phase.
- **The words of the chat are still on this computer in one place**: the host's own log of the lines a window showed (`lico-log` in the state folder), which is kept whole for every kind of session, a Claude or Codex session over ssh as well. The window reads its earlier lines from it. Whether that log should follow the conversation is asked of the owner by a card; until then the owner's rule holds for the record and not for the shown lines.
- The window test uses a stand-in for `ssh` that runs the same far end in a private folder of this computer; the real computer was measured by the two real measures above, not by the suite.
- Not tried on the owner's desktop: his running host and window are `0.9.99` and change when he restarts them himself. At the first start of each of his three chats over ssh its record moves to the other computer.

## Open

- A card for the owner: should the host's log of shown lines of a session over ssh follow the conversation to the other computer.
