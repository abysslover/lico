# M31-P02b Report: A change inside a component runs the tests of its own area

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #69, main at 64fc2331
- Version: 1.0.1
- Plan: [M31-P02b plan](../../../plans/202612/20261225/20261225_26_M31-P02b_a_change_inside_a_component_runs_the_tests_of_its_own_area_plan.md) (1.0.1)
- Branch: `phase/M31-P02b-inside-change`
- Approved: the owner's words of 2026-12-25 on the speed of this work
- Verdict: none owed (nothing a person sees changed)

## Result

The gate of a change inside `lico-chats` takes 27.4 s from the edit to the last check, build included, where the gates of M31-P02 and M31-P02a took about 245 s. It runs 61 tests in 22 files where 865 tests in 192 files ran.

## What was built

- `src/lico_measure/inside.py`: `public_lines` (what other crates can name of a source, read by lines; a doubt counts as public) and `inside_change`.
- `src/lico_measure/testmap.py`: a change of a source of a component that leaves those lines as they were selects the component's own tests and the tests of the component's own area, and no test of the other modules that use it.
- `tests/testmap.toml`: the table `[component_areas]`; its first line is `lico-chats` with `chats`, `host_held`, `gui_held`. A component with no line is selected as before.
- `lico 0.10.28`. Nothing of the program changed.

## Evidence

Files under `private/scratch/202612/20261225/00029_m31_p02b_inside_change/`.

| What | Result | File |
|---|---|---|
| The tests of the rule | 3 passed; on the real map a change inside `lico-chats` selects 25 of 213 test files | `targeted_3.log` |
| The rule asked of the published changes | the three files of M31-P02a: inside; `mod.rs` of M31-P02 (a new public function): not inside, asked as before | `real_tree_check.log` |
| Every source of every component read | 465 files in 0.62 s, none unreadable; 7,969 of 90,619 lines count as public | `real_tree_check.log` |
| The gate of this phase | 85 tests in 6 files passed, 9 skipped by receipt, 14.7 s, peak 292.8 MiB | `gate_2.log` |
| The gate of a change inside `lico-chats` (a new text in the body of `mark`), once | 27.4 s whole: the component's tests 2.2 s, the build and 61 tests in 22 files 24.7 s (the tests 16.6 s, peak 807.8 MiB), the receipts 0.2 s | `gate_inside_1.log`, `inside_select_1.log` |

## What went wrong on the way

- The first gate failed twice (`gate_1.log`). I had added the area `chats` to the two running-elsewhere test files; that raised what two host modules select over their ratchets (`folders.rs` 107 over 105, `toolbar.rs` 58 over 56). The tags are as they were, and the component names three areas instead.
- `tests/test_job_tmp.py` failed, and fails alone on the tree as published: since 0.10.24 the build asks `rustc` which linker there is, and the test's stand-in for the build answered that question too. No gate had selected the file since. The test now leaves that question out of the stand-in; what it asserts is unchanged.

## Limits

- Only `lico-chats` has areas. Each other component needs its line before a change inside it is short; without one it is selected by the modules that use it, as before.
- The rule reads lines, not the compiler: a `pub` item of a private module counts as public, so some changes that are inside are still asked widely.
- It is no measure that the tests of the area notice a fault of the change. A change of what the component does that only a test of another area would notice is not found by the gate of that change; the whole suite still runs it.
- A module of the host that many modules use (`new_session.rs`) is out of reach of this rule.
- After the timed gate the runner's wrapper stopped 4 processes the job had left. What they are is still not known (said in the M31-P02a report); it is not looked into here.
