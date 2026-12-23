# M30-P12 Report: The version line of a component selects what its sources select, and two tests left red are repaired

- Status: done (2026-12-23, `lico 0.10.11`)
- Version: 1.0.0
- Plan: [M30-P12 plan](../../../plans/202612/20261223/20261223_24_M30-P12_version_line_selects_what_its_sources_select_plan.md) (1.1.0)
- Branch: `phase/M30-P12-version-line-selects-what-its-sources-select`
- Verdict: pending (nothing of the window changed; the measure and the red runs are the evidence)

## What a person sees

Nothing. This phase is about which tests a change runs.

## What was wrong

1. Every change of a component raises its version line, and the selection took any change of a component's manifest for a change of the whole component. The version line of `lico-cli` selected 192 of 209 files of the suite; the source that was changed selected 19.
2. Two tests of `tests/test_selection.py` were red on the published `main` (`selection_on_main_1.log`: 2 failed, 53 passed), and no gate had run that file since M30-P08:

| Test | Red since | Why |
|---|---|---|
| the list of the components a build input of the binary runs | M30-P11 (`0.10.10`) | the new component `lico-testkit` was not in the list |
| a change of `components/ssh/src/ssh.rs` selects at most 45 files of the suite | M30-P09 (`0.10.8`) | it selected 47: the word search of another computer names its part of the ssh component itself since then, which made the two files of the search tests of a change of that component (`fanout_diff_2.log`: 45 on the tree of M30-P07, 47 on the tree of M30-P09) |

Why no gate ran them: `tests/test_selection.py` reads which files exist. It was selected when a file left the tree, and not when one entered it; and the map or the selection, whose change also selects it, was not changed by M30-P09, M30-P10 or M30-P11.

## What was built

