# M30 - A Conversation Lives Where The Work Was Done

- Status: done (closed on 2026-12-23 with `lico 0.10.3`, pull requests #42 to #45; opened again the same day by the owner's word for what it left undone; closed again the same day with `lico 0.10.11`, after the phases M30-P05 to M30-P12; M30-P13 added the same day by the owner's word on the report of M30-P12, `lico 0.10.12`; M30-P14 added on 2026-12-24 by the owner's word on the report of M30-P13, `lico 0.10.13`; M30-P15 added on 2026-12-25 by the standing word to go on, `lico 0.10.14`; M30-P16 added the same day by the same word, `lico 0.10.15`; M30-P17 added the same day by the owner's word on the report of M30-P16, `lico 0.10.16`; M30-P18 added the same day by the same word, `lico 0.10.17`; M30-P19 added the same day by the owner's word on the report of M30-P18, `lico 0.10.18`; M30-P20 added the same day as the next step that M30-P19 named, `lico 0.10.19`; M30-P21 added the same day as the next step that M30-P20 named, `lico 0.10.20`; M30-P22 added the same day as the next step that M30-P21 named, `lico 0.10.21`; M30-P23 added the same day for the follow-ups that M30-P22 named, `lico 0.10.22`; M30-P24 added the same day for faster guards, `xtask` hashing/graph, and parallel acceptance, `lico 0.10.23`; M30-P25 added the same day for under-ten-second held edits across `solid`, guards, and `suite`, `lico 0.10.24`)
- Version: 1.1.18
- Project: Lico
- Updated: 2026-12-25
- Follows: M29-P23 (`30f8433`, `lico 0.9.99`)
- Approved: the owner's answer A to the card OD-239 (2026-12-23), after his words of 2026-12-22: data of a session reached over ssh belongs in a path on that computer and is managed by searching there after connecting; data is kept in the home nearest to where the work was done
- Next gate: G3 (owner inspection); G4 is done phase by phase with the publication routine

## Goal

One answer to the question "where is this conversation kept": in the home of the computer where the work was done. A Claude or Codex conversation over ssh already follows it (the program writes its own record there, and Lico lists it over ssh). A Local LLM chat over ssh is the exception today: the model server keeps no conversation, so the host on this computer writes the record into its own state folder. This milestone moves that record to the other computer and lets the list and the word search read it there.

## Why now

The owner asked where a conversation over ssh is remembered (2026-12-22) and judged the place on this computer wrong for a session that works elsewhere. What was read from his running host that day: 20 sessions, 3 of them over ssh, all 3 Local LLM chats; their three records are small (9 KiB together), so the move is cheap now and grows dearer with every chat.

## What was measured before the plan (2026-12-23, read only, nothing written there)

| Question | Answer | Kept in |
|---|---|---|
| A new connection that runs one command | 0.27 to 0.32 s (5 runs) | scratch `measure_ssh_1.log` |
| One line over a connection that is held | median 0.2 ms for 200 bytes, 0.4 ms for 8 KiB, 9.7 ms for 1 MiB (20 round trips each) | scratch `measure_held_1.log` |
| The file system of the home there | a local one (`ext4`) | `measure_ssh_1.log` |
| Can a file lock be held there, and is a second holder refused | yes, and yes (`EWOULDBLOCK`) | `measure_ssh_1.log` |
| `python3` there | 3.10 | `measure_ssh_1.log` |

So a connection per written line would cost a third of a second each time, and a held one costs nothing that a person notices. The record is written through ONE held connection per session, and the program at its far end holds the lock on the file for as long as the session runs.

## Done when

1. The record of a Local LLM chat over ssh is a file in the home of that computer (`<state>/lico/kept/local/<session>.jsonl`, folder `0700`, file `0600`), written line by line as the conversation goes, and no copy of it is in the state folder of this computer.
2. A record that an earlier version kept on this computer is moved there at the next start of its session: copied, compared by its SHA-256, and only then removed here.
3. Two computers cannot write one record at once: the second is refused in plain words and its session does not start.
4. The chats kept on a computer are listed when the person is connected to it, and one of them can be opened again from another computer of the same person.
5. The word search finds words in the chats kept on the computer the person is connected to.
6. The limits hold: no file over 800 lines, the suite budget unchanged, component receipts match, no private path or name in a public file.

## What stays on this computer, in every phase

- What the window remembers: which conversation was in front and the folders visited (session numbers and paths, no conversation text).
- The host's list of its sessions (number, title, computer, folder, model). Its own log of the lines a window showed stays for every session of this computer and for Claude and Codex sessions over ssh; for a Local LLM chat over ssh it is kept in memory only since M30-P02 (the owner's answer B to the card OD-240), so no file of this computer holds a line of such a chat.
- Any key. A Local LLM server over ssh is used without a key (M29); nothing of a keyring is written there.

## Out of scope

- A Lico program installed on the other computer (the remote host of M18). The far end of the held connection is a short `python3` script that Lico sends each time.
- Where Claude and Codex write their conversations.
- `lico archive` copying the records of another computer to this one (it would put the text back here).

## Phases

| Phase | Scope | Target version | Status |
|---|---|---|---|
| M30-P01 | The record there: the held connection with its lock (`lico-ssh`), the record component takes a place that is not a file of this computer (`lico-convo`, `lico-local`), the host gives it, the move of a record of an earlier version, the removal when a session is deleted | `0.10.0` | done ([report](../../../reports/202612/20261223/20261223_03_M30-P01_remote_record_report.md)) |
| M30-P02 | The list: the chats kept on a computer are cards when the person is connected to it; a card opens the chat again with the lines of its record | `0.10.1` | done ([report](../../../reports/202612/20261223/20261223_05_M30-P02_chats_kept_there_report.md)) |
| M30-P03 | The word search reads the chats kept on the computer the person is connected to | `0.10.2` | done ([report](../../../reports/202612/20261223/20261223_07_M30-P03_words_kept_there_report.md)) |
| M30-P04 | The manual, what `lico archive` says of these records, the close of the milestone | `0.10.3` | done ([report](../../../reports/202612/20261223/20261223_09_M30-P04_close_report.md)) |

