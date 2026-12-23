# M30-P12 Plan: The version line of a component selects what its sources select, and two tests left red are repaired

- Status: done
- Version: 1.1.0
- Branch: `phase/M30-P12-version-line-selects-what-its-sources-select`
- Base: `main` (`31c4f67`, `lico 0.10.10`)
- Target release: `0.10.11`
- Approved: the owner's word of 2026-12-23 after the close of M30 (go on as recommended, improve what was not done and the limits, then go to the next step), and his mid-check of the same day: the tests grow in number, is the modular structure going backwards.

## Problem

1. **A version line selects like the whole component.** Every phase that changes a component raises its version line. The selection of tests took any change of a component's manifest for a change of the component: the version line of `lico-cli` selected 192 of 209 files of the suite while the source that was changed selected 19 (found in M30-P09). The same holds for a line of `[dev-dependencies]`: M30-P11 added one to 11 components.
2. **Two tests are red on `main`.** Found at the start of this phase by running `tests/test_selection.py` on the published tree (`selection_on_main_1.log`: 2 failed, 53 passed):
   - the list of the components a build input of the binary runs lacks `lico-testkit`, the component M30-P11 added;
   - a change of `components/ssh/src/ssh.rs` selects 47 files of the suite, its ratchet says 45. Since M30-P09 (`fanout_diff_2.log`: 45 on the tree of M30-P07, 47 on the tree of M30-P09): the word search of another computer names its part of the ssh component itself since then, so a change of the component selects the two files of the search.
   Neither gate ran `tests/test_selection.py`: a file that left the tree selected the tests that read which files exist, a file that entered it did not, and no phase after M30-P08 changed the map or the selection.

## Measured before the design

- What the manifest of each component selects (`selection_before_1.log`): `lico-chats`, `lico-cli`, `lico-creds`, `lico-screen-tools` 192 of 209 files; `lico-core` 170; `lico-util` 148; `lico-calls` 141; `lico-host-guard` 109; `lico-host-fs` 104; `lico-driver` 100; the sum over the 53 components 2,273.
- Who reads the version of a component at build time (`CARGO_PKG_VERSION`): two sources, `components/host-guard/src/offered_probe.rs` and `components/engine/src/lib.rs`. No other form (`crate_version`, a build script) is in the tree.
- The workspace uses the feature resolver 2: what a dependency of a component's tests turns on stays out of the other builds.
- Where the test of the search on another computer can live without a selection growing (`ratchet_try_1.log`, `intersection_2.log`): a file of its own, or the file of the sessions and files of another computer, raises three other ratchets by one (`folders.rs` 106 of 105, `toolbar.rs` 57 of 56, `session.rs` 159 of 158); the file of the ssh window is selected already by a change of the ssh component and by every ratcheted change that selects the search.

## What is built

1. **`src/lico_measure/manifests.py`** (new; the selection module had 5 lines left of its 800): the classifier of the manifests of the binary, moved as it was, and three new questions.
   - `component_manifest_change(path, base, root)`: `{"version"}`, `{"dev"}` or both when a component's manifest differs from the commit only in its version line and in `[dev-dependencies]`; nothing for any other change, for a new manifest, for one that is as it was.
   - `version_readers(component, files, root)`: the sources of the component that read its version.
   - `entered(paths, base, root)`: the paths that are in the tree and were not in the commit.
2. **The selection** (`src/lico_measure/testmap.py`): such a manifest selects the component's own tests, those of the components that depend on it, and the verification of the receipts (their inputs changed), and no test of the modules that use the component. With a changed version line, the sources that read the version are asked about as if they had changed. A file that entered the tree and is not inert selects the tests that read which files exist.
3. **The two red tests.**
   - `lico-testkit` is added to the pinned list.
   - The test of the word search on another computer goes, as it is, from `tests/test_words_window.py` to `tests/test_local_ssh_window.py` (the chats kept on another computer), and the module of that search gets an area of its own, `search_there`, which that file carries. A change of the ssh component selects 45 files again, and it runs that test without the two tests of the search of this computer. To keep the file under 800 lines its test of the terminal opened on another computer goes, as it is, to `tests/test_ssh_sessions_and_files.py`. No ratchet is raised.
4. **Tests**: `tests/test_selection_manifests.py` (new, small git trees only) holds the new rules and takes the test of the manifests of the binary out of `tests/test_selection.py` (800 lines before).

## Not in this phase

- The five components whose sources select more than 100 files of the suite (the mid-check named them).
- A measure of cost in tests or seconds in place of the count of files (see the report: every ratchet stands at its bound, so no test file can be added to a wide area).

## Personal data and security

No endpoint, no stored data of a person, no network. The new code reads git and the manifests of the tree. The tests write small trees in the test's own temporary folder.

## Manual inspection

Nothing of the window changes. What can be looked at is the measure: `selection_after_1.log` (what each manifest selects, before and now) and `red_4.log` (16 breaks, each noticed).

## What differs from the plan as first written (1.0.0 -> 1.1.0)

- The second red test (the ssh ratchet) was not known when the phase was named; it is repaired here because it is the same miss (a gate that did not run the selection tests).
- The first home tried for the moved test (the file of the sessions and files of another computer) raised three other ratchets and was given up (`ratchet_try_1.log`).
- A red run left a compiled file of a broken source that Python took for the file put back (same length, same second): the test file failed 60 times of 60 on a whole tree (`repeat_1.log`). The red runs keep no compiled file now (`python -B`); 0 of 30 after (`repeat_2.log`).
