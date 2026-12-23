# M30-P13 Plan: A source file its own tests hold keeps the tests of its users out

- Status: done (2026-12-23, `lico 0.10.12`)
- Version: 1.2.0
- Branch: `phase/M30-P13-a-solid-file-keeps-its-users-out`
- Base: `main` (`fb50dc29`, `lico 0.10.11`)
- Target release: `0.10.12`
- Approved: the owner's word of 2026-12-23 on the report of M30-P12, which named as a limit that a change of a source of `lico-core` still runs most of the suite: "core를 수정했는데 계약이 탄탄하다면 대부분이 도는 게 문제로 보임". Read as: when the contract of a component is solid, a change inside it must not run the tests of those that use it; and the standing word to go on and improve the limits.

## Problem

A change of a source of a component selects the component's own tests AND the tests of every module of the host that names the component. For `lico-core` that is 151 to 170 of the 210 files of the suite; for 65 of the 316 source files of the components it is more than 100 (`why_wide_1.log`).

That rule is right when the component's own tests do not hold what the component does: then the tests of its users are the only ones that would notice a fault. It is waste when they do. The selection could not tell the two apart: nothing in the tree said whether a contract is solid.

## Measured before the design

- **Why the wide ones are wide** (`why_wide.py`, `why_wide_1.log`): `lico-core` is named by 51 modules of the host; `lico-util` by 32, `lico-calls` by 27, `lico-host-fs` by 23, `lico-host-guard` by 20. `lico-chats`, `lico-cli`, `lico-creds` and `lico-screen-tools` are named by the module that carries every area (192 files). Sum over every source file of every component: 16,398 selected files of the suite for 316 source files.
- **Is the contract of `lico-core` solid?** (`mutants.py`, `mutants_core_1.log`): 467 small changes of its sources (a comparison swapped, `&&` for `||`, `true` for `false`, `+` for `-` and the like), one at a time in a copy of the tree, each against the component's own tests as `cargo xtask test` runs them. 448 built; **219 were noticed (48.9 %), 229 were not**.

| File of `lico-core` | Changes built | Noticed by its own tests |
|---|---|---|
| `core.rs` | 91 | 11 (12.1 %) |
| `session.rs` | 79 | 11 (13.9 %) |
| `peer_turn.rs` | 42 | 0 (0 %) |
| `log.rs` | 103 | 76 (73.8 %) |
| `wire.rs` | 35 | 31 (88.6 %) |
| `stamps/mod.rs` | 41 | 40 (97.6 %) |
| `echo.rs`, `stamps/approx.rs`, `hooks.rs`, `pending_state.rs` | 35 | 28 |
| `grants.rs`, `program.rs`, `flags.rs` | 22 | 22 (100 %) |

So the owner's condition does not hold for `lico-core` today: half of what it does is held only by the tests of the host that use it (the code was moved out of the host in M28-P07 without a change of behaviour, and most of its tests stayed in the host). The wide run is not waste there yet; it is the contract.

## Design

1. **A measure, as a tool of the tree** (`python -m lico_measure.solid`): the small changes of a source file, each run against the tests of its component in a copy of the tree. A file every built change of which is noticed is **solid**.
2. **A record that has to be earned** (`tests/solid.toml`, written by the tool only): the hash of the file and the hash of the test code of its component at the moment of the measure. A file that changed has no valid record until it is measured again: narrowness is earned by each change, with evidence, and decays by itself.
3. **The selection asks the record**: a change of a solid file selects the component's own tests and those of the components that depend on it, and no test of the modules that use it, when also
   - what the file promises is as it was in the base commit (every line outside the bodies of its functions: signatures, types, constants), so that nothing that compiled against it can break or see another value of a constant;
   - no text, character or number in the bodies of its functions changed (added in 1.2.0): the measure tries no change of a text or a number, so a record says nothing of them, and a change of one asks the users;
   - no line of the test code of the component was taken away or changed (tests may be added), so that a behaviour changed on purpose, with its test changed to match, still asks the users.
   Anything else selects as before, and the reason line says which condition failed.
4. **No commit holds a stale record** (added in 1.1.0): a record of another content of the file, or of other tests of its component, fails a guard that every commit runs (`tests/test_tab_press_rule.py`, an `[always]` file that is there: a new guard file would break the bounds on the number of selected files). `solid again` measures the stale records again, keeps those that still hold and drops the others. So the cost of a change of a solid file, or of the tests of its component, is one measure of the records it touches, paid by whoever makes the change.
5. **The publication runs the changed records again** (`solid verify --since main` in the publication routine): a record cannot reach `main` unverified.
6. **The survey**: every source file of all 53 components, with the files that are solid recorded, and the number of solid files pinned by a test so that a record cannot come or go unseen.
7. **What the measure itself must not get wrong** (added in 1.1.0, found by the first survey):
   - *A change may eat the machine.* One change of `lico-cli` made a test program ask for memory without end (8 GB, stopped by the cap of the job). Each test program now runs under a limit of its address space (4 GiB); a program that dies of it is a change noticed.
   - *Only what cargo says of a test is "noticed".* A test that failed, or a test program that died. A run that ended for another reason (no space, a lock, a missing package) is "unknown" and counts as NOT noticed: an error of the machine must never earn a record.
   - *Tests that do not end* are stopped (the larger of 60 s and 20 times what the tests take unchanged), counted as noticed and counted apart, since a record earned by waiting is worth less.
   - *A changed source runs in a cage* (added in 1.2.0, design point 8).
   - *The copy of the tree* holds what the sources read from outside their folders (`tests/fixtures/`, `spec/`): without them `lico-host-fs` did not build in the copy, and the tool refused to say anything of it (as it must).