## Phases after the close

The owner's word of 2026-12-23, on reading the close: go on as recommended (the card OD-241 = A: the copies of the archive stay), improve what was not done and the limits, and stop the window writing log lines that say nothing new. One phase for each thing, in this order; a later phase gets its plan when its turn comes, and its scope is what its plan says.

| Phase | Scope | Target version | Status |
|---|---|---|---|
| M30-P05 | The window writes its state line when it says something new, not after every answer of the host (the owner's report) | `0.10.4` | done ([report](../../../reports/202612/20261223/20261223_11_M30-P05_state_line_report.md)) |
| M30-P06 | After a restart of the host the tab of a chat kept on another computer shows its lines without the person typing first | `0.10.5` | done ([report](../../../reports/202612/20261223/20261223_13_M30-P06_shown_when_looked_at_report.md)) |
| M30-P07 | The test of the record that fails now and then, and the reads with a time limit that an interruption can cut short | `0.10.7` | done, after M30-P08 ([report](../../../reports/202612/20261223/20261223_15_M30-P07_interrupted_reads_report.md)) |
| M30-P08 | The modules of the host program name each other one way again, and the rule that says so is run when what it reads changes (the owner's mid-check of 2026-12-23: M30-P02 made a cycle of nine modules) | `0.10.6` | done ([report](../../../reports/202612/20261223/20261223_17_M30-P08_one_way_host_report.md)) |
| M30-P09 | The word search on the other computer also reads the Claude and Codex conversations of your accounts there, and goes on inside a long record | `0.10.8` | done ([report](../../../reports/202612/20261223/20261223_19_M30-P09_words_of_programs_there_report.md)) |
| M30-P10 | What a person is told before a chat that another computer also opened is deleted | `0.10.9` | done ([report](../../../reports/202612/20261223/20261223_21_M30-P10_told_before_a_shared_chat_is_deleted_report.md)) |
| M30-P11 | Every stand-in program of a test is written through a child, and a rule refuses a test that writes one itself (found by the gate of M30-P07: "Text file busy" in a test of `lico-screen-tools`; read: 29 places in 20 files, and two copies of the helper) | `0.10.10` | done ([report](../../../reports/202612/20261223/20261223_23_M30-P11_stand_ins_written_through_a_child_report.md)) |
| M30-P12 | A component's manifest whose only change is its version line selects the tests its sources select (found by M30-P09: the version line of `lico-cli` selects 192 files of the suite, its usage text 19); and the repair of two tests of the selection that were red on `main` | `0.10.11` | done ([report](../../../reports/202612/20261223/20261223_25_M30-P12_version_line_selects_what_its_sources_select_report.md)) |
| M30-P13 | A change inside a source file of a component that its own tests hold runs no test of the modules that use the component: a measure of which files those are, a record that has to be earned, a rule of the selection, and a cage for every changed source (the owner's word on the report of M30-P12: when the contract is solid, a change of `lico-core` must not run most of the suite) | `0.10.12` | done ([report](../../../reports/202612/20261223/20261223_27_M30-P13_a_solid_file_keeps_its_users_out_report.md)) |
| M30-P14 | The small files of the kernel are held by its own tests: eight more source files of `lico-core` are solid (the tests of their rules written in the component, four tests in the code that no input could reach taken away), and the measure empties its scratch truly (the owner's word on the report of M30-P13: go on with the next step) | `0.10.13` | done ([report](../../../reports/202612/20261224/20261224_02_M30-P14_the_small_files_of_core_are_solid_report.md)) |
| M30-P15 | The operations of the kernel are held by its own tests: `core.rs` of `lico-core` is solid (30 tests in the component, on a state built by hand, with a stand-in for the agent and the stop in a process of its own), and a record of M30-P14 that held by chance is repaired (the standing word to go on, for the next step the report of M30-P14 named) | `0.10.14` | done ([report](../../../reports/202612/20261225/20261225_02_M30-P15_the_operations_of_the_kernel_are_solid_report.md)) |
| M30-P16 | The session of the kernel is held by its own tests: `session.rs` of `lico-core` is solid (16 tests in the component, on sessions built by hand), so every file of the kernel that can be measured is solid, and three tests that could fail by the order of the threads judge themselves in a process of their own (the standing word to go on, for the next step the report of M30-P15 named) | `0.10.15` | done ([report](../../../reports/202612/20261225/20261225_04_M30-P16_the_session_of_the_kernel_is_solid_report.md)) |
| M30-P17 | The measure is paid once: the check before a publication no longer measures the records of the phase again, no test of the kernel waits out a constant of the code, and the measure runs the tests inside the library first (the owner's word on the report of M30-P16: take away the repeated measure and the waits that are not needed) | `0.10.16` | done ([report](../../../reports/202612/20261225/20261225_06_M30-P17_the_measure_is_paid_once_report.md)) |
| M30-P18 | The keys are held by their own tests: the four source files of `lico-creds` (the wire, the keyring, the list, the command) are solid, by tests against a stand-in bus written by its own hand and the command in a process of its own; an answer that could be read without an end is refused (the owner's word on the report of M30-P16: after the faster measure, go on with `lico-creds`) | `0.10.17` | done ([report](../../../reports/202612/20261225/20261225_08_M30-P18_the_keys_are_held_by_their_own_tests_report.md)) |
| M30-P19 | A small change is checked in seconds: a change of the records runs the tests of the records and not those of the tool, and the look at the records that every commit runs takes half a second (the owner's word on the report of M30-P18: a change should be done in about ten seconds with its build) | `0.10.18` | done ([report](../../../reports/202612/20261225/20261225_10_M30-P19_a_small_change_is_checked_in_seconds_report.md)) |
| M30-P20 | The measure of a file of the kernel is short: the measure says where its time goes, the tests of the stop no longer wait out the times of the host, and a fault no longer holds the tests of `core.rs` | `0.10.19` | done ([report](../../../reports/202612/20261225/20261225_12_M30-P20_the_measure_of_a_file_of_the_kernel_is_short_report.md)) |
| M30-P21 | What was measured is not measured again: the measure keeps what it found of each fault and runs a fault only when its own function changed | `0.10.20` | done ([report](../../../reports/202612/20261225/20261225_14_M30-P21_what_was_measured_is_not_measured_again_report.md)) |
| M30-P22 | Batched stale receipts (`xtask test --stale --record`), `surface_hash` component receipts with `rust-lld`, `lico-ssh` timing fix, and proof-preserving `lico_measure` fastpaths | `0.10.21` | done ([report](../../../reports/202612/20261225/20261225_16_M30-P22_batched_receipts_and_gate_report.md)) |
| M30-P23 | Runner hygiene (child stdin `Stdio::null()` and per-run `TMPDIR` cleanup) and `arch_guards` split with narrowed `XTASK_READS` selection and receipt caching | `0.10.22` | done ([report](../../../reports/202612/20261225/20261225_17_M30-P23_xtask_narrow_and_runner_hygiene_report.md)) |
| M30-P24 | Batched git blob reads in `test_no_hidden_characters.py`, `OnceLock` caching / zero-alloc `graph::starts_with` / parallel hashing in `lico-xtask`, and parallel acceptance clones with bundled `ld.lld` | `0.10.23` | done ([report](../../../reports/202612/20261225/20261225_18_M30-P24_fast_guards_and_acceptance_report.md)) |
| M30-P25 | Incremental `solid` mirroring, single-pass lexing, and `opt-level=0` `lico-core` gate override, git-batched `test_tab_press_rule.py` and regex `test_no_hidden_characters.py` fast paths, lazy Rust scan, `pygraph` disk cache, and `suite` hash reuse | `0.10.24` | done ([report](../../../reports/202612/20261225/20261225_19_M30-P25_under_ten_seconds_report.md)) |

## Notes

- 2026-12-25: M30-P16 is done (`0.10.15`). Nothing a person sees changed. `session.rs` is solid (79 of 79 small faults noticed by the kernel's own tests, 32 before); the own tests of `lico-core` notice 440 of 440 and 13 of its 17 source files are solid, the four others holding no place the measure changes. A change inside `session.rs` selects 4 of the 212 files of the suite (158 before). The first caged measure was refused because a test of the kernel failed as the tree was: three tests read a mark of the whole process that other tests set on other threads; `0.10.13` and `0.10.14` were published so. Each of the three judges itself in a process of its own now. Left in the milestone: the other components, `lico-creds` first.
- 2026-12-25: M30-P17 is done (`0.10.16`). Nothing a person sees changed. The owner asked why a phase takes about thirty minutes and then said to take away the repeated measure and the waits that are not needed. The check before a publication no longer measures the records again (15 min 7 s for M30-P16); the kernel's tests take 2.7 s (5.0 s: one test waited out the five seconds of a replay); the measure runs the tests inside the library first, and the 13 records of the kernel were measured again in 9 min 33 s (15 min 30 s), 440 of 440. Given up: a record that holds by chance is no longer found at the publication.
- 2026-12-25: M30-P18 is done (`0.10.17`). Nothing a person sees changed. `lico-creds`, where a secret passes, was the weakest of the components: its own tests noticed 10 of 102 small faults. They notice 86 of 86 now (the first caged measure, 66 s), by 31 more tests: the wire as bytes, the keyring against a stand-in service, the command in a process of its own. Found by reading the reader for those tests and repaired: an answer naming an array of structures without a member was read without an end. 77 records of solid files (73). The gate of this phase found a test of the suite that fails on the tree as committed since `0.10.14` (it asked the real tree about `core.rs` and passed only while the tests of the kernel differed from the last commit); it is repaired, and the check before a publication runs the guard tests on the committed tree.
- 2026-12-25: M30-P19 is done (`0.10.18`). Nothing a person sees changed. The owner said a change should be done in about ten seconds with its build. Measured with a real change of one line: the build and the component's own tests take 2.6 s (7.8 s for the kernel) and always did; the gate of a small held file took 35.6 s and takes 6.2 s, and the whole from the edit to the end of the gate 16.2 s (about 43 s). The largest file of the kernel takes 255.7 s: its measure (198.3 s) and the own tests of the ten components that depend on it (35.4 s).
- 2026-12-25: M30-P20 is done (`0.10.19`). Nothing a person sees changed. The measure was made to say where its time goes, and said: four faults of `core.rs` held the tests for sixty seconds each, five waited a constant of twenty, and every fault paid 2.3 s of two tests of the stop that waited out the times of the host. The kernel's own tests take 0.42 s (2.70 s), the measure of `core.rs` 106.2 s (198.3 s), the whole kernel 6 min 58 s (15 min 30 s). A line inside `core.rs` still takes 223.3 s to the end of the gate, with the receipts of all twelve stale components recorded (84.6 s), which the trial of M30-P19 had not done.
- 2026-12-25: M30-P21 is done (`0.10.20`). Nothing a person sees changed. The measure keeps what it found of each fault, named by the function the fault stands in, and takes it again while that function, the promise of the file and every line of the tests of the component are as they were. One line changed in `core.rs`: 1 fault run and 99 taken, 6.9 s (106.2 s), and the whole measure of the same tree said the same. A test added to the kernel: no fault run, 7.4 s (417.9 s). A line inside `core.rs` takes 155.5 s to the end of the gate (223.3 s); 105.0 s of it is the receipts of twelve components.
- 2026-12-25: M30-P22 is done (`0.10.21`). Nothing a person sees changed. Option A batches stale receipt recording in `lico-xtask` (`test --stale --record`, 18.48 s at `jobs=4` for 12 components vs 75.39 s warm sequential and 105.0 s in M30-P21). Option B adds `surface_hash` to all 53 component receipts (77/77 cross-language parity, `mismatches=0`, `rs_mismatches=0`), enables `rust-lld` in `compile_many`, and raises `lico-ssh`'s `answer_secs` timeout from 1 s to 3 s (10/10 passes). Proof-preserving fastpaths in `lico_measure` (`git_index_digests`, statement-only `pygraph`, lazy `python_deps`, batched `git cat-file --batch`, `solid`/`suite`/`receipts` fastpaths) bring a warm held edit in `core.rs` from 155.5 s to 17.20 s (16.27 s without the duplicate `stale` pre-check) and in `creds.rs` to 8.43 s. Non-held literal edit in `core.rs` still stales all 12 dependents and fails `surface-check`.
- 2026-12-25: M30-P23 is done (`0.10.22`). Nothing a person sees changed. `tools/xtask/src/runner.rs` closes child stdin (`Stdio::null()`) so `lico-terminal` passes cleanly without external redirection (46 passed, 7.55 s, peak 8.9 MiB) and allocates a per-run `TMPDIR` subdirectory with Drop cleanup under the configured non-rotational `job_tmp` so `lico-board` runs 116 passed in 1.48 s (peak 17.6 MiB, 0 leftover entries). `arch_guards.rs` splits out of `tools.rs` (10 passed in 1.00 s warm vs 6.6 s for all of `lico-xtask`), and `testmap.py`/`suite.py` narrow `XTASK_READS` selection to `arch_guards` with `xtask_arch` receipt caching. Warm held edit in `core.rs` drops from 17.20 s to 12.58 s (11.66 s without the duplicate `stale` pre-check) and `suite run` peak memory drops from 554.8 MiB to 373.4 MiB. Non-held literal edit in `core.rs` still stales all 12 dependents and fails `surface-check`.
- 2026-12-25: M30-P24 is done (`0.10.23`). Nothing a person sees changed. `tests/test_no_hidden_characters.py` batches clean tracked blobs via `git cat-file --batch` with dirty overlay and `REPO`-only caching (`0.76 s - 0.94 s` standalone). `lico-xtask` caches `HOST_GRAPH`/`KERNEL_TEXT` via `OnceLock` in `arch_guards.rs`, removes `Vec<char>` allocation from `graph::starts_with`, adds zero-copy `decode_text_lossy`/`AnalyzedSource` in `solid_surface.rs`, and parallelizes local hashing in `components.rs` (`HASH_THREADS = 4`). Warm `arch_guards` drops to `0.31 s - 0.32 s` (`0.38 s - 0.39 s` cargo wall), `xtask stale` to `0.20 s`, `xtask verify` to `0.22 s - 0.23 s`, and warm `core.rs` held edit to `12.44 s` full (`12.18 s` w/o dup `stale`) / `11.31 s` receipt-warm (`11.01 s` w/o dup `stale`). `build-release.sh` auto-detects bundled `ld.lld` and `test_single_executable.py` runs both reproducibility clones in parallel under fast scratch (`199.90 s` -> `79.71 s` in slice verification, `Linker: LLD 22.1.2`). Non-held literal edit in `core.rs` still stales all 12 dependents and fails `surface-check` (`1.03 s`).
- 2026-12-25: M30-P15 is done (`0.10.14`). Nothing a person sees changed. `core.rs` is solid (91 of 91 small faults noticed by the kernel's own tests, 11 before); the own tests of `lico-core` notice 393 of 440 (89.3 %) and 12 of its 17 source files are solid. A change inside `core.rs` selects 4 of the 212 files of the suite (151 before). Measuring the records of the kernel again found that the record of `hooks.rs` held by chance of the order of threads; it has a sure test now. Left: `session.rs` (47 faults).
- 2026-12-24: M30-P14 is done (`0.10.13`). Nothing a person sees changed. The own tests of `lico-core` notice 292 of 440 small faults (66.4 %; 219 of 448 before) and 11 of its 17 source files are solid (3 before): 35 tests were written in the component for rules that had none there (the log after a restart, the exchange between agents, the parts, the wire), and four tests in the code that no input could reach were taken away. A change inside each of the eight files selected 151 to 170 files of the suite and selects 4. The scratch folder of the measure is emptied truly (a folder a test locked stayed before; the report of M30-P13 had said otherwise). Not done: `core.rs` and `session.rs` (148 faults nobody in the component notices).
- 2026-12-23: the version goes from `0.9.99` to `0.10.0` by the carry of the version rule (the patch has filled to 99); it is no minor raise by choice.
- 2026-12-23: the costs the owner accepted with answer A are kept in view by the plans: nothing of a chat kept elsewhere can be read while that computer is off; the text lies on a computer whose administrator can read it; the record folder and its files are open to their owner only.
- 2026-12-23: M30-P01 is done (`0.10.0`). Beyond its plan it got two things that the work showed to be needed: a connection that was lost is made again at the next line (and the session refuses to write when the record was changed meanwhile), and the removal of a record waits up to 30 s for the lock of the session that is just ending. What it leaves for P02: a record whose computer does not answer at the moment its session is deleted stays there, and nothing lists it yet.
- 2026-12-23: the question of the host's log of shown lines is the card OD-240 (posted after M30-P01 was published). M30-P02 does not wait for it.
- 2026-12-23: the owner answered the card OD-240 with B: no log of shown lines is kept on this computer for a Local LLM chat over ssh, and a log already kept here is removed after the lines were shown from the record once. It became step S7 of M30-P02. How "shown from the record once" was built: the log an earlier version kept is removed at the first start that read the record there with the conversation in it (its lines are on the screen at that moment and stay there from memory), and never while that computer does not answer or while the record there is not the conversation of this computer.
- 2026-12-23: M30-P02 is done (`0.10.1`). Beyond its plan: each line of the record says when it was said (the times of a conversation shown again come from the record, so a record written by `0.10.1` is not opened by `0.10.0`); a session is told the name of its own record after its first start, so that a record deleted from elsewhere is said to be gone; two causes of tests that failed now and then were found and repaired (an interrupted read taken for a closed connection, a stand-in program started while it was still open for writing). What it leaves: after a restart of the host the tab shows one line until the conversation goes on (reading the record when the tab is opened would show it at once and costs a connection per tab); deleting a chat that was opened from a second computer deletes it for the first too.
- 2026-12-23: M30-P03 is done (`0.10.2`). The word search of the chats kept on another computer runs there, as the owner said ("managed by searching there after connecting"): the window searches the computer the left side is on, the words go on the standard input of the call and never on a command line, and what comes back is judged again here with the values of secrets hidden. What it leaves: there is no index there (the records are read at each search, 3 s and 64 MiB a call, then "More"); the Claude and Codex conversations of that computer are listed in Chats but their words are not searched; the two computers are not searched in one list.
- 2026-12-23: M30-P04 is done (`0.10.3`) and closes the milestone. Found while preparing it: the archive (`lico archive`) had copied the record of such a chat while it was a file of this computer, and keeps that copy after the move, because it never deletes what it kept. The phase removes nothing; the status of the archive says what it does not copy and counts the copies that stay. Whether they stay is the card OD-241.
- 2026-12-23: the owner read the close and said to go on as recommended, to improve what was not done and the limits, and to improve one more thing he saw: the lines `lico gui` leaves keep coming though they say nothing new. The card OD-241 is decided A by that word (nothing is removed from the archive). The milestone is open again for the phases from M30-P05 on; "When done" below is the close of the first four phases and gets a second part when these are done.
- 2026-12-23: M30-P05 is done (`0.10.4`). What repeated was one line of the window's own state, written after every answer of the host, once a second: 29 of the 32 lines of 30 quiet seconds. It is written now when it says something new, or when a command asked for it.
- 2026-12-23: the owner asked for a mid-check: the tests grow, does the work go against the modular structure? Measured: the tests grew by 73 since the end of M29 (4,379 to 4,452, 1.7%), which is not the trouble; what a change makes run again is. M30-P01 and M30-P02 let the hubs of the host call the adapter `local` by name for the record kept on another computer, and the adapter named `ipc` and `folders` back: one cycle of nine modules where there was none, and 32 of the 60 source files of the host program selected more than 100 files of the suite (7 of 58 at the end of M29). Of the six gates of M30 until then, three ran 800 tests or more (P02 852, P03 889, P06 804) and one 642 (P01); the two others 85 and 169. The first report of the mid-check said nothing held the count of cycles. That was wrong: the rules are in the tools' own tests and five were red from M30-P01 on, but only a change of the tools selected them.
- 2026-12-23: M30-P08 is done (`0.10.6`) and was put before M30-P07, whose gate ran the whole suite (it renames a test file) and so met the red rules; M30-P07 is finished and follows as `0.10.7`. The kernel has three more events for its parts, the adapter gives its own part, the check of a completed request is one function of `ipc` for both doors, and the port says which kinds are the model server driver's. Cycles 1 to 0; files of the host program that select more than 100 suite files, 32 of 60 to 7 of 60. A change of what the rules of the graph read now selects them. What stays as it was at the end of M29: five components whose change selects more than 100 suite files (`screen-tools`, `creds`, `chats`, `core`, `calls`), and the code of the record kept on another computer is in the host program, not in a component of its own.
- 2026-12-23: M30-P07 is done (`0.10.7`), on top of M30-P08. A read of a socket with a time limit that the system interrupts is read again in the guard of the browser tab, the HTTP door of the host and the words with the keyring (`lico-proxy 0.4.3`, `lico-creds 0.0.2`, `lico-llm-fake 0.1.1`), and a rule of the guard tests refuses a new read that forgets it. What interrupts was found: the end of a child process while its parent thread has its signals blocked (20 of 20 in a program of its own, 0 of 20 with the signal open). The test of the record that failed twice was not made to fail in 400 runs with the times written down, and its cause is not found; one more case of the same kind was seen once in a unit test of the host while the machine was very busy (M30-P08). No time limit was raised.
- 2026-12-23: M30-P13 is done (`0.10.12`). Nothing a person sees changed. The owner's condition was measured: the own tests of `lico-core` notice 219 of 448 small faults (48.9 %), so for half of what it does the tests of its users are the contract; over the 50 components that could be measured, 6,148 of 8,790 (69.9 %), and 63 of 302 source files are solid. A change inside a solid file selects no test of the users (summed over the 63 files: 1,940 files of the suite before, 252 now). The first surveys ran changed sources without a cage; one ended its own build by a signal, the surveys were stopped, nothing was found damaged, and every changed source now runs in a cage (writes, signals, time, environment). Not done: the files that are not solid; three components that cannot be measured in the cage.
- 2026-12-23: M30-P12 is done (`0.10.11`). Nothing a person sees changed. A component's manifest that differs only in its version line or in the dependencies of its tests selects the component's own tests and the receipts (summed over the 53 components: 2,273 files of the suite before, 227 now; the two components that read their version select what the reading source selects). Two tests of the selection were red on `main` and no gate had run them: the list of the components lacked `lico-testkit` (M30-P11), and a change of the ssh component selected 47 files against a bound of 45 (M30-P09). A file that enters the tree now selects the tests that read which files exist; the test of the word search on another computer moved, as it is, to the file of the ssh window, and the bound holds at 45 without being raised. Red runs: 16 of 16 noticed. Found on the way: a red run can leave a compiled file of the broken source that Python takes for the file put back; the red runs keep none now.
- 2026-12-23: M30-P11 is done (`0.10.10`). Nothing a person sees changed. A program a test process wrote itself could not be run at once 240, 232 and 247 times of 2,000 while 8 other threads started programs ("Text file busy"); written through a child, 0 of 2,000, three times. One helper for tests only (`lico-testkit` `0.0.1`: `stand_in`, `copied`) took the place of two copies and of 29 places in 20 files that wrote or copied a program themselves, and a text rule of the guard tests refuses the forms (29 on the tree before, 0 now; five places put back were each named). The red run of the helper's own test found that the test had no teeth (it ran the stand-in after a copy, 2 ms later); it runs each at once now and fails for a helper that writes or copies itself. Gate: 856 tests in 192 files, 182.8 s, peak 1,166.1 MiB.
- 2026-12-23: M30-P10 is done (`0.10.9`). The question of the deletion of a chat kept on another computer names that computer and says that the removal reaches every computer that opened it; a chat that another Lico has open is not deleted (`record_held`, nothing changed here or there); a computer that does not answer is named after the deletion, and its record is not removed later behind that sentence. The kernel asks its parts before a deletion with no lock held. Measured on the real shared server with two hosts: refused in 2.29 s three times of three, deleted in 0.29 s after the holder let go, the files gone 0.58 s later, nothing left there. The picture of the window showed one more thing, repaired: the card of a deleted chat stayed "open" in a tab that was gone. The change of the kernel and of the protocol selected most of the suite (see the report).
- 2026-12-23: M30-P09 is done (`0.10.8`). The word search on another computer reads, there, the conversations Claude and Codex wrote under the accounts of that computer this Lico knows, in one list with the Local LLM chats, and a page that ends inside a long record names the byte it stopped at. Measured on the real shared server (nothing started there, everything removed): 0.29-0.30 s a search, a record of 1,272 MiB read to its last line by the third page. The real measure found that `lico find` never printed the place of the next page although the specification said so; repaired. The word search no longer passes through the host's door to ssh. Found and not repaired: the version line of the manifest of `lico-cli` selects the whole suite (M30-P12).

## When done

Closed on 2026-12-23 with `lico 0.10.3`. Each point of "Done when", and where it was shown:

| Point | Shown by |
|---|---|
| 1. The record is a file in the home of that computer, written line by line, and no copy of it is in the state folder here | M30-P01: the tests of `lico-ssh` `ssh_record` and of the host, and the real measure on the real shared server (the file there with `0700`/`0600`, nothing here). Since M30-P02 the log of shown lines of such a chat is not a file here either (the owner's answer B to the card OD-240) |
| 2. A record of an earlier version is moved: copied, compared by SHA-256, then removed here | M30-P01: the tests of the move (a copy that fails changes nothing here and leaves nothing there) and the real measure |
| 3. Two computers cannot write one record at once | M30-P01: the lock held by the far end, the second refused in plain words; M30-P02 real measure: an open while the first held it was refused (`record_held`) |
| 4. The chats kept on a computer are listed when the person is connected to it, and one can be opened from another computer | M30-P02: cards of the Chats tab, `lico chat list --ssh-host`, `lico session create --kind local --ssh-host HOST --resume NAME`; real measure with two hosts of their own as two computers |
| 5. The word search finds words in the chats kept on the computer the person is connected to | M30-P03: the magnifier and `lico find WORDS --ssh-host HOST`; real measure 0.29 to 0.32 s a call |
| 6. The limits hold | the gate of each phase (no file over 800 lines, the budget of the suite unchanged, every receipt matches, the scans of the publication routine) |

What did not get done, said as it is:

- **The owner has not looked at it yet (G3).** His running host and window are of an earlier version. After he starts the new one, each of his three Local LLM chats over ssh moves its record to its computer at its first start.
- **The archive keeps what it copied before the move** (found in M30-P04). Words of those three chats, as they were at the last pass before the move, stay in the archive folder; nothing removes them. The card OD-241 asks whether they stay (recommended) or go.
- **After a restart of the host the tab of such a chat holds one line** until the conversation goes on (typing, or Ctrl+R); the lines of tool calls and the notices that are not part of the conversation are not shown again.
- **Nothing of such a chat can be read while that computer is off**, and its administrator can read the text there: the costs the owner accepted with answer A.
- **Not searched by words there**: the Claude and Codex conversations of that computer. The two computers are not searched in one list, and there is no index there (3 s or 64 MiB a call, then "More").
- **Deleting a chat that was opened from a second computer deletes it for the first too**: since `0.10.9` (M30-P10) the question says so, a chat another Lico has open is not deleted, and a record whose computer does not answer is said to stay there (it is listed as a card when the computer is back, and can be deleted from there). What is left: a second computer can still open the chat between the question and the removal (the removal gives up after 30 seconds, said only in the host's own output), and a session that runs here with a lost connection is not asked about.
- **One rare failure of a test of `ssh_record`** (the first line added to a silent far end, 2 in some 300 runs) stays open: its cause was not found. What interrupts a timed read on this machine was not identified either; the read of the model server takes it up again now, and some 30 other timed reads of the tree were not looked at.
- **The suite uses a stand-in for `ssh`.** The real computer was measured by the real measures of the phases, which are kept in their scratch folders and are not run by the suite.

## When done, after the phases M30-P05 to M30-P12

Closed again on 2026-12-23 with `lico 0.10.11`. What the owner asked for on reading the first close, and where each was done:

| Asked | Done by |
|---|---|
| The window writes log lines that say nothing new | M30-P05 (`0.10.4`): a state line is written when it says something new (32 lines in 30 s before, 4 now) |
| After a restart of the host the tab of a chat kept on another computer holds one line | M30-P06 (`0.10.5`): the conversation is shown when the tab is looked at, by a look that holds nothing there |
| The mid-check: is the modular structure going backwards | M30-P08 (`0.10.6`): a cycle of nine modules made by M30-P02 is gone (zero again), and the rules of the module graph run when what they read changes |
| The rare failures of timed reads | M30-P07 (`0.10.7`): an interrupted read is read again in three places, by rule; what interrupts was found |
| The Claude and Codex conversations of another computer are not searched | M30-P09 (`0.10.8`): searched there, in one list with the Local LLM chats; a long record is gone on with by pages |
| A deletion reaches every computer that opened the chat, and nothing said so | M30-P10 (`0.10.9`): the question says it, and a chat another Lico has open is not deleted |
| "Text file busy" in tests | M30-P11 (`0.10.10`): one helper for tests, 29 places turned, a rule |
| A version line runs most of the suite | M30-P12 (`0.10.11`): it selects the component's own tests; two tests left red on `main` by M30-P09 and M30-P11 repaired |

What did not get done, said as it is:

- **The owner has not looked at it yet (G3)**, as at the first close.
- **Two phases left a test red on `main`** (M30-P09 the bound of the ssh component, M30-P11 the list of the components), for hours each, because their gates did not run the file that holds them. M30-P12 repaired both and the miss that hid them.
- **Five components still select most of the suite** when a source of theirs changes (`lico-chats`, `lico-cli`, `lico-creds`, `lico-screen-tools` 192 files, `lico-core` 170), and some 1,700 lines of record code are still in the host program: most phases of this milestone ran 642 to 889 tests in their gate for that reason (M30-P04 ran 85, M30-P05 169), more than the 100 a development turn the owner set on 2026-11-26.
- **Every bound on the number of selected files stands at its value**: a new test file in a wide area breaks one, so a test must be put into a file that is there (as M30-P12 did). A bound in tests or seconds would not have this fault; it is not built.
- **The search there**: `More` is pressed by the person; `.jsonl.zst` records of Codex and the conversations of agy there are not searched; opening a hit of Claude or Codex there was not done for real (a test of the window's request holds it).
- **The deletion**: between the question to the other computer and the removal another Lico can still open the chat; a running session whose connection was lost is not asked.
- **The rare failure of a test of `ssh_record`** (the first line added to a silent far end) stays open: its cause was not found.
- **The text rules read text**: the rule of M30-P11 does not see a file written in one function and made runnable in another; the tests in Python are not looked at.

## After the second close: M30-P13

Added on 2026-12-23 by the owner's word on the report of M30-P12, `lico 0.10.12`. It answers one remark (a change of `lico-core` runs most of the suite though a solid contract should keep its users out) with a measure and a rule; what it did not do:

- **Most files are not solid.** 63 of 302 source files of the components. The wide run stays for the others, and it is right there: the tests of the users are their contract. The list of faults nobody noticed (2,642) is the list of tests to write, smallest files of `lico-core` first.
- **Three components cannot be measured in the cage** (`lico-sandbox`, `lico-screen`, `lico-search`): their own tests write under `/tmp` or `/dev/shm`, which the cage refuses.
- **The surveys before the cage were a mistake of the lead**, said in the report with what was looked over afterwards.

## After the second close: M30-P14

Added on 2026-12-24 by the owner's word on the report of M30-P13 (go on with the next step), `lico 0.10.13`. It makes eight of the fourteen files of `lico-core` that were not solid solid; what it did not do:

- **`core.rs` and `session.rs`** hold 148 of the 148 faults of `lico-core` that its own tests do not notice. Their tests live with the host and need its modules through the two ports; moving them is the next phase, and until then a change of either file runs the tests of the 51 modules that name the kernel.
- **The other components** are as M30-P13 measured them (60 of 285 source files solid outside `lico-core`); `lico-creds` (10 of 102 faults noticed) is the weakest.
- **Three components still cannot be measured in the cage.**

## After the second close: M30-P15

Added on 2026-12-25 by the standing word to go on, for the next step the report of M30-P14 named, `lico 0.10.14`. It makes `core.rs` solid; what it did not do:

- **`session.rs`** holds the 47 faults of `lico-core` that its own tests do not notice (68 before: the tests of the operations use it). Until it is solid, a change of it runs the tests of the 51 modules that name the kernel.
- **A record can hold by chance.** The measure runs each fault once; the record of `hooks.rs` was found so. Each record is measured again when its tests change and when it is published, and not several times on purpose.
- **The other components** are as M30-P13 measured them; `lico-creds` is the weakest.

## After the second close: M30-P16

Added on 2026-12-25 by the standing word to go on, for the next step the report of M30-P15 named, `lico 0.10.15`. It makes `session.rs` solid, and with it the kernel; what it did not do:

- **No rule of the tree keeps a new test from reading the mark of the process beside tests that set it.** The three that did are repaired; a fourth must be written the same way, and only the first step of the caged measure (the tests as they are, twice, in every copy) would find it.
- **Nine faults of the kernel are noticed by tests that then do not end.** They are counted as noticed and apart.
- **The other components** are as M30-P13 measured them, but `lico-creds`, which M30-P18 made solid (86 of 86).

## After the second close: M30-P17

Added on 2026-12-25 by the owner's word on the report of M30-P16 (take away the measure repeated before a publication and the waits that are not needed), `lico 0.10.16`. It changes how the work is done and nothing of the product; what it did not do:

- **A record that holds by chance is found later.** The second measure at the publication was what would have found one; `hooks.rs` of `0.10.13` was found when its tests changed, which still happens.
- **The gate (2 min 45 s) and the build from two clean clones (3 to 14 minutes) are as they were.** Each version line changes what that build reads, so each publication pays it; two phases published together pay it once.
- **The tests of the stop of the host take 2.7 s**, the real times of the stop.

## After the second close: M30-P18

Added on 2026-12-25 by the owner's word on the report of M30-P16 (after the faster measure, go on with `lico-creds`), `lico 0.10.17`. What it did not do:

- **No test speaks to a real Secret Service.** The stand-in answers what the tests tell it to; what the keyring of a desktop answers is seen only when a person stores a key, as before.
- **The branches that ask whether the input or the output is a terminal are not run** (a test has no terminal); they hold no place the measure changes.
- **One fault of the wire was noticed by a test that did not end.** The tool stopped it after 60 s and does not say which of the 54 it was.
- **The tests were written with the list of small faults at hand.** They state rules (a byte, a length, a word of refusal), but which rules were chosen follows what the measure changes.
- **A cold run of the suite is near its limit**: the first gate of this phase ran 924 tests in 186.6 s with one file skipped; the limit of a cold run is 180 s and stays.

## After the second close: M30-P19

Added on 2026-12-25 by the owner's word on the report of M30-P18 (a change should be done in about ten seconds with its build), `lico 0.10.18`. What it did not do:

- **The commit of a change inside a large held file is not near ten seconds**: `core.rs` takes 255.7 s, of which 198.3 s are its 91 small faults built and tried again (four of them wait sixty seconds for tests that do not end).
- **The components that depend on the kernel run their own tests again** when a held file of the kernel changes (35.4 s): their receipts name what they depend on.
- **What is of a phase and of a publication is as it was**: the version line, the scans, the guard tests on the committed tree, the build from two clean clones.

## After the second close: M30-P20

Added on 2026-12-25 as the next step that M30-P19 named, `lico 0.10.19`. What it did not do:

- **A change inside the largest file of the kernel is not near ten seconds**: 223.3 s to the end of the gate. A fault costs about two seconds of one core, the machine is full at twelve workers, and so the measure of a file is as long as its faults are many. What was measured must not be measured again; that is the next phase.
- **The receipts of the components a change makes stale are recorded one after another** (84.6 s for twelve).
- **Five faults of the kernel still hold the tests for the whole patience** (4 in `log.rs`, 1 in `session.rs`), and two wait a constant of twenty seconds.
- **One test failed once in 320 runs under 64 copies at once** (`a_line_that_could_not_be_written_to_the_agent_is_not_submitted`); its cause is not found.

## After the second close: M30-P21

Added on 2026-12-25 as the next step that M30-P20 named, `lico 0.10.20`. The state of the work on how long a change takes to check, the strategy of M30-P13 to M30-P21 and the order of what follows are in the [handoff](../../../plans/202612/20261225/20261225_15_M30-P21_handoff_a_change_checked_in_seconds_plan.md), written on the owner's word of the same day. What the phase did not do:

- **A change inside the largest file of the kernel is not inside ten seconds**: 155.5 s to the end of the gate. The kernel's own tests and the measure are 8.0 s together; the receipts of the twelve components the change makes stale are 105.0 s, recorded one after another. That is the next phase.
- **The first measure of a file in a working tree is whole**: what a measure found is kept in private files of that tree (437 s once for the kernel).
- **What is taken again is not asked whether the other functions of the file still lead the tests to it.** The records rested on the same thing between the files of a component; `verify` runs every fault and is there for a doubt.
- **The five faults that hold the tests, the two that wait twenty seconds and the test that failed once under load** are as M30-P20 left them.

## After the second close: M30-P22

Added on 2026-12-25 as the next step that M30-P21 named, `lico 0.10.21`. What it did not do:

- **`core.rs` is at 17.20 s warm (about 16.27 s without the duplicate `stale` pre-check; about 10.6 s excluding `cargo test -p lico-xtask`)**: not yet under ten seconds end-to-end when `lico-xtask` tests run.
- **Environmental follow-ups spotted during the full receipt refresh**: `tools/xtask/src/runner.rs` should redirect stdin (`Stdio::null()`) when spawning component test binaries so `lico-terminal` does not count an inherited PTY `fd 0`, and `xtask test --all`/`--stale` should route component test `TMPDIR` to NVMe so SQLite/fsync-heavy crates (`lico-board`, `lico-pages`, `lico-archive`) avoid HDD latency spikes.
- **The five faults that hold the tests, the two that wait twenty seconds and the test that failed once under load** are as M30-P20 left them.

## After the second close: M30-P23

Added on 2026-12-25 for the follow-ups that M30-P22 named, `lico 0.10.22`. What it did not do:

- **`core.rs` is at 12.58 s warm (about 11.66 s without the duplicate `stale` pre-check)**: remaining wall time is split between `solid measure` (5.16 s), `test --stale --record` (2.75 s), and `suite run` (3.68 s).
- **`arch_guards` takes 1.00 s warm in debug mode**: 5 of its 10 tests each re-run `graph::analyse(&hostd/lib.rs)`; sharing the parsed graph via `OnceLock` could cut it well under 0.5 s.
- **The five faults that hold the tests, the two that wait twenty seconds and the test that failed once under load** are as M30-P20 left them.

## After the second close: M30-P24

Added on 2026-12-25 for faster guards, `xtask` hashing/graph, and parallel acceptance, `lico 0.10.23`. What it did not do:

- **`solid measure` is now over half of the warm held-edit loop** (`~6.1 s` on `core.rs`, `~6.8 s` on `creds.rs`); copying and baseline test latency remain the primary targets to bring `core.rs` cleanly under `10 s`.
- **The five faults that hold the tests, the two that wait twenty seconds and the test that failed once under load** are as M30-P20 left them.

## After the second close: M30-P25

Added on 2026-12-25 for under-ten-second held edits across `solid`, guards, and `suite`, `lico 0.10.24`. Warm `core.rs` held edits now finish in `5.69 s` all-5 / `5.42 s - 5.45 s` receipt-warm (`8.23 s` cold mirror), and `creds.rs` in `5.04 s` warm (`5.96 s` cold mirror). What it did not do:

- **The five faults that hold the tests, the two that wait twenty seconds and the test that failed once under load** are as M30-P20 left them.
