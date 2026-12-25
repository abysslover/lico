# M31-P02c Plan: A Change Of One Operation Of The Schema Runs The Tests That Name It

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02c-one-op-of-the-schema`
- Approved: the owner's words of 2026-12-25 on the speed of this work (a change of a part whose contract stands must not run most of the suite; a change is done in about ten seconds with its build)
- Updated: 2026-12-25

## Why

M31-P02b narrowed a change inside a component. The other wide gate of this milestone was the schema of the protocol: `src/lico_protocol/v1.py` is imported, directly or not, by 101 test files, because every test that speaks to a host validates what it sends and what it gets. So the two optional fields that M31-P07 added to two operations selected 105 test files, where a change of `ipc.rs` alone selects 20.

## The rule

The schema is a table. `REQUESTS`, `REPLIES` and `INVENTORY` are dict literals keyed by the name of the operation, the constants above them are the parts of the entries, and the functions under them look an entry up by the name they are given. A test that never names an operation whose entry changed validates against entries that are as they were.

A change of the schema that is only a change of entries and of their parts selects:

- the files that name one of the reached operations in quotes (a fixture file that names one counts through the tests that name the fixture),
- the files whose code uses a changed constant or a changed table as a name (a test that walks `REQUESTS` answers for every entry),
- the test files among them and the test files that import one of them.

The reached operations are the entries that differ and the entries built from a constant that differs, followed through the constants built from it.

The selection stays as wide as it was whenever the change is anything else: a function, an import, a spread of another table, an operation more or fewer (the list a host announces changes, and no test names that by an operation), a table that is no longer a literal, a function that reads a changed constant or walks a table, a text that cannot be parsed.

What this is not: no test and no file of the schema changes, and the rule reads only the text of the schema and of the files that name its operations.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `src/lico_measure/schema_ops.py`: `changed_ops`, `reached`, `namers`; one branch of `testmap.select` before the rule of a Python file | `tests/test_selection_schema.py` |
| S02 | The schema change of M31-P07 replayed through the rule | the count of test files, kept in the phase's private folder |
| S03 | `lico 0.10.34`, the documents | the gate of what changed |

## Acceptance

| Criterion | Checked by |
|---|---|
| A changed entry reaches its operation; a changed part reaches every operation built from it; anything else reaches everything | `tests/test_selection_schema.py`, the first test |
| A mention of a table in words selects nothing; its use in code does | the second test |
| The schema of the real tree is of the shape the rule reads | the third test |
| The selection itself answers so on a small git tree | the fourth test |

## Personal data & security

None: the selection of tests, no endpoint, no stored data.

## Manual inspection

None owed: nothing a person sees changed.
