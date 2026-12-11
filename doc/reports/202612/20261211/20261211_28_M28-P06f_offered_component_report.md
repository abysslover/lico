# M28-P06f Report: What A Program Offers For Its Model And Effort Is A Component (`lico-offered`), Before The Adapter That Names It Five Times

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_27_M28-P06f_offered_component_plan.md](../../../plans/202612/20261211/20261211_27_M28-P06f_offered_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06f-offered-component`, on `phase/M28-P06e-local-component` (`6274e56`); the plan is `22b0d4c`
- Program version: 0.9.59

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/offered/` (`lico-offered 0.0.1`; dependency `serde_json` only, no other component; feature `testing` for `waiting`): `lib.rs` (276 lines) moved with `git mv` from `offered.rs`, `src/tests.rs` (333 lines, 29 unit tests) from `offered/tests.rs`, `tests/contract.rs` (177 lines, 11 tests), `SPEC.md`; nine helpers nobody outside used are private (`MAX_EFFORTS`, `MAX_TEXT`, `WAIT`, `LEVELS`, `CLAUDE_LIVE`, `level_ok`, `clean`, `sorted`, `agy_now`), and `waiting` is behind the feature `testing`. |
| S2 the host | `mod offered` is gone from `lib.rs`; `lico_offered::` is named by prefix in `session.rs`, `offered_probe.rs`, `folders.rs`, `codex.rs`, `claude.rs`, `agy/mod.rs`, `agy/conn.rs`, `agy/tests.rs`, `ipc/choices.rs` and `ipc/choices_tests.rs` (no re-export; `use lico_offered::{self as offered, Model}` where a file says `offered::` many times); `hostd/Cargo.toml` (dependency, and dev-dependency with `testing`), root `Cargo.toml`, `tests/testmap.toml` (the line `offered = ["host"]` is gone, the source line of the table of model names is `folders::` only), `tests/test_selection.py` (the set for a `Cargo.lock` change), two comments that named `offered.rs`. |
| S3 receipt and graph | `cargo xtask test lico-offered --record --offline` (40 tests in 0.06 s of 30, peak 3.4 MiB of 256), `check`, `graph`, `verify` clean; the staged files classified: nothing selects everything; `tools/`, `tests/` and `components/` name no file that moved. |
| S4 the rest | mutants (below), measure (below), 0.9.59 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## Where each of the 30 tests went

| Today (30) | Component | Host |
|---|---|---|
| the rules of a level, of a name and of the sorting (3) | all | |
| the lists of Claude (help, `initialize`, the reply to a ticket; 6) | all | |
| the lists of Codex (2) and of agy (3), what agy runs on (1) | all | |
| the switches of agy and its header (4) | all | |
| `check` (5) | all | |
| the waiters (5) | all | |
| the id rule against the shared table of model names (1) | | folded into `folders::tests::valid_model_and_the_id_rule_of_lico_offered_agree_with_the_shared_table_of_model_names` (the host's test of the table, renamed: it asks `valid_model` and `lico_offered::id_ok` the same table; a test of its own took `folders.rs` to 802 lines, over the limit, and the ratchet said so) |

29 in the component, one folded into a test of the host, none dropped. The component has 11 contract tests of its own through the public names (the id rule, one list of each program, the caps, the check, the switches of agy, the waiters with a second thread as the reader of the program, the first answer, the form of a token, a request with no answer).

## Measured (one run each unless said, said as it is)

| | Before (the commit before, built again in this session with the same script) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,088 MiB | 1,073 MiB (463 MiB under the bound of 1,536) |
| Build after a host edit (host tests) | | 724 MiB |
| Build after a host edit (window tests) | | 686 MiB |
| Build after a window edit | | 683 MiB (684 in the second run) |
| Component test build | | `lico-offered` 180 MiB |
| `lico-offered` alone | | 40 tests in 0.06 s, peak 3.4 MiB (budget 256 MiB, 30 s) |
| Tests | 2,562 | 2,572 (926 window + 975 host + 40 `lico-offered` + the other components as before) |
| Release program (built fresh the same way, the commit before in a worktree) | 15,650,928 bytes | 15,670,192 bytes (+19,264, +0.12%) |
| Release build (wall, peak) | 2:20, 818 MiB | 2:21, 813 MiB |
| Host graph | 209 modules, biggest cycle 52 | 207 modules, 411 production edges, biggest cycle 52 |
| Test selection for a change inside it | the whole host: 67 prefixes, 185 Python files | `lico-offered`: its 40 tests, seven prefixes (`agy::`, `claude::`, `codex::`, `folders::`, `ipc::`, `offered_probe::`, `session::`), 180 Python files |

The host went from 1,005 to 975 listed tests (-30 moved, none new); the component has 40, so the total moves by -30 + 40 = +10. The builds and the release program were measured with the first form of the host's table test (a test of its own in `folders.rs`, one more test in the host, 976, and 13 more lines of test code); the folding came after the size ratchet failed, changes no code of the release program and no more than a test of the test build.

### The release program is 19,264 bytes larger

Both commits built again with the symbols kept (`CARGO_PROFILE_RELEASE_STRIP=false`) and the size of every symbol added up by name (`private/scratch/202612/20261211/00014_m28_p06f_symbols/`): the total is +19,817 bytes. The functions of the old module were 17,707 bytes (`lico_host::offered::*`) and those of the new crate are 18,838 (`lico_offered::*`), so +1,131 bytes. The other +18,686 bytes are not in the moved code: they are in the host and in the generic code of the standard library, where the instantiations of the channels moved between units (one `Sender::send` is 34 KiB smaller, another `Channel::send` 19 KiB larger, the drops of both ends 16 KiB larger each). I did not look for a reason inside them; it is the same kind of movement P06e saw, and it is not a cost of this code.

### The cycle did not shrink

The plan expected the biggest cycle of the host to go from 52 to 51 modules, because the module was thought to be in it through `session`. A leaf (`offered` names nothing of the host) cannot be in a cycle: the graph says 52 before and after, the ratchet in `tools/xtask/tests/tools.rs` is an equality and stays, and the plan was corrected.

## Changes of the code tried against the tests

`private/scratch/202612/20261211/00013_m28_p06f_mutants/mutants.sh`, one change at a time, each restored after: 37 in all. 33 failed the tests at once. Four survived and were pinned: the cap of 9 efforts instead of 8 (a new test: ten levels listed, eight kept), the levels Claude takes when no model of the list is known (a case where the program's own choice and another model differ), the literal start of a token (`lico-opt-`, which the readers of the programs and the host's tests carry), and a second answer to a token that replaced the first (a new test: the first stands and the place is taken at once). They are killed now (`mutants_survivors.log`). One change of `id_ok` (an id may start with a dash) was also tried against the host, in both forms of the test, and fails the host's table test, and only that one.

## Deviations, said plainly

1. **The release program grew by 19,264 bytes** (above), and the cycle did not shrink (above).
2. **The plan said about ten mutants; 37 were tried**, because the first ten the plan named were the easy ones, and four of the others found a test that was missing.
3. **The host has no glue of its own to test.** Unlike `lico-local`, the module had no edge to the host, so the cut moved nothing but the names; there are no host mutants except the one against the table test.
4. **A test of my own in `folders.rs` was too much for the file.** It took the file to 802 lines and `tests/test_size_ratchet.py` failed; the test was folded into the existing one (789 lines, as before).
5. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, the build guard 1,536 MiB, the 800-line limit holds (the largest file touched is `folders.rs` at 789 lines, as before; the component's largest is `tests.rs` at 333).

## Open observations (not done here)

- Everything from the P06b, P06d and P06e reports that was left open is still open (`bytes_text`, five private `O_NOFOLLOW` copies, the `external` line of `lico-util`, the 30 s `agy` process of the moved terminal test, the `cargo xtask system` runner, the notice at the end of a turn).
- `wait_for` (a wait with a limit of the caller's own) is public and used only by the component's tests; the host uses `wait`. It could be private with the tests inside the crate, but the contract tests use it as the shortest way to time out, so it stays.
- The process-wide table of waiters is shared by whatever links the crate in one process; two test programs (the component's and the host's) each have their own, and nothing shares it across a process.

## Not done

- Publication: P06e and P06f are local; the drift check, the scans and the acceptance run come with the next publication.
- P06g `agy` (plan first: its port is bigger than `Surface`), P06h `browser`, P07, P08.
