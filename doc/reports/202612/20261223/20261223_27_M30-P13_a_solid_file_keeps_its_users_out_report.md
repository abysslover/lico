# M30-P13 Report: A source file its own tests hold keeps the tests of its users out

- Status: done (2026-12-23, `lico 0.10.12`)
- Version: 1.0.0
- Plan: [M30-P13 plan](../../../plans/202612/20261223/20261223_26_M30-P13_a_solid_file_keeps_its_users_out_plan.md) (1.2.0)
- Branch: `phase/M30-P13-a-solid-file-keeps-its-users-out`
- Verdict: pending (nothing of the window changed; the measures and the red runs are the evidence)

## What a person sees

Nothing. No Rust source changed. What changed is which tests a change of a component's source runs, and a tool that says, with numbers, whether a component's own tests hold what the component does.

## What the owner said, and what was found

On the report of M30-P12 the owner said: "core를 수정했는데 계약이 탄탄하다면 대부분이 도는 게 문제로 보임". Read as: when the contract of a component is solid, a change inside it must not run the tests of those that use it.

That is right, and the condition in it does not hold today. Measured (every small fault that can be made in a source, one at a time, against the component's own tests, `survey_caged_all.log`):

- **`lico-core`: its own tests notice 219 of 448 small faults (48.9 %).** `core.rs` 11 of 91 (12.1 %), `session.rs` 11 of 79 (13.9 %), `peer_turn.rs` 0 of 42, `log.rs` 76 of 103, `wire.rs` 31 of 35. Three of its 17 files are solid (`flags.rs`, `grants.rs`, `program.rs`). The code was moved out of the host in M28-P07 without a change of behaviour, and most of its tests stayed with the host: for half of what `lico-core` does, the tests of its users ARE the contract. Running them for a change of `core.rs` is not waste yet.
- **Over all the components that could be measured (50 of 53): 6,148 of 8,790 small faults are noticed by the component's own tests (69.9 %).** 63 of 302 source files are solid; 53 more have no change the measure can try.
- The weakest contracts: `lico-creds` 10 of 102 (9.8 %), `lico-chats` 150 of 375 (40.0 %), `lico-screen-tools` 71 of 165 (43.0 %), `lico-cli` 193 of 399 (48.4 %), `lico-calls` 311 of 640 (48.6 %), `lico-core` 48.9 %.

So the answer has two parts. Where a file IS solid, its change no longer runs its users (built in this phase: `core/src/grants.rs` selected 158 files of the suite and selects 4). Where it is not, the wide run stays, and the list of faults nobody noticed is the list of tests to write (the next phases).

## What was built

1. **The measure** (`python -m lico_measure.solid measure|survey|verify|again|list`, `src/lico_measure/solid.py`). Every small change of a source file (a comparison swapped, `&&` for `||`, `true` for `false`, `+` for `-`, a negation dropped, `is_some` for `is_none`, an early `return`, `break` for `continue` and the like; outside test code, comments, texts and declarations) is made in a copy of the tree, and the tests of the component are run. A file every built change of which is noticed is **solid**.
2. **The record** (`tests/solid.toml`, written by the tool only): for each solid file the hash of the file and the hash of the test code of its component. 63 records.
3. **The rule of the selection** (`src/lico_measure/testmap.py`). A change of a file with a valid record selects the component's own tests and those of the components that depend on it, and no test of the modules that use it, only when also
   - what the file promises is as in the base commit (every line outside the bodies of its functions);
   - no text, character or number in the bodies changed (the measure tries no such change, so a record says nothing of them);
   - no line of the test code of the component was taken away or changed (tests may be added).
   Anything else selects as before, and the reason line says which condition failed (`; not solid: ...`).
4. **No commit holds a stale record.** A record of another content of the file, or of other tests, fails a guard that every commit runs (in `tests/test_tab_press_rule.py`); `solid again` measures the stale ones again. The number of solid files (63) is written in `tests/test_selection_solid.py`, so a record cannot come or go unseen. The publication runs every changed record again (`solid verify --since main`).
5. **The cage** (`src/lico_measure/cage.py`, `tests/test_cage.py`). Found the hard way (see Mistakes): a small fault in a check is exactly what lets a test do what the check was there to stop. The build and the tests of a changed source now run in a cage:
   - they write only under the build folder and a scratch folder of the measure (Landlock); the copy of the tree and everything else can only be read;
   - a signal, or a limit set on another process, reaches only what was started inside (seccomp asks a keeper process for each of seven calls; it answers by the line of parents of the target); a signal to all is refused;
   - after the limit of time everything started inside is ended, and what the tests left behind is ended when they end;
   - the environment names no place of the person: home, temporary folder and folder of sockets are folders of the scratch, emptied before each run; no display, no message bus, no key; each test program is a group of its own and may write to 4 GiB of memory.
6. **What the measure must not get wrong** (each found by a survey, each held by a test):
   - only what cargo says of a test counts as noticed (a failed test, a test program that died); a run that ended for any other reason counts as NOT noticed (0 such ends in the last survey);
   - tests that do not end are stopped (the larger of 60 s and 20 times what the tests take unchanged), counted as noticed and counted apart: 78 of the 6,148, and 5 of the 63 solid files were earned partly so (12 changes: `agy-store/src/wal.rs`, `browser/src/sha256.rs`, `browser/src/watch.rs`, `terminal/src/encode.rs`, `terminal/src/pty.rs`);
   - a component whose unchanged tests do not pass in the cage is refused, not guessed.

## The numbers

`survey_caged_1.log` (all 53, 18:51 to 20:02) and `survey_caged_2.log` (the two components measured again after two repairs of the cage, see Mistakes), joined in `survey_caged_all.log`; table by `survey_table.py` in `survey_caged_all_table.txt`. "Widest" is the number of files of the suite the widest source of the component selects without a record.

| Component | Source files | Solid | No change to try | Changes built | Noticed | % | By tests that did not end | Widest |
|---|---|---|---|---|---|---|---|---|
| `lico-testkit` | 1 | 0 | 1 | 0 | 0 | 0.0 | 0 | 4 |
| `lico-creds` | 5 | 0 | 1 | 102 | 10 | 9.8 | 0 | 192 |
| `lico-chats` | 20 | 1 | 4 | 375 | 150 | 40.0 | 0 | 192 |
| `lico-screen-tools` | 12 | 1 | 3 | 165 | 71 | 43.0 | 4 | 192 |
| `lico-cli` | 15 | 5 | 2 | 399 | 193 | 48.4 | 8 | 192 |
| `lico-calls` | 14 | 1 | 1 | 640 | 311 | 48.6 | 1 | 141 |
| `lico-core` | 17 | 3 | 4 | 448 | 219 | 48.9 | 4 | 170 |
| `lico-gui-primitives` | 6 | 1 | 1 | 407 | 212 | 52.1 | 0 | 30 |
| `lico-gui-editor` | 2 | 0 | 0 | 306 | 178 | 58.2 | 4 | 11 |
| `lico-ssh` | 16 | 0 | 5 | 373 | 229 | 61.4 | 3 | 45 |
| `lico-browser` | 15 | 7 | 3 | 252 | 165 | 65.5 | 8 | 7 |
| `lico-gui-terminal` | 6 | 2 | 1 | 264 | 174 | 65.9 | 0 | 33 |
| `lico-sandbox-runner` | 4 | 0 | 0 | 112 | 74 | 66.1 | 0 | 6 |
| `lico-llm-fake` | 4 | 0 | 2 | 39 | 26 | 66.7 | 2 | 4 |
| `lico-procs` | 1 | 0 | 0 | 9 | 6 | 66.7 | 2 | 4 |
| `lico-local` | 2 | 0 | 0 | 91 | 61 | 67.0 | 0 | 13 |
| `lico-host-guard` | 13 | 2 | 1 | 281 | 192 | 68.3 | 0 | 109 |
| `lico-archive` | 7 | 1 | 0 | 188 | 136 | 72.3 | 1 | 28 |
| `lico-cdp-fake` | 1 | 0 | 0 | 27 | 20 | 74.1 | 2 | 4 |
| `lico-host-fs` | 10 | 2 | 1 | 348 | 263 | 75.6 | 0 | 104 |
| `lico-llm-wire` | 6 | 0 | 2 | 122 | 93 | 76.2 | 2 | 13 |
| `lico-proxy` | 3 | 0 | 0 | 205 | 157 | 76.6 | 1 | 4 |
| `lico-gui-transcript` | 7 | 2 | 1 | 415 | 318 | 76.6 | 0 | 45 |
| `lico-records` | 8 | 3 | 1 | 90 | 69 | 76.7 | 0 | 37 |
| `lico-driver` | 1 | 0 | 0 | 14 | 11 | 78.6 | 0 | 100 |
| `lico-agy` | 3 | 0 | 0 | 169 | 141 | 83.4 | 0 | 19 |
| `lico-vt` | 8 | 4 | 1 | 334 | 283 | 84.7 | 0 | 4 |
| `lico-llm-http` | 2 | 1 | 0 | 77 | 67 | 87.0 | 1 | 4 |
| `lico-ws` | 3 | 2 | 0 | 102 | 89 | 87.3 | 1 | 4 |
| `lico-agy-store` | 6 | 1 | 1 | 250 | 219 | 87.6 | 2 | 33 |
| `lico-gui-files` | 4 | 0 | 2 | 109 | 96 | 88.1 | 0 | 30 |
| `lico-cdp` | 1 | 0 | 0 | 18 | 16 | 88.9 | 0 | 4 |
| `lico-bots` | 4 | 1 | 1 | 100 | 89 | 89.0 | 0 | 75 |
| `lico-text` | 6 | 2 | 2 | 167 | 149 | 89.2 | 4 | 26 |
| `lico-engine` | 1 | 0 | 0 | 19 | 17 | 89.5 | 0 | 4 |
| `lico-claude-record` | 2 | 0 | 1 | 86 | 77 | 89.5 | 0 | 8 |
| `lico-fmindex` | 4 | 0 | 0 | 181 | 163 | 90.1 | 7 | 4 |
| `lico-zstd` | 9 | 3 | 1 | 226 | 205 | 90.7 | 3 | 4 |
| `lico-board` | 14 | 5 | 2 | 197 | 179 | 90.9 | 1 | 7 |
| `lico-toolloop` | 1 | 0 | 0 | 34 | 31 | 91.2 | 0 | 4 |
| `lico-browser-view` | 4 | 2 | 0 | 126 | 115 | 91.3 | 0 | 22 |
| `lico-sayings` | 4 | 2 | 1 | 60 | 55 | 91.7 | 0 | 5 |
| `lico-png` | 2 | 0 | 0 | 189 | 174 | 92.1 | 4 | 4 |
| `lico-terminal` | 6 | 3 | 1 | 92 | 85 | 92.4 | 9 | 8 |
| `lico-convo` | 1 | 0 | 0 | 54 | 50 | 92.6 | 2 | 13 |
| `lico-pages` | 1 | 0 | 0 | 30 | 28 | 93.3 | 0 | 4 |
| `lico-frame` | 7 | 0 | 1 | 331 | 319 | 96.4 | 2 | 7 |
| `lico-offered` | 1 | 0 | 0 | 58 | 56 | 96.6 | 0 | 34 |
| `lico-util` | 11 | 5 | 5 | 85 | 83 | 97.6 | 0 | 148 |
| `lico-memguard` | 1 | 1 | 0 | 24 | 24 | 100.0 | 0 | 27 |
| **all 50** | 302 | 63 | 53 | 8,790 | 6,148 | 69.9 | 78 | |

**Refused (3 of 53), because their unchanged tests need what the cage refuses** (`why_refused_1.log`):

| Component | The test that is red in the cage | Why |
|---|---|---|
| `lico-sandbox` | `known_gap_a_unix_socket_by_path_in_an_allowed_directory_is_not_stopped` | it makes a folder under `/dev/shm` (a short name for a socket) |
| `lico-screen` | the tests on a real X server (10) | they start a display of their own, which writes its socket and lock under `/tmp` |
| `lico-search` | `a_repository_that_names_a_program_in_its_own_configuration_cannot_make_the_search_run_it` | its control runs plain git with an emptied environment, and git then writes the signed text under `/tmp` |

**What a solid file selects now** (files of the suite a change inside it selects; all 63 in the table file). Summed over the 63 files: 1,940 before, 252 now.

| File | Before | Now |
|---|---|---|
| `components/chats/src/chats/kin.rs` | 192 | 4 |
| `components/core/src/flags.rs`, `grants.rs`, `program.rs` | 158 each | 4 |
| `components/calls/src/transfer_words.rs` | 141 | 4 |
| `components/host-fs/src/folder_check.rs` | 95 | 4 |
| `components/util/src/hex.rs`, `shape.rs` | 84 each | 4 |
| `components/bots/src/bot_memory.rs` | 75 | 4 |

The 4 are the guards every change runs. The component's own tests (and those of the components that depend on it) are run by `cargo xtask test`, as before.

## Verification

| What | Evidence |
|---|---|
| The rule, the reader of a source, the measure, the cage | `tests/test_selection_solid.py` (11 tests; small git trees, and tiny crates that cargo builds in the cage) and `tests/test_cage.py` (5 tests; real programs in a real cage) |
| Every part is needed | red runs: each of 87 breaks of the rule, the measure and the cage made in turn, **87 noticed** (`red_3.log`); 4 more after the two repairs, 4 noticed (`red_4.log`) |
| A changed source that removes what it was told to keep, or signals its group, stays in the cage | `test_what_a_changed_source_does_stays_in_the_cage`: the file of the copy stays, the build goes on |
| The ratchets on the number of selected files stand, none raised | `tests/test_selection.py`, `tests/test_selection_manifests.py`: 45, 45, 105, 56, 158, 11, 61 |
| The survey | the logs named above |
| Gate | `suite run --changed --receipts`: 129 tests in 14 files and `cargo xtask verify`, 129 passed, 23.2 s, peak 557.9 MiB of 1,536 MiB (`gate_1.log`); the acceptance run and the re-measure of the 63 records are run by the publication |

## Mistakes of this phase

- **The first two surveys ran changed sources as plain processes of the person.** I built the measure before thinking about what a flipped check can do. One change of `lico-core` (`session.rs`: `if self.agent_pid != 0` flipped) made a test send a signal to process 0, which is "my whole group", and ended the build that ran it. That is how it was seen. The same flip beside a `-1` would have ended every process of the person, and one beside the path of a folder to remove would have removed it. I stopped the survey and looked the machine over before anything else: the live Lico was alive and answered `lico status`; no file or folder of its state, settings or data changed after the surveys began; `lico archive --status` said "gone 0" for every program. Nothing was found damaged. Then the cage was built, and no survey ran again before its tests and red runs stood. Every record of `tests/solid.toml` comes from a measure in the cage.
- **A change that asks for memory without end stopped a whole survey** (a change of `lico-cli`, 8 GB, ended by the cap of the job). Each test program got a limit.
- **That limit was first on the address space, which is the wrong thing to limit**: each thread sets 64 MiB aside without using it, so `lico-proxy` (many threads) could not start a thread and was refused. The limit is now on the memory written to; a test with 100 threads at once holds it.
- **The folders of the cage first carried the long name of the build folder** (through a link), and a socket of a test of `lico-gui-terminal` got a name over 107 bytes. The short real name is used; a test holds it.
- **The first classification took "the build printed an error" for "did not build" and any other failure for "noticed".** A test program that died was counted as not built, and a full disk would have earned a record. Now only cargo's own words count.
- **One flaky test of mine, found by its cause**: cargo's line "error: test failed" can follow an open test line on the same line; the reader looked only at line starts.
- A test I wrote for the cage sent a signal to all to see it refused. I removed it before it ever ran: were the cage broken, the test itself would have done the damage. No test sends one; the refusal is held by the test of the function that decides.

## Limits

- **Most wide files are not solid yet.** 63 of 302. A change of `core.rs` or `session.rs` selects what it selected. Making them solid is tests to write in the components (next phases).
- **The small changes are a fixed set.** A fault of another kind (a wrong text, a wrong number, a missing call) is not tried; that is why a change of a text or a number in a body asks the users. A file is "solid" against this set, not proven right.
- **Some changes change nothing** (for instance `break` for `continue` on the last line of a loop, `components/core/src/echo.rs` line 30): no test can notice them, and the file stays not solid until the code is written so that the change means something.
- **A function written on one line counts as promise, not body**: a change inside it asks the users.
- **Tests that do not end count as noticed** (78 changes; counted apart, and named above for the solid files).
- **The cage**: Linux on x86_64 only. It makes no process or network space of its own (this machine does not let a person make one; that policy is the owner's). A connection to a socket of the machine by its full path is not kept in, nor a signal sent by a way other than the seven calls asked about; a caged program can write characters to a terminal. Three components cannot be measured in it (above).
- **The two repairs of the cage came after the survey of the other 48 components.** Their numbers are from the cage as it was at 18:51; the 63 records are all measured again by the publication with the tool as it is.
- **The modules of the host program** (not components) have no such rule.
- **Cost of keeping a record**: a change of a solid file, or of the tests of its component, makes the record stale, and `solid again` must be run before the commit (seconds to minutes a component).

## Personal data and security

No endpoint, no stored data of a person, no network. The tool copies files of `components/`, `src/host/`, `tools/`, `tests/fixtures/`, `spec/` and the workspace manifests into the build folder of this machine, builds offline, and writes one tracked file (paths, hashes, counts). The cage is the security content of this phase: what it keeps in and what it does not is said above, and each part of it has a red run.

## Steps

| Step | What | State |
|---|---|---|
| 1 | Why wide, and how solid `lico-core` is (scratch measures) | done |
| 2 | The reader of a source, the changes, the record, the rule, the measure | done |
| 3 | The selection asks the rule; the map names the new files | done |
| 4 | Tests and red runs | done |
| 4b | The cage, its tests, its use by the measure, its red runs | done |
| 5 | The survey in the cage; the records; the guard and the written number | done |
| 6 | Documents, version, gate, publication with `solid verify` | done |

## Next

The work list is the "not noticed" lines of `survey_caged_all.log` (2,642 lines). Proposed order, smallest first, within the budget of tests of a turn: the small files of `lico-core` that miss one to four changes (`echo.rs`, `pending_state.rs`, `stamps/approx.rs`, `stamps/mod.rs`, `hooks.rs`, `wire.rs`), then `log.rs`, then the tests of `core.rs`, `session.rs` and `peer_turn.rs` that live with the host today, then `lico-creds`.
