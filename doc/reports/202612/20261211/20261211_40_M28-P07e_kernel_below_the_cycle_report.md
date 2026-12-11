# M28-P07e Report: The Kernel Of The Host Names Nothing Of The Cycle Above It (`flags`, `kept`, `peer_turn`, `pending_state`, `grants`, `input`, `readback`, Five More Methods Of `Part`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.7.0, sub-phase P07e)
- Branch: `phase/M28-P07-hub-ports` (P07d is `919202c`)
- Program version: 0.9.67
- Approved: OD-222 A (2026-12-11)

## What was done

| Step | Result |
|---|---|
| Leaves of plain data | `flags.rs` (the dirty and create-prompt marks), `kept.rs` (the kept entry and the settings of a folder), `peer_turn.rs`, `pending_state.rs` (held, pending and record types), `grants.rs` (from `screentools/grants.rs`); `wire.rs` gets `MAX_NAME`, `name_shape`, `valid_name`, `derive_auto_title`, `FNV_BASIS` and `fnv1a`. The window names `lico_host::wire::valid_name` and `MAX_NAME` now. |
| Moves | The account functions and `session_rebind` to `admin.rs`; the input, status and approval answers to `input.rs`; the history and the stamps to `readback.rs`. `core.rs` is 648 lines (913) and its entry in `tests/size_allowlist.toml` is removed; `session.rs` is 800. |
| Hooks | `Part` gets `status_prepare`, `status_host`, `waits`, `running_logins` and `save_registry`; `parts.rs` has the parts `Requests`, `AccountOfSession` and `HostWhole`. `core::status`, `stalled`, `host_stop` and `session_purge_with` ask `hooks`. |
| Guards | `tools/xtask/tests/tools.rs`: the biggest cycle is 31; a new test says that `core`, `session` and the leaves name nothing of the cycle; the test of the providers says that `program` is below the cycle too (it was the only way in before). `tests/testmap.toml`: the new modules. |
| Rest | 0.9.67 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone, the plan (0.7.0). |

No behaviour changed: the parts answer in the order the core called the modules, the registry is written last when a session is deleted, a host with a running sign-in still does not stop.

## Where each test went

Two moved to `wire_tests.rs` with their code (the auto title, the FNV build hash). New: 3 in `flags_tests.rs`, 4 in `parts_tests.rs` (stall check, remote machine on a line, stop under a sign-in, status of the host as a whole), 1 in `hooks_tests.rs` (the status hooks). The test of the order of a delete in `hooks_tests.rs` now also expects the registry written last (it failed after the move because the old expectation was one entry short: the behaviour is the kernel's old one, the test is stricter). One graph guard of xtask is new and one was corrected (`program` is out of the cycle).

## Mutants (the tests were tried against the code)

29 changes tried, 29 killed (the script is in the scratch folder of the day, `00028_m28_p07e_mutants`). **Corrected in the P07f report (2026-12-12):** three of the 29 (the echo of an input, a changed title, the registry written at the stop) were counted killed by a test that failed for another reason; they survived, and are killed by tests added in P07f.

## Measured (one run each, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Biggest cycle of the host | 45 | 31 |
| Cycles / two-way pairs / best cut / production edges | | 3 / 24 (42) / 25 (44) / 471 (435) |
| Cold test build of the host library (peak of `rustc`) | 988 MiB | 991 MiB (spread between runs about 30 MiB) |
| Build after a host edit (host tests / window tests) | | 674 / 686 MiB |
| Build after a window edit (window tests) | | 685 MiB |
| Release program | 15,930,160 bytes | 15,833,936 bytes (-96,224, -0.60%) |
| Tests listed: host library / window library | 911 / 926 | 919 / 926 |
| `core.rs` | 913 lines | 648 lines |

The workspace tests pass (host 906 passed and 13 ignored, window 926, xtask 25 of its guard file), after the two corrections said above.

## Not done, and said

- **24 two-way pairs remain** among the 31 modules above the kernel (`calls`, `pending`, `transfer`, `input`, `mention` and others). P07e freed the kernel, not these; they are not needed for P07f.
- The first measure of the window and the release program after the change was void: the window crate did not compile (it named `folders::valid_name`); found by the measure, fixed, measured again. Checks of the whole workspace (`--workspace --tests`) are now the rule, not `-p lico-host` alone.
- Two tests of `tests/test_selection.py` were touched by the hook: the real-tree test expected `session::` to run again after a change of `core.rs` (the session is below the core now, so it does not; a change of `session.rs` runs `core::`, `session::` and `gui::`, and the test says both), and the test of the receipt of a refused run took 15.1 s alone on the commit before (the limit is 15 s, unchanged) because it started the suite four times; it starts it three times now (10.9 s), asks directly that the run after a refused one is not skipped, and was tried against the change `if not broken:` to `if True:` in `suite.py`, which it kills. The hook also failed three times for the load of other programs on the disk (pressure avg10 up to 88, a test at 52.5 s); it passed when the disk was quiet, with no limit raised.
- The Python tests that run the executable run in the commit hook; the system tests were not run (`cargo xtask system` runs no entry, a P08 item).
