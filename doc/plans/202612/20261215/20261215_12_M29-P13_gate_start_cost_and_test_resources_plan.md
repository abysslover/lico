# M29-P13 Plan: What every test pays before it begins, and the memory of the window's unit tests

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Branch: `phase/M29-P13-font-subset-and-slow-test-speedups`
- Base: `phase/M29-P12` tip (`3d98c995`, `lico 0.9.88`)
- Target release: `0.9.89`

## Problem

The hand-over of P12 named one cause (the system fonts loaded by the window's unit tests) and a list of slow files. Measuring first gave these causes:

1. **Unit tests of `lico-gui`** (47.7-49.5 s of processor time, 295-302 MiB at 4 threads): about a third of the time is the pixel loops of `lico-gui-primitives`, built without optimization in the test profiles; the memory is the font files of the other weights of the CJK families, which the fallback search opens.
2. **Every start of a host or a window in the gate build**: the host hashes its own program when it starts (`build_id`), 122 MB in the gate build, with an unoptimized byte loop. A window is ready after 1.3-1.6 s in the gate build (three rounds on a loaded machine).
3. **The memory sampler** (`ledger.py`) reads `/proc/PID/stat` of every process of the machine ten times a second, in the suite and again in each of its pytest jobs: 25-28 ms of processor time a sample with 870 processes.
4. **The selection** (`testmap.py`) strips and searches the same Rust sources again for each component.
5. **The tests of the suite itself** start pytest on small files outside the repository. Such a file has no pytest root, so pytest lists every folder above it: 6 s a job when the temporary folder holds 39,310 entries.
6. **The check of the receipts** (`cargo xtask stale`) hashes a component again for every component that depends on it: 12.4 s of processor time in each run of the suite (found during the last gate run).

## Deliverables

1. A font list for the unit tests by a rule over the installed faces (no font file in the repository), with a test that it draws what the full list draws.
2. `opt-level = 2` in the test profiles for the two workspace crates whose loops go over every byte of something large (`lico-gui-primitives`, `lico-core`), and no debug lines of outside libraries in the gate build. No product source changes.
3. A sampler that reads a stranger once, with the old rule kept in a test as the oracle.
4. Cleaned sources cached by their text; every selection identical before and after.
5. A pytest root for the small files of the suite's own tests.
6. `lico-gui` at 8 test threads, `lico-host` at 4; every run of the suite leaves `private/suite/<stamp>/summary.json`.
7. The two tests named as load-sensitive (`tests/test_agy_peers.py`, `ipc::bots_chats::tests::plan`): reproduce first, change only what is shown to fail. Result: the first was a race in the simulator and is repaired; the second could not be reproduced and is not changed.
8. Each component hashed once in a run of `xtask`, with the same hashes.
9. Characters outside the keyboard typed without remapping a key while the window reads, and a terminal test that waits for the output and not for the command (both found in the gate runs).

## Limits that stay

`tests/budget.toml` is not changed; no assertion is relaxed; no product behaviour changes; every `.rs` and `.py` file stays within 800 lines.

## Checked by

| Criterion | Checked by |
|---|---|
| The small font list draws what the full one draws | `the_faces_of_the_tests_draw_what_all_the_installed_faces_draw`, three mutants killed |
| The sampler counts the same processes | random process tables against the old rule, five mutants killed |
| The selection is the same | 1,802 selections compared between the old and the new code |
| The limits hold | `suite run --changed --receipts` without a GUARD line |