| Where | What |
|---|---|
| `src/lico_measure/manifests.py`, new (124 lines) | The classifier of the manifests of the binary, moved out of the selection module as it was (that module had 5 lines left of 800; 697 now). New: `component_manifest_change` (a component's manifest differs only in its version line and/or `[dev-dependencies]`), `version_readers` (the sources of a component that read `CARGO_PKG_VERSION`), `entered` (the paths that are in the tree and were not in the commit). |
| `src/lico_measure/testmap.py` | Such a manifest selects the component's own tests, those of the components that depend on it and the verification of the receipts, and no test of the modules that use the component; with a changed version line, the sources that read the version are asked about as if they had changed. A file that entered the tree and is not inert selects the tests that read which files exist. |
| `tests/test_selection_manifests.py`, new (7 tests, small git trees only, 0.3 s) | The new rules, and the test of the manifests of the binary, moved out of `tests/test_selection.py` (800 lines before, 773 now). |
| `tests/test_selection.py` | `lico-testkit` in the pinned list; the new area in the list of the areas. |
| `tests/test_local_ssh_window.py`, `tests/test_words_window.py`, `tests/test_ssh_sessions_and_files.py` | Two tests changed their file, each as it is (the script `move_two_tests.py`; only the names of two helpers follow the file). The test of the word search on another computer went from the file of the word search window to the file of the ssh window, with the other tests of what is kept there. To keep that file under 800 lines (769 now), its test of the terminal opened on another computer went to the file of the sessions and files of another computer. |
| `tests/testmap.toml` | A new area `search_there`, carried by `tests/test_local_ssh_window.py` and given to the module of the search on another computer and to the screen of the word search; the entry that names the part of the ssh component by path points at the new file; the comment of `[tree]` says "leaves or enters". |

No Rust source changed. No ratchet was raised.

## Verification

| What | Result | Where (scratch folder `00026_m30_p12_version_line_selects_what_its_sources_select`) |
|---|---|---|
| What each of the 53 component manifests selects, measured in a committed copy of the tree | version line alone: 4 files of the suite (the guards) for 52 components, 19 for `lico-host-guard` (a source of it reads its version; that source selects 19; `lico-engine` reads its version too, and its source selects the 4 guards). A dependency of the tests alone: 4 for all. Sum over the components: 2,273 before, 227 (version line), 212 (dependency of the tests) | `selection_before_1.log`, `selection_after.py`, `selection_after_1.log` |
| The largest: `lico-chats`, `lico-cli`, `lico-creds`, `lico-screen-tools` | 192 -> 4; `lico-core` 170 -> 4; `lico-util` 148 -> 4 | the same |
| The change sets of earlier phases, asked again with the rules as they stand | M30-P09: 131 of 210 files (its gate ran 191 of 208), and `tests/test_selection.py` is selected. M30-P11: 193 of 210 (its gate ran 192 of 209; it changed a source of `lico-chats`, which selects 192 alone), and `tests/test_selection.py` is selected. M30-P10: 174 of 210 (it changed `lico-core`) | `replay.py`, `replay_p11_1.log`, `replay_p09_p10_1.log` |
| The ratchets after the move | `ssh.rs` 45 of 45, `ssh_remote.rs` 45 of 45, `folders.rs` 105 of 105, `toolbar.rs` 56 of 56, `session.rs` 158 of 158, `pathbar.rs` 11 of 11 | `ratchet_try_1.log` (the first home tried: three ratchets over), `far_test_selected_by_1.log` |
| Who runs the moved test | a change of the search module there, of the search module, of the screen of the word search, of any source of the ssh component, of the part of `lico-sayings` it uses, of the two test files it takes helpers from | `far_test_selected_by_1.log` |
| The selection tests | 61 passed (54 + 7), 20 s; on `main` before: 2 failed, 53 passed | `selection_on_main_1.log` |
| Red runs: 16 breaks, one at a time, each file put back byte for byte | 16 of 16 noticed: 13 breaks of the new rules (a version line never narrow, a dependency of the tests never narrow, a dependency of the product counted as narrow, the rest of `[package]` not compared, no reader of the version, nothing entered, everything entered, a file that is gone counted as entered, an inert file selecting the readers, no verification, the dependents forgotten, the readers not asked about, the base forgotten), and 3 of the repairs (the search area given back to the far search, the component out of the list, the area not known) | `red.py`, `red_4.log` |
| The first red run found a case the test did not hold | a dependency of the product together with a version line passed the broken rule; the case was added and the break is noticed | `red_1.log`, `red_2.log` |
| The three test files of the move, with the real window | 14 tests passed (2 + 8 + 4; before the move 3 + 8 + 3), 22.4 s, peak 583.0 MiB | `moved_tests_1.log` |
| The new test file, repeated | 0 failed runs of 30 | `repeat_2.log` |
| The gate (`suite run --changed --receipts`) | 126 tests in 15 files of the suite and `cargo xtask verify`: 126 passed, 22.7 s, peak 723.2 MiB, exit 0 | `gate_1.log` |

New tests: 6 (the seventh of the new file was moved). No test was removed or weakened; the two moved tests assert what they asserted.

## Mistakes of this phase and of the phases it repairs

1. **M30-P09 and M30-P11 each left a test red on the published `main`**, and their reports said the gate passed. Both gates did pass: they did not run the file. I had no rule that a phase which adds a file, or changes who names a component, runs the selection tests; the rule for a file that enters the tree is now in the selection itself.
2. **The first home I chose for the moved test raised three other ratchets** (`folders.rs`, `toolbar.rs`, `session.rs`, each by one). Found by the selection tests before anything was run; the test was put where no selection grows.
3. **A red run left a compiled file of a broken source.** A break of the same length as the text it replaced, put back within the same second, left a `.pyc` that Python took for the restored file: the new test file then failed 60 times of 60 on a tree that was whole (`repeat_1.log`), and the red run before it had named a test that the break could not reach (`red_2.log`). The cause was found by reading the file (it was whole) and the dates; the red runs keep no compiled file now (`python -B`), and after them 0 of 30 failed. The same could have happened in the red runs of earlier phases; their gates ran after and passed, so no stale file stayed.
4. **My note of the start of this phase said the selection tests had become slower** (10 s to 20 s). They take 20 s on `main` too; the 10 s was a run that stopped at its first failure.

## Limits

- **A source file changed with the version line selects what it selected.** The rule takes the version line out of the sum, not the source: a phase that changes a source of `lico-chats`, `lico-cli`, `lico-creds`, `lico-screen-tools` (192 files) or `lico-core` (170) still runs most of the suite. Asked again with the new rules, the change set of M30-P11 selects 193 files, one more than its gate ran.
- **Every ratchet on the number of selected files stands exactly at its value.** A new test file in a wide area, or a new true edge between a component and a module, breaks one; the only way that raises none is to put a test into a file that is selected already, as here. The count of files is a coarse measure of cost (the moved test costs the same wherever it lives); a bound in tests or seconds is not built.
- **The moved test lives in a file about the ssh window, not in the file of the word search window.** The note at the top of the word search file says where it is.
- **A change of the search module there no longer selects the two files of the search of this computer** (5 files where it selected 6): the far search is reached only with a computer named.
- **The readers of a version are found by the text `CARGO_PKG_VERSION`** in the sources of the component. A version read another way (none is in the tree) would not be seen.
- **The rule for the dependencies of tests stands on the feature resolver 2** of the workspace; a test holds the workspace to it.
- `pri-heavy` stopped 7 leftover processes after the run of the three window test files and 7 after the gate, as after earlier gates (8 to 13); not looked into.

## Personal data and security

No endpoint, no stored data of a person, no network. The new code reads git (`show`, `rev-parse`, `ls-tree`) and the manifests of the tree; the tests write small trees in their own temporary folder. Nothing private is in the files added (the scans of the publication routine check it).

## Steps

| Step | What |
|---|---|
| 1 | The measure of what each manifest selects; the readers of a version |
| 2 | `manifests.py`: the classifier moved, the three new questions; the narrow answer and the rule for a file that enters, in the selection |
| 3 | The two red tests found on `main`; the phase that made each red found by asking trees of earlier phases |
| 4 | The move of the two tests and the new area; the first home given up |
| 5 | The new test file; the red runs; the stale compiled file found and the red runs repaired |
| 6 | The measure after, the replay of earlier change sets |
| 7 | Version `0.10.11`, the documents, the close of the milestone, the gate, this report |
