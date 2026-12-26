# M31-P07l Report: A turn cut by a new version goes on

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07l plan](../../../plans/202612/20261225/20261225_70_M31-P07l_a_turn_cut_by_a_new_version_goes_on_plan.md) (1.0.0)
- Branch: `phase/M31-P07l-a-turn-cut-by-a-new-version-goes-on`
- Verdict: pending (the owner's try)

## What a person sees

After an update: "resumed 7 sessions; 2 turns were interrupted and go on by themselves." Nobody has to be spoken to.

## The change

- `src/host/gui/src/gui/update.rs`: the sessions that were in the middle are resumed with `carry_on`.
- `src/host/hostd/src/ipc.rs`, `src/lico_protocol/v1.py`: the word of `session.resume`.
- `components/calls/src/input.rs`: `carry_on`, the notice.

## Test

`tests/test_recovery.py`: three tests, one for each program. `tests/test_host_replacement.py`: the cut session is told and the idle one is not.

The gate (with the last part of M31-P07k): 932 tests in 197 files, 931 passed, 215.4 s, peak 1,264.4 MiB. The one failure was the limit on how many test files one source selects: the new test file was one too many, and its tests moved into `tests/test_recovery.py`; the second gate passed (85 tests in 6 files, 205 receipts kept, 16.0 s).

## Left

- Not tried with the real programs: the owner's next update is the first use.
- A command of an agent that runs at the moment of the update still ends.
