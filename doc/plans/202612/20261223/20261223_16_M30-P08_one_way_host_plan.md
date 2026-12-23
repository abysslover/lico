# M30-P08 Plan: The modules of the host name each other one way again, and the rule that says so is run

- Status: done (2026-12-23, `0.10.6`; [report](../../../reports/202612/20261223/20261223_17_M30-P08_one_way_host_report.md))
- Version: 1.0.0
- Branch: `phase/M30-P08-one-way-host`
- Base: `main` (`bb0c44f`, `lico 0.10.5`)
- Target release: `0.10.6`
- Approved: the owner's word of 2026-12-23 after the close of M30 (go on as recommended, improve what was not done and the limits) and his mid-check of the same day: the number of tests grows, is the work going against the modular structure that was made with effort

## Problem

The owner asked for a mid-check of the modular structure. It was measured, and the answer is yes: this milestone went against it, in one place, and nothing said so.

1. **A cycle of nine modules, made by M30-P02.** Since M28 the modules of the host name each other one way: zero cycles. M30-P01 and M30-P02 put the record that is kept on another computer into the adapter of the Local LLM (`local`), and then let the hubs call it by name: the registry of sessions, the two doors (`ipc`, `http_api`), the maker of sessions and the list of the parts. The adapter in turn named `ipc` and `folders`. The result is one cycle: `admin, create, folders, ipc, local, new_session, place, registry, tools`.
2. **What it costs.** The selection of tests follows who names whom. Before M30-P02 a change in 7 of the 58 files of the host program selected more than 100 files of the suite; since then it is 32 of 59, because a change in any module of the cycle reaches every module that names one of them. That is the growth the owner saw: not many new tests (73 in the whole milestone, 1.7%), but the same tests run for far more changes.
3. **The rule was there and was not run.** `tools/xtask/tests/tools.rs` pins the size of the biggest cycle at zero, says that no module of the library names the adapter `local`, and that `ipc` is named only by the start of the host, the control API and the list of the parts. Five of these tests are red on `main` today. They are selected only when the tools themselves change, so six phases passed their gates without running them. The report of the mid-check said that no test pins the cycles: that was wrong, and is corrected here.
4. **How it was seen.** The gate of M30-P07 selected the whole suite (a test file was renamed), ran the tools' tests and failed. M30-P07 waits, finished and unpublished, until this phase is on `main`.

## What is built

1. **The kernel says what happened, the adapter answers.** Three events are added to the parts of the kernel (`lico-core`, `hooks`), each empty by default: a session was found again after a restart; the tab of a session is looked at; a request to make a session may be completed by a part that knows the conversation it names. The registry and the two doors say these events and name no adapter.
2. **The adapter gives its own part.** The part of the record kept on another computer moves from the list of the host's parts into the adapter, which registers it itself when the executable registers the adapter (after the host's own parts, as before). The five functions that other modules called become private.
3. **The check of a completed request stays in the hub.** What the note beside a record says is trusted no more than a request. That check (it must name a model server and be a request the host takes) moves out of the adapter into one function of `ipc` that both doors use; the adapter no longer names `ipc` or `folders`.
4. **Which kinds are the model server driver's is asked of the port.** `lico_driver::local_kind` replaces the function of the adapter that the hubs called.
5. **The rule is run when what it reads changes.** A change of a Rust source of the host library, of the kernel, or of the two modules whose state is a slot of the kernel selects the tools' tests (about 4 s). To make room for it the Python import graph moves out of the selection module, which was at its limit of 800 lines, into a module of its own.

Nothing a person sees changes: same requests, same answers, same lines in the tab.

## Personal data and security

No new endpoint, no new stored data, no new field of a request. The one check that guards what a far computer's note may put into a request (`record_format`) is moved, not changed, and both doors still pass through it; the tests that pin it (a note with a field the host does not take, a note that names no model server) run against the new place and are shown red without it.

## Out of scope

- The five components that still select more than 100 files of the suite when they change (`screen-tools`, `creds`, `chats`, `core`, `calls`): as at the end of M29, named in the report with their numbers.
- Moving the record kept on another computer out of the host program into a component of its own (about 1,700 lines of M30 are in the host program): a later phase, decided by measure.
- The split of `tests/test_selection.py` (800 lines after this phase): due before its next line.

## Checked by

| What | How |
|---|---|
| Zero cycles, nobody names the adapter, `ipc` named by three modules | `cargo xtask graph`; `cargo test -p lico-xtask` (5 red before, 0 after) |
| The three events reach every part in order; a create is completed by the first part that takes it | a unit test of the host's `hooks` tests with recording parts |
| The record kept on another computer behaves as before | the existing unit tests of `local` (kept record, kept lines, opened by name) and the window test of a chat over ssh, unchanged in what they assert |
| The hub's check of a completed request | red run: without it the tests of the note fail |
| The adapter's part is registered by the executable | red run: without it the window test of a chat another Lico kept fails |
| The rule is selected | an assertion in `tests/test_selection.py` on the real tree; red run without the selection line |
| The cost comes back | files of the host program that select more than 100 suite files, before and after (`fanout_by_component.py`) |
| The gate | `python -m lico_measure.suite run --changed --receipts`, limits 180 s and 1,536 MiB |

## Manual inspection

Nothing to look at: no pixel and no word of the program changes. The numbers of the graph and of the selection are the evidence.

## Progress

- [x] S1 the three events in the kernel, the adapter's own part, the hub's check, the port's kind check
- [x] S2 the selection of the tools' tests, the split of the selection module
- [x] S3 tests and red runs
- [x] S4 measures (graph, fan-out), documents, version `0.10.6`, receipts
- [x] S5 gate (884 tests in 174 files passed), commit, publication