8. **The cage** (added in 1.2.0; `src/lico_measure/cage.py`, `tests/test_cage.py`). A small fault in a check is exactly what lets a test do what the check was there to stop. The first surveys ran the changed sources as plain processes of the person; one change of `lico-core` (`session.rs`, the check of a process number that is 0) made a test send a signal to its whole group and ended the build, and a change of the same kind beside a `-1`, or beside the path of a folder to remove, would have reached every process or a real folder of the person. The surveys were stopped, the machine was looked over (the live Lico answered, no file of its state changed, the archive lost nothing), and from then on nothing built from a changed source runs outside the cage:
   - it writes only under the build folder and a scratch folder of the measure (Landlock); the copy of the tree and everything else can only be read;
   - a signal, or a limit set on another process, reaches only what was started inside (seccomp asks a keeper process, which answers by the line of parents of the target); a signal to all is refused;
   - after the limit of time everything started inside is ended, and so is what the tests left behind;
   - the environment names no place of the person: the home, the temporary folder and the folder of sockets are empty folders of the scratch, emptied before each run; no display, no message bus, no key; each test program is a group of its own under the limit of memory.
   What it is not: a process or network space of its own (the machine does not allow a person to make one, and that policy is the owner's). A connection to a socket of the machine by its full path, or a signal sent by a way other than the seven calls asked about, is not kept in. No test sends a signal to all, not even to see it refused: were the cage broken, the test would do the damage.

## Not in this phase

- Making `core.rs`, `session.rs` and the other files that are not solid solid: that is tests to write in the components (the list of what was not noticed is the work list), within the budget of tests of a turn. This phase makes the measure and the rule; the next phases earn the records.
- The modules of the host program (not components): the same idea could hold for them; not built.

## Acceptance

| What | Checked by |
|---|---|
| A change inside a solid file selects no test of the users; every other case selects as before | `tests/test_selection_solid.py` on small git trees; red runs of each condition |
| The measure runs real tests and tells a noticed change from one that is not | the same file, with a tiny crate that cargo builds |
| A changed source writes nowhere but its build and scratch folders, signals nothing outside, ends with its time | `tests/test_cage.py` with real programs in a real cage; the test of the measure with a change that removes a file and one that signals its group; red runs of each part of the cage |
| The ratchets of `tests/test_selection.py` stand | the selection tests |
| The survey, with numbers per component and file | the logs of the scratch folder |
| No limit raised, no file over 800 lines, version `0.10.12` | the guards, the gate |

## Personal data and security

No endpoint, no stored data of a person, no network. The tool copies tracked and untracked-not-ignored files of `components/`, `src/host/`, `tools/` and the workspace manifests into the build folder of this machine and runs `cargo test --offline` there; it writes one tracked file (`tests/solid.toml`: paths, hashes, counts). Since 1.2.0 the build and the tests of a changed source run in the cage of design point 8 (S: nothing of a person is reachable for writing, and the environment of the person does not go in).

## Steps

| Step | What |
|---|---|
| 1 | Why wide, and how solid `lico-core` is (scratch measures) |
| 2 | `src/lico_measure/solid.py`: the reader of a source (promise, bodies, tests), the changes, the record, the rule, the measure |
| 3 | The selection asks the rule; the map names the new files |
| 4 | `tests/test_selection_solid.py`; red runs |
| 4b | The cage, its tests, its use by the measure; red runs of the cage (added in 1.2.0) |
| 5 | The survey with the tool, in the cage; the records; the guard against stale records and the pinned count |
| 6 | Documents, version, gate, report, publication with `solid verify` |

## What differs from 1.0.0

- 1.1.0 (2026-12-23): design points 4 and 7 added (the guard against stale records with `solid again`; the limits of the measure itself, each found by the first survey); the survey covers all 53 components; the plan said "held" nowhere, but the first names of the tool did (`held.py`, `tests/held.toml`), and they were changed to "solid" because "held" already names a conversation another Lico holds.
- 1.2.0 (2026-12-23): design point 8 (the cage) and its step, acceptance line and security note, after the finding that the first surveys ran changed sources as plain processes; the third condition of the rule (texts, characters and numbers of the bodies); every record of `tests/solid.toml` comes from a measure in the cage (the earlier ones are measured again).
