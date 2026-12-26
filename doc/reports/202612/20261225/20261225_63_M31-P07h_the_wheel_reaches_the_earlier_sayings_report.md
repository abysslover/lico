# M31-P07h Report: The wheel reaches the earlier sayings

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07h plan](../../../plans/202612/20261225/20261225_62_M31-P07h_the_wheel_reaches_the_earlier_sayings_plan.md) (1.0.0)
- Branch: `phase/M31-P07h-the-wheel-reaches-the-earlier-sayings`
- Verdict: pending (the owner's try)

## What a person sees

After a visit to another conversation the wheel shows the earlier sayings again, however many lines of tools or of a folded answer stand between them.

## The change

`src/host/gui/src/gui/scroll_rows.rs`: `read_on`; `ui.rs`: the place is kept when the newest lines are let go. In the log of one working conversation of that day 2,152 of 2,419 lines were tool lines and one answer had 750 lines, against a page of 100.

## Test

`tests/test_scroll_after_return_window.py`, failing with the program of before the change; the unit test that held the old rule for the person's step says the new one, and one more was added. `tests/test_receipt_at_once.py`: its merge names an identity, for it failed where the person's own git settings are not at hand.

The gate of this change and of M31-P07g together: 936 tests in 196 files, 935 passed, 188.3 s, peak 1,255.8 MiB. The one failure was a test of the test tools that took the build profile of the run around it; it is freed from that and its file passes under both profiles (12 tests each); no source of the program changed after the gate. 750 unit tests of the window passed.

## Left

- Nothing.
