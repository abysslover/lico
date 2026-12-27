# M33-P21 Report: The Dashboard In Numbers

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #121, main at 77729cd5
- Version: 1.0.1
- Plan: [M33-P21 plan](../../../plans/202612/20261227/20261227_27_M33-P21_the_dashboard_in_numbers_plan.md) (1.0.0)
- Branch: `phase/M33-P21-dashboard-in-numbers`
- Release: `lico 0.10.96`

## What there is now

- **A tab `Usage` in the Dashboard.** Four numbers: open now (and at work), ended, put away, in the search index.
- **Columns by day, week or month** with the tokens each program used. The pointer on a column says its numbers. A table says today, this week, this month and what came from the cache.
- **Claude and Codex** are counted from their own records, half a year back, also what was done outside Lico. **Agy and local models** are counted from this version on, as their turns end.
- **Nothing is read until somebody looks.** The first look reads all records once, with the lowest priority, and shows how far it is: 3,173 records with 54 GB took 158 s on the owner's computer. Later looks read only what was added.

## Limits

- Agy and local models have no numbers for the days before this version, nor for what is done outside Lico.
- Accounts of another computer (SSH) are not counted.
- A conversation copied into a second record is counted twice: 61 of 51,850 answers in the measured week.
- What each session sent out of this computer is not shown yet; it stands in the milestone.

## Checks

- The whole suite with the release build: 1150 tests in 216 files passed, 176.2 s on a computer that did other work too, peak 2.4 GiB of all workers together.
- The selection ratchet failed before it: a change of the toolbar reached 64 test files, 56 are allowed. The lines of the boards named the module of the tab, and through it the files window hung on the toolbar. What the picture shows is a module of plain values now (`numbers_view.rs`), and the number is 56 again.
- Looked at in a test window with half a year of made-up records: day, week and month, the pointer on a column, light and dark, English and Korean. The tab was not opened on the owner's own records; the count of those was measured without the window.
- 77 of 77 records of the design rules hold, every component receipt matches.
