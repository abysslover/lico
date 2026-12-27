# M33-P23 Report: The Wait For A Limit

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #123, main at af3bbbbd
- Version: 1.0.1
- Plan: [M33-P23 plan](../../../plans/202612/20261227/20261227_31_M33-P23_the_wait_for_a_limit_plan.md) (1.0.0)
- Branch: `phase/M33-P23-the-wait-for-a-limit`
- Release: `lico 0.10.98`

## What there is now

A turn that says nothing for a while, on an account with at most 10 percent of a limit left, is shown as `waits for the limit until 16:44` (`limit 16:44` in the list) instead of `working` or `silent`. A limit that comes back on another day has its date.

## Limits

- It is a conclusion from two facts, the silence and the number, not a word of the program. A long silent command on an account that is nearly used up reads the same.
- A number of the limit that the host does not have (a local model, an account that reports none) changes nothing.

## Checks

- The whole suite with the release build: 1150 tests in 216 files, all passed, 105.6 s, peak 2.5 GiB.
- The new unit test: a silent turn with nothing left, one with enough left, a limit whose time is over, and one that comes back on another day.
- The test of the first opening of a conversation failed once under load in an earlier run, as it hung on a hold of 250 ms. It sets that time itself now.
- Not checked: a real account that waits for its limit. The state is drawn from the same numbers that the bottom line shows.
