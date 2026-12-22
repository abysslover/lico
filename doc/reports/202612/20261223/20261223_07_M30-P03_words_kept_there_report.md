# M30-P03 Report: The word search reads the chats kept on the computer the person is connected to

- Status: done
- Version: 1.0.0
- Plan: [20261223_06_M30-P03_words_kept_there_plan.md](../../../plans/202612/20261223/20261223_06_M30-P03_words_kept_there_plan.md) (1.0.1)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P03-words-kept-there`
- Base: `main` (`cdd4685`, `lico 0.10.1`)
- Program version: `0.10.2`
- Approved: the owner's answer A to the card OD-239 (2026-12-23)

Since M30-P01 the record of a Local LLM chat over ssh is a file in the home of the other computer, and since M30-P02 no file of this computer holds a line of it. So the word search of this computer could not find a word of such a chat. This phase searches where the records are, as the owner said on 2026-12-22: the conversations of a computer reached over ssh are managed by searching there after connecting.

## What the person sees now

| | Before (`0.10.1`) | Now (`0.10.2`) |
|---|---|---|
| The magnifier while the left side shows a folder of another computer | searched the conversations of this computer, where no word of a chat kept elsewhere is | searches the Local LLM chats kept on that computer, in every folder there, and says so: `It looks in the Local LLM chats kept on HOST, in every folder there: in the title, the folder and what was said.` |
| A word said in such a chat | found nowhere | a hit: the title, the folder there, the saying that holds the words |
| Enter or a click on the hit | | opens the chat from its record there, as its card in the Chats tab does; comes back to its tab when this Lico has it open |
| Words no chat there holds | | `Nothing has all of "..." in the chats kept on HOST.` |
| More chats than one call reads (3 s, 64 MiB) | | `The host stopped reading here: More goes on from where it stopped.` |
| That computer cannot be reached, has no `python3`, or keeps its records open to other users | | one sentence that says which |
| The magnifier while the left side is on this computer | the conversations of this computer | the same |
| The command line | `lico find WORDS` | also `lico find WORDS --ssh-host HOST` |

## How

| Step | What | Where |
|---|---|---|
| S1 | `lico-ssh 0.0.6`: `ssh_kept_find::find`. One bounded call over `ssh` whose far end is a short `python3` script sent each time (nothing is installed there, as for the list). It reads the records of the one folder, newest first, without a lock, and names the ones that hold every word in the title and folder together or in one saying of the person or of the model. Of a hit come back its note and at most two sayings, each a part of 2,000 characters around the first word. The words go on the standard input of the script | `components/ssh/src/ssh_kept_find.rs` |
| S2 | The host: `find.words` takes `ssh_host`. What comes back is judged again by the judge of the search of this computer (`lico_search::bot_find`): the values of secrets are hidden first, and a chat whose words were only in a hidden value is no hit. The answer has the shape of the search of this computer; the answer and each hit name the computer, a hit has the program `local` and names the session of this host that holds the record, when one does. `lico-chats 0.0.3`: `kept::found` makes the items. The protocol: `ssh_host` in the request, in the answer and in a hit | `src/host/hostd/src/ipc/find_words_there.rs`, `ipc.rs`, `ssh_port.rs`, `components/chats/src/chats/kept.rs`, `src/lico_protocol/v1_bots.py` |
| S3 | The window: the search is of the computer the left side shows when Enter is pressed; a page goes on where its search began, whatever the left side shows by then; a hit opens as the card of such a chat does. `lico-cli 0.0.5`: `--ssh-host` | `src/host/gui/src/gui/words_ui.rs`, `components/cli/src/find_cli.rs` |
| S4 | A test with a real host and window, red runs, the real measure | below |
| S5 | Version, documents, receipts, gate | |

### Why the search runs there and no index is kept

The choice follows the milestone: nothing of such a chat is kept on this computer, so an index of its words here would bring them back. An index on the other computer would be a second file to keep true beside every record, written by a program that is not installed there. A record is at most 8 MiB (the limit of the record itself, M30-P01), and reading is cheap where the files are: the measure below read 88 MiB in about one second. So the records are read at each search, within bounds that are said when they are reached.

### Why the judge of this computer judges again

The far end is a script on a computer that is not this one. It decides what may be a hit; it does not decide what is shown. On this computer every saying that came back passes the same steps as a saying of a local conversation: the values of secrets are hidden, the words are looked for again in what is left, and the line is cleaned and cut. A part of a longer saying cannot be judged whole here; for it the far end's judgement stands, and it is still shown with its secrets hidden.

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00007_m30_p03_words_kept_there/`).

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| Fifteen red runs, each with one rule taken away (`red_runs.py`, `red_runs.out`, `red_runs_2.out`, `red_1_...log` to `red_15_...log`): a line of a tool or of another kind taken for a saying; the words on the command line; letters not folded one for one; a page that starts at its pointer; a folder open to others searched; the byte bound never ending a page; words only in a hidden value taken for a hit; a secret shown; a hit that names no computer; no page after a full one; a page that forgets its computer; a new search that keeps the old computer; a hit opened as a chat of this computer; any noted folder taken; the command line dropping the computer | the test of each rule | **each failed, as it must** (the first survived its first run: the test had no line of another kind with a text; the test was made stronger and the run repeated) | under 1 minute each |
| `cargo test -p lico-ssh -p lico-chats -p lico-cli` (`components_1.log`) | ssh 49 + 2 + 1, chats 69 + 2, cli 39 + 3 | all passed | 5.71 s for the longest |
| `cargo test -p lico-host --lib ipc::` (`host_ipc_1.log`), `find_words` after the last change (`host_find_4.log`) | 147; 13 | all passed | 1.94 s |
| `cargo test -p lico-gui --lib words_ui` (`gui_words_3.log`) | 48 tests (2 new) | all passed | 3.01 s |
| `cargo check --workspace --all-targets` (`check_2.log`) | every target | no warning | |
| The window tests of the word search and of ssh, the protocol and version tests and the rule tests (`rules_2.log`): `tests/test_words_window.py`, `test_local_ssh_window.py`, `test_find_words.py`, `test_control_parity.py`, `test_single_executable.py`, `test_selection.py`, `test_no_hidden_characters.py`, `test_version_rules.py` | 84 tests in 8 files | **84 passed** | 27.2 s, 587.7 MiB |
| The gate of the changed files, `python -m lico_measure.suite run --changed --receipts` (`gate_1.log`, run `20261223-044446`) | 889 tests in 190 files on 5 workers, 7 skipped by receipt (4 test files that had passed on these inputs in `rules_2.log`, 3 components), and `cargo xtask verify` | **889 passed, 0 failed** | 186.5 s with the build of 67.2 s that the limit of 180 s does not count; highest 1,189.7 MiB of 1,536 |

