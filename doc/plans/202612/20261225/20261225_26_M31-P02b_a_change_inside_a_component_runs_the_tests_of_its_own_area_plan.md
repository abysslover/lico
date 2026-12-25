# M31-P02b Plan: A Change Inside A Component Runs The Tests Of Its Own Area

- Status: in_progress
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02b-inside-change`
- Approved: the owner's words of 2026-12-25 on the speed of this work (a change of a component whose contract stands must not run most of the suite; a change is done in about ten seconds with its build)
- Updated: 2026-12-25

## Why

M31-P02 and M31-P02a changed two files of one component, `lico-chats`. Each gate selected 192 or 193 of the 212 test files and took about three minutes (184.5 s and 179.6 s for the tests alone). The selection has two rules for a source of a component: a file with a record that its own tests hold (a solid file) whose promises, texts and numbers are as they were keeps the users of the component out; every other change asks the tests of every area of every module of the host that names the component. A change that adds a private function or a text to a file is of the second kind, and most work on a feature is such a change.

## The rule

A change of a source of a component that leaves what other crates can name of it as it was selects:

- the component's own tests and those of the components that depend on it (as a solid file does),
- the test files of the component's own area, named in the new table `[component_areas]` of `tests/testmap.toml`,
- and no test of the other modules of the host that use the component.

What other crates can name is read by lines (`src/lico_measure/inside.py`): the plain `pub` items, every line of a public type or trait and of the `impl` of a trait, the head of every `impl`, the attributes of those. Private items, items with `pub(...)`, the bodies of functions and test code do not count. A line the reading does not know counts as public, so a doubt selects more and never less. The build of every gate still fails when a user of the component no longer fits.

A component with no line in the table is selected as before. The first line is `lico-chats` with three areas: `chats` (the list of chats) and `host_held`, `gui_held` (which chat another program holds: the running-elsewhere tests ask what `lico-chats` does). No area tag of a test file changes: adding `chats` to the two running-elsewhere files raised the number of tests two host modules select over their ratchets (`folders.rs` 107 over 105, `toolbar.rs` 58 over 56), and a ratchet is not raised.

What this is not: it is no measure that the tests notice every fault (that is the solid record, and it stays). It moves the question from "who names the component" to "did what they can name change".

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `src/lico_measure/inside.py`: `public_lines`, `inside_change` | `tests/test_selection_inside.py` |
| S2 | The branch of `src/lico_measure/testmap.py`, the table and the area tags of `tests/testmap.toml` | the same file, on a small tree and on the real map |
| S3 | The rule asked of the two published changes of `lico-chats`, and of every source of every component | `real_tree_check.log` |
| S4 | The gate of a change inside `lico-chats`, timed once | `inside_gate_1.log` |
| S5 | Version `0.10.28`, CHANGELOG, `tests/README.md`, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | A body, a new private function with a private constant, a field of a crate-only type, a new file that shows nothing: the component's tests and the tests of its area, no test of a module that uses it | the test on the small tree |
| 2 | A new public function, a public signature, a public constant, a field of a public type: selected as before | the same test |
| 3 | A component with no area is selected as before | the same test |
| 4 | On the real map a change inside `lico-chats` selects at most a quarter of the test files, the running-elsewhere tests among them | the test on the real map |
| 5 | The change of M31-P02a is read as inside, the change of M31-P02 (a new public function) is not | `real_tree_check.log` |
| 6 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

Nothing of the program changes; no data is read or kept. The rule only chooses which tests run.

## Manual inspection

None: nothing a person sees changes. The evidence is the selection and the time of the gate.

## Progress

- [x] S1
- [x] S2
- [x] S3
- [ ] S4
- [ ] S5
