# M28-P06a Report: The Processes A Host Starts For The Programs It Hosts Are A Component (`lico-procs`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_17_M28-P06a_procs_component_plan.md](../../../plans/202612/20261211/20261211_17_M28-P06a_procs_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06a-procs-component`, on `phase/M28-P05f-records-component` (`99b237b`); the plan is `c50a8ee`
- Program version: 0.9.54

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/procs/` (`lico-procs 0.0.1`, std only, no dependency): `procs.rs` became `src/lib.rs` with `git mv`, five names `pub` instead of `pub(crate)`, nothing else changed; `SPEC.md`; 3 unit tests (the moved `signal_group` test, `start_time`, a process whose name holds brackets and spaces) and 8 contract tests in three test programs (`tests/spawner.rs` 6, `tests/end_groups.rs` 1, `tests/uninitialised.rs` 1) with the helpers of `tests/common/mod.rs`. |
| S2 the host | `mod procs` is gone; `core.rs`, `agy/mod.rs`, `terminal/{pty,tab,tests}.rs` name `lico_procs`; the one test that was the component's left `terminal/tests.rs`. `core::{init_spawner, spawn_provider_process}` are still re-exported, so `codex`, `claude`, `login` and `host.rs` did not change. |
| S3 testmap and selection | The `procs` line of the module list is gone (the component graph selects the component); `tests/test_selection.py` has `lico-procs` in the set for a `Cargo.lock` change. The classifier of staged paths names no file that would select everything. |
| S4 receipt | `cargo xtask test lico-procs --record` (11 passed, peak 4.9 MiB of 256, 0.41 s of 30); `check`, `graph`, `verify` clean. Nothing below it changed, so no other receipt moved. |
| S5 version | 0.9.54 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone rows (P06 is lettered a to f), the plan (done, 1.0.1). |

## Measured (one run each unless said, said as it is)

| | Before (P05f) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,165 MiB (run again for this; recorded 1,170) | 1,211 and 1,216 MiB (two runs): **+45 MiB, the plan's line "not larger than 1,170" is missed**; 320 MiB under the bound of 1,536 |
| Build after a host edit | about 792 MiB | 792 MiB |
| Build after a window edit | 685 and 686 MiB | 686 and 687 MiB |
| Tests | 2,504 | 2,514 (926 + 1,073 + 117 + 106 + 55 + 19 + 19 + 44 + 44 + 39 + 17 + 44 + 11) |
| Release program (built the same way, in the dirty tree) | 15,493,904 bytes | 15,575,280 bytes (+81,376, +0.5 percent), 7 warnings (the same) |
| `lico-procs` alone | | 11 tests in 0.41 s, peak 4.9 MiB for the run, 148 MiB for the test build |
| Host graph | 225 modules, biggest cycle 52 | 224 modules, biggest cycle 52 |

None lost. The host went from 1,074 to 1,073 listed tests (13 of them carry their own `ignore`): the one that tested `signal_group` moved. The component has 1 moved + 10 new = 11, and the total moves by -1 + 11 = +10.

## Deviations, said plainly

1. **The cold peak went up by 45 MiB and I do not know why.** The acceptance line of the plan said it must not be larger than 1,170 MiB. The commit before, built again with the same script in a scratch worktree, gives 1,165; this phase gives 1,211 and 1,216. The builds after an edit of a host or a window source did not move. A move of 98 lines and one test cannot explain it; the likely cause is another cut of the codegen units of the host's test build (the earlier phases moved the number by 25 to 35 MiB either way: 1,229, 1,204, 1,170), but I did not find it. The bound that binds, 1,536 MiB, holds with 320 MiB to spare, and nothing was raised or bypassed. The line of the plan is missed and stays missed in the record.
2. The release program is 81 KB larger (P05f: 111 KB smaller). As in P05c to P05f I cannot say from the code moved why; it is a measure, not a result of the design.
3. Only two of the new tests were tried against the code they guard with that code taken out: without the parent-death signal `a_provider_does_not_outlive_its_host` fails (the provider is alive five seconds after its host exited), and without `setsid` the stop test fails. The other new tests were not mutated; they pass three runs in a row.
4. `Command` is not `Clone`, so the tests build their `sleep` through a small helper in each file; the host-role trick (the same test program run as a host that exits with a provider running) needs a test that does something when it is not the host: it checks that the provider is a child of the host process, so it is no empty test.

## The cut of P06 that this phase made

The survey of 2026-12-11 (lines of production / tests, the other modules each names) is in the plan. The order that follows from it, lowest first:

| Phase | What | Why this order |
|---|---|---|
| P06a (this) | `procs` | a leaf; `terminal` and `agy` use it |
| P06b | the calendar conversion of `transfer` (`civil`, `utc_offset`, about 55 lines, six callers in the window too) to `lico-util`; `conv_archive` (1,364 + 530) | its one edge is that conversion |
| P06c | `terminal` (844 + 920) | edges `core`, `driver`, `folders` after `procs` is gone |
| P06d | `local` (628 + 557) | eleven modules named, `keyring` nine times |
| P06e | `agy` (1,366 + 863) | twelve modules named, `offered` five times |
| P06f | `browser` (3,618 + 1,296) | `driver` seven times, `core`, `pages` |

P06d to P06f need their edges to the hub looked at with a plan each; if one needs a behaviour change, it stops there and is reported.

## Not done

P06b to P06f, P07, P08. `drift check` before publication (P05b to P06a are local and stacked).
