# M31-P02 Report: A conversation is taken over at once and its home is found

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #67, main at ac66a288 (the line named #68 from the publication of M31-P02a until M31-P02b: the script took the report of M31-P02 for that of M31-P02a)
- Version: 1.0.4
- Plan: [M31-P02 plan](../../../plans/202612/20261225/20261225_22_M31-P02_a_conversation_is_taken_over_at_once_and_its_home_is_found_plan.md) (1.0.1)
- Branch: `phase/M31-P02-take-over-at-once`
- Verdict: pending (nothing of the window's look changed; the logs of the tests and of the measure with the real program are the evidence, and the inspection in the installed program is owed, see below)

## What a person sees

- A conversation that another program wrote a moment ago can be continued in Lico as soon as that program has ended. Before, it was refused for 180 seconds after its last write, whoever wrote it.
- While a Claude Code process of another program holds one conversation of a folder, the other conversations of that folder are free. Before, every conversation of the folder written after that process started was refused.
- `lico session create --kind claude --resume ID --cwd DIR` with no account named finds the home that keeps the conversation. Before, it went to the default Lico account and a conversation of the person's own home was not found there.

## What was asked, and what was found

The owner's word of 2026-12-25: every limit found in the take-over trial is repaired as the next milestone, and nothing running is stopped before that. These are the second and third of them (the wait of three minutes, the home that had to be named).

Read first, with the real program in a private home, a made-up key and an address of this machine that nothing answers (no model was asked): Claude Code 2.1.358 keeps a record of each of its processes in its home, and the record names the conversation the process holds now. It followed two `/clear` and a `/resume ID` in the same process, a headless run writes one too, it is removed at `/exit` and at a termination signal, and it stays behind when the program is killed. So a record says something only together with the process list, and that is how it is read.

## What was built

- **`components/chats/src/chats/held.rs`** (new, 193 lines). The records of a Claude home read against the processes: a record is of a process that runs here (same number, same start), of one that has ended, or of one counted on another machine or in another pid namespace. At most 512 files of 64 KiB, links never followed, files ending in `.json` only (the key file beside each record is never opened). And whether a transcript is kept on a disk of this machine, by the deepest mount that holds it.
- **`components/chats/src/chats/live.rs`** (312 lines). The three reasons, as the plan's table states them:
  - `process_has_session`: a process names the conversation on its command line, or its own record does.
  - `process_in_folder`: a process of the provider runs in the chat's folder and its record does not name another conversation; for a chat written in the last 180 seconds any such process counts (`claude -c` started after the last write may hold it).
  - `recent_write`: only while a writer cannot be ruled out (something could not be read whole, the folder is not known, a record counted elsewhere names it, the transcript is not on a disk of this machine, or the program is one whose processes are not looked at).
- **A process that has ended is not a process that cannot be read.** One that waits to be collected, or that ended between the reading of its stat line and of its folder, is left out. Before, such a process counted as unreadable; with the new rule it would have kept a fresh chat refused now and then, so it is removed by construction and not by a wait.
- **`chats::homes_of` and its use at `session.create`** (`src/host/hostd/src/new_session.rs`). A creation that names a conversation of Claude or Codex with a folder and no account is given the home that keeps it, when exactly one does. None or several: the rule of a new session, as before.
- `lico 0.10.26`, `lico-chats 0.0.4`.

## The tests

| Test | What it pins |
|---|---|
| `held.rs`: `a_record_names_its_conversation_and_its_process_only_when_it_is_counted_here` | a record of another machine or namespace names a conversation and no process |
| `held.rs`: `the_records_of_a_home_are_read_against_the_processes_and_a_record_that_cannot_be_read_is_told` | runs, ended, elsewhere; a record of ours is left out; a half record makes the reading not whole; the key file beside the records is not opened |
| `held.rs`: `a_file_is_on_a_disk_here_by_the_deepest_mount_that_holds_it` | a network mount under a local one is far, a local one under a network one is here |
| `live.rs`: five tests of `judge` and of the stat line | each line of the plan's table of reasons |
| `tests/test_running_elsewhere.py`, first test | a chat written seconds ago is free; a record of another machine keeps it refused (`recent_write`); a record left behind by an ended process holds nothing |
| second test | a record of the process in the folder names one chat (`process_has_session`) and frees the other chat of the folder |
| third test | a chat is refused by id and as the latest while `claude -c` runs in its folder, New stays allowed, and it resumes less than 60 seconds after its last write once that process has ended |
| fourth test (new) | a conversation of the own home opens there with no account named; one of the default account and one that no home keeps go to the default account |
| `tests/test_running_elsewhere_window.py`, `tests/test_chat_list_polish.py` (changed) | the window's mark and hint of a live chat, now with a program that really waits in the folder or names the chat; nothing they ask was taken out |

The component has 74 unit tests and 2 contract tests (76 passed, 0.89 s, peak 76.4 MiB); 6 unit tests are new.

## The numbers

| Run | What was in the tree | Selected | Result | Time |
|---|---|---|---|---|
| `unit_1.log` | the two files of the component | 8 unit tests | 8 passed | 3.2 s with the build |
| `targeted_1.log` | the code, six end-to-end files | 18 tests | 1 failed, 17 passed: the window test still relied on the write alone | |
| `gate_1.log` | all of the phase | 918 tests in 193 files | 2 failed, 916 passed (below) | 184.5 s, peak 1,284.8 MiB; build 32.0 s and 21.9 s |
| `solid_again_1.log` | the record of `kin.rs` measured again | 9 changes | 9 of 9 noticed | 11.9 s |
| `targeted_2.log` | the two repaired, the two files of the rule | 16 tests in 4 files | 16 passed | 6.8 s, peak 509.4 MiB |
| `gate_2.log` | as committed | 23 tests in 4 files, 193 files skipped by the receipts of the runs above | 23 passed, every receipt matches its inputs | 0.8 s, peak 214.4 MiB |

**The wide run took 184.5 seconds.** The limit of 180 seconds is of the whole suite run cold and is judged by the suite only then; this run was 193 of 212 files, so the limit was not judged, and it was not raised. It is told here because a run of nearly everything was over it. Memory stayed under its limit of 1,536 MiB.

**Why 193 files for a change of one rule.** `live.rs`, `held.rs` and `mod.rs` are not solid files of `lico-chats`, so a change of them selects the tests of the fourteen modules that use the component, and `new_session.rs` is used by twenty modules. For this phase it is right, because what `live` promises to its users did change (two window tests of other files had to follow it). It is also the cost the owner named: making these files solid is carried work of M30.

**The two failures of the first wide run**, both of this phase and both repaired without a wait and without taking anything out:

- `tests/test_chat_list_polish.py` showed a live chat by a write of 90 seconds ago alone. It now starts a program named `claude` that names the chat, which is what "another program writes it" means since this phase.
- `tests/test_tab_press_rule.py` (the records of solid files): the test code of `lico-chats` changed, so the record of `kin.rs` no longer matched. Measured again in the cage (`solid again`), 9 of 9; the record was not written by hand.

The wrapper of heavy jobs stopped 13 processes left in the scope of the first wide run and 4 after `targeted_1.log`; the two small runs after it left none (`targeted_2.log`, `gate_2.log`). What the processes were is not known: this report first said they were the window and host of the failed tests, and the gate of M31-P02a, which had no failed window test, was left with 13 again (corrected 2026-12-25).

**Red before** (`red_before.log`): the end-to-end file against the program published before (`lico 0.10.25`): 4 failed and 1 passed in 2.40 s, each of the four at the line of the new contract. No source was changed for this.

**With the real program** (`real_record_measure.py`, `real_record_measure_2.log`): a private host of the built `lico 0.10.26` and a real interactive Claude Code 2.1.358 in a throwaway folder, both with a private home under the run folder, a made-up key and an address that nothing answers.

| Step | The host's answer for the folder |
|---|---|
| the program is told one line | its conversation: `process_has_session` |
| `/clear`, one more line (same process) | the new conversation: `process_has_session`; the first one: free, 16.8 s after its last write |
| `/exit` | both free; the second one 2.3 s after its last write; no record left |

The first run of the measure (`real_record_measure_1.log`) stopped at the second step: the script typed `/clear` while the program was still asking the address that nothing answers, so the command was not taken. That was the script's fault; it now gives the asking up first. The run is kept.

**Not run**: a change of the source made on purpose outside the tests of the component (for example the reading of the mount table taken out). Such a program is only built and run inside the cage of the solid measure, and the files of this phase are not solid yet.

## Limits that stay

- **A Claude session of Orca in the same folder.** Its records are in a profile home of its own, which shares the conversations of the person's home by a link and keeps its records apart. So Lico does not see which conversation such a process holds, and the folder rule stays for it: while it runs in a folder, a conversation of that folder written in the last 180 seconds, or after that process started, is refused. Only the environment of the process says which home it uses; reading that is a new kind of reading and was the owner's to decide (card OD-243). He answered A on 2026-12-25, after this phase was built: this version reads no environment of another process, and the reading is the next phase (M31-P02a).
- **A process of another user** is not looked at, as before.
- **agy and the other programs** keep the rule they had (the write alone for 180 seconds): their processes are not looked at.
- **A transcript on a network disk** keeps the old rule, because a writer on another machine cannot be seen from here.

## What is owed

- **The inspection in the installed program**: a throwaway Claude conversation made in a terminal, ended, and opened at once with `lico session create --kind claude --resume ID --cwd DIR`. It needs the owner to start Lico again (the live host is never restarted by an agent), as the measure of M31-P01 does.

## Files

- Scratch (not tracked): `private/scratch/202612/20261225/00027_m31_p02_take_over_at_once/` (the five `registry_*` and `open_files_*` measures of the program's records and their logs, `unit_1.log`, `red_before.sh` and its log, `targeted_1.log`, `targeted_2.log`, `gate_1.log`, `gate_2.log`, `solid_again_1.log`, `real_record_measure.py` with its two logs, the card `od_card.md`).
