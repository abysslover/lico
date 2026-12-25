# M31-P02c Report: A change of one operation of the schema runs the tests that name it

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #76, main at 426fba37
- Version: 1.0.1
- Plan: [M31-P02c plan](../../../plans/202612/20261225/20261225_38_M31-P02c_a_change_of_one_operation_of_the_schema_runs_the_tests_that_name_it_plan.md) (1.0.0)
- Branch: `phase/M31-P02c-one-op-of-the-schema`
- Approved: the owner's words of 2026-12-25 on the speed of this work
- Verdict: none owed (nothing a person sees changed)

## What changed

A change of `src/lico_protocol/v1.py` that is only a change of the entries of some operations (or of the constants they are built from) selects the test files that name those operations, the test files whose code uses a changed table by its name, and the test files that import one of either. Every other change of the schema selects what it selected before.

## The figures

| What | Test files selected |
|---|---|
| Any change of the schema, before | 105 of 214 (imported by 101) |
| The schema change of M31-P07 (two optional fields of `session.choices` and `session.choose`) replayed through the rule | 13 |
| A change of `ipc.rs` alone, for comparison | 20 |

The first form of the rule gave 111 for the replay, not fewer: it counted a file as reading a table when the word stood in a comment, and one such file is imported by everything that imports the schema. The rule now reads the names of the code (the syntax tree), and a mention in words selects nothing.

## What keeps it safe

The rule answers "everything, as before" for a change of a function, of an import, of a spread, of the set of operations, of a table that is no longer a literal, and for a function that reads a changed constant or walks a table. The third test fails when the schema of the real tree is no longer of the shape the rule reads.

## Tests

| Test | What it pins |
|---|---|
| `tests/test_selection_schema.py` (4 tests, 0.2 s) | which operations a change reaches and when it reaches everything; which files name an operation; the shape of the real schema; the selection on a small git tree |

The gate of this change: 151 tests in 15 files passed, 22.6 s, peak 521.6 MiB.

## Also corrected

The owner's guide said that where agy keeps its sign-in was not checked. It was measured on 2026-12-25: an agy account of Lico finds the sign-in of the person over the session bus of the desktop session. The guide says so now (1.68.9).

## Left

- The other wide rule: a Python file of `src/` that many tests import (the reference host, the test rig) still selects every importer.