The pictures of the real window are in `screens/`: `words_there_1_the_screen_says_where_it_looks.png`, `words_there_2_a_chat_found_by_what_was_said.png` (the hit with its folder and the saying `agent: Remote SSH reply OK`), `words_there_3_nothing_found_there.png` and `words_there_4_the_hit_opened_from_its_record.png` (the chat opened from its record, each saying with the time it was said). The first set of pictures showed two things that were repaired: the pictures were taken before the screen had repainted (they showed `Looking...`), and in the narrow first cell of a hit line `Local LLM` was cut to `Local L`; the cell says `Local` now.

## Real measure: two hosts as two computers, the real shared server

`measure_e2e_p03.py`, log `measure_e2e_p03_1.log`. The program of this tree, built by the suite (`lico 0.10.1 (commit 6b6aa84-dirty, build b1bf85f193f02477)`, before the version line was raised), as two hosts of their own, each with a private home, state folder and socket (the owner's running host was not touched), real ssh, and the model server that runs on the shared server. The folder `lico` did not exist in the state folder there before the run and does not exist after it.

| Step | Result |
|---|---|
| The first host makes a chat there and says one thing (a word to remember) | ok; the turn ended in 0.70 s; no file of the first computer holds a line of it |
| The second host, which never saw the chat, searches its own computer | 0 hits |
| It searches there: two words of the person, in another order and case | 1 hit of 1 (1 looked at) in 0.30 s; the hit names that computer, the program `local`, no session, and no saying (the words are in the title) |
| The word the model answered | 1 hit in 0.29 s, with the saying `agent: noted` |
| A word of the folder there | 1 hit in 0.30 s |
| Words no chat holds | 0 hits of 0 (1 looked at) in 0.30 s |
| The same call five times | 0.30 to 0.32 s |
| `lico find pineapple --ssh-host HOST` | exit 0 in 0.31 s, names the chat |
| A page after a record that is not there | refused with `record_not_found` in 0.30 s |
| The second host opens the hit by its name, after the first let go | ok; the next search names the session that holds it (0.32 s) |
| The second deletes the chat | the next search: 0 hits, 0 looked at, 0.32 s |
| The cost: 303 records made there by the script, 88.1 MiB, the three newest about 30 MiB each, a word only the oldest holds | page 1 stopped at the byte bound after 2 records in 0.65 s and named where it stopped; page 2 read the other 301 and found the record in 0.48 s; 2 pages, 1.13 s together |
| A word of every big record | the 2 it read, of 2 looked at, in 0.62 s, with `chats: budget` and a next page |
| The 300 small records alone | 0.30 s in each of 3 calls |
| Left there | 0 records of the measure; the folders it made were removed |

A record of 30 MiB is larger than a real one can be (a record is at most 8 MiB): the measure was made harder than the product allows, to see the bound work.

## Tests added, and what each pins

| Test | The relationship it pins |
|---|---|
| `ssh_kept_find_tests.rs`: `a_word_is_found_in_what_the_person_or_the_model_said_and_every_word_must_be_in_one_saying` | what a saying is for the far end (not a line of a tool, not a line of another kind), every word in one saying, the letters of the saying as they were said |
| `ssh_kept_find_tests.rs`: `the_title_and_the_folder_find_a_chat_and_so_do_korean_words_and_letters_of_another_case` | the title of the note or the first words, the folder, and the folding of letters that both ends share |
| `ssh_kept_find_tests.rs`: `the_newest_come_first_and_a_page_goes_on_after_the_last_one_named` | the order, the page pointer, a pointer whose record is gone, the requests that are refused before anything is asked |
| `ssh_kept_find_tests.rs`: `the_budget_and_the_time_end_a_page_where_the_next_one_goes_on_and_no_record_is_passed_over` | the two bounds of a call and the pointer they leave |
| `ssh_kept_find_tests.rs`: `the_words_go_on_the_standard_input_and_never_on_the_command_line` | the words and the list of processes of the other computer |
| `ssh_kept_find_tests.rs`: `a_link_a_loose_record_and_a_folder_open_to_others_are_not_read` | what the search refuses to read |
| `chats/kept_tests.rs`: `a_record_something_else_named_is_an_item_in_the_folder_its_note_says_and_in_the_home_when_the_note_says_none_or_no_path` | the folder of a hit and what a note may say of it |
| `find_words_there_tests.rs`: `a_word_said_in_a_chat_kept_there_is_a_hit_that_names_its_computer_and_the_session_of_this_host_that_holds_it` | the answer of the host and the sessions of this host |
| `find_words_there_tests.rs`: `a_word_that_is_only_in_a_hidden_value_finds_nothing_and_a_hit_shows_no_secret` | the far end's judgement and the judge of this computer |
| `find_words_there_tests.rs`: `the_page_that_follows_starts_after_the_last_hit_and_a_pointer_that_names_no_record_is_refused` | the page pointer of the host and the one of the far end |
| `find_words_there_tests.rs`: the computer that does not answer, the one that keeps nothing, the refused folder, the bad query | the refusals, each before or after the call as it must be |
| `words_ui_tests.rs`: `with_a_folder_of_another_computer_on_the_left_the_words_are_asked_of_that_computer_and_the_screen_says_where` | the left side and the request, the words of the screen, what a hit is opened by, a page and its computer |
| `words_ui_tests.rs`: `a_new_search_is_of_the_computer_the_left_side_shows_then_and_a_computer_that_cannot_search_says_why` | a new search and the left side, the sentences of the refusals, a page that ended before a hit |
| `find_cli.rs`: the cases of `--ssh-host` | the command line and the request |
| `tests/test_words_window.py`: `test_the_magnifier_looks_in_the_chats_kept_on_the_computer_of_the_left_side_and_a_hit_opens_from_its_record` | a real host and window: a search of this computer does not reach the other, the screen says where it looks, the hit, the protocol, the command line, the hit opened from its record without a turn of the model, the open session named afterwards |

## Personal data and security

- **The words never appear on a command line.** They go to the other computer on the standard input of the call, inside the ssh connection. The command line there holds the script, the kind of record and numbers. A test starts the stand-in and reads what it was started with.
- **Nothing of a chat that is no hit leaves the other computer.** Of a hit come back its note and at most two parts of 2,000 characters. They are shown and not stored: no file of this computer holds them.
- **What is shown is cleaned here.** The values of secrets are hidden before the words are looked for again, so a hit never shows such a value and a word that is only in one finds nothing.
- **What is read there**: only regular files of that user that are closed to everybody else, never through a link, in the one folder; a folder open to others is refused whole (`record_refused`), and nothing there is repaired or changed. The call takes no lock and writes nothing.
- **What comes back is not trusted**: a record name is checked on this side (the shape of a session number) before it is used, and so is the page pointer of a request before it is sent; a folder the note names is taken only when it has the shape of a path, else the home is said.
- **Bounds**: 3 s of reading and 64 MiB of records a call (a first record is read whatever its size), 4 MiB a line, 30 hits, 4 MiB of answer, 7 s for the whole call; the host answers its caller at 8 s. At most two searches run at once, with the searches of this computer.

## Limits

- **No index there.** The records are read at each search. With many large chats a search takes more than one page; the screen says so and More goes on.
- **Not searched there**: the conversations of Claude and Codex on that computer (the Chats tab lists them; their records are the programs' own files). Lines of tools are not searched, as on this computer.
- **The two computers are not searched in one list.** The magnifier looks where the left side is, and the screen says which.
- **A saying longer than the part that came back** is judged by the far end alone for the words outside that part.
- **A single record that cannot be read in 3 s** as the first of a call is passed with what was read of it. A record is at most 8 MiB, which the measure read in a small part of that time.
- The other computer needs `python3`, as for the record and the list.
- The window test uses a stand-in for `ssh` that runs the same far end in a private folder of this computer; the real computer was measured by the real measure above.
- Not tried on the owner's desktop: his running host and window change when he restarts them himself.

## Open

- From M30-P02, unchanged: the cause of the interruptions in the test program, the first add of one test of `ssh_record`, and the other reads with a time limit that take an interruption for an error.
- M30-P04: the manual, what `lico archive` says of these records, the close of the milestone.
