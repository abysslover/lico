# M28-P06e Report: The Local LLM Session Is A Component (`lico-local`), With A Port The Component Owns And The Host Implements

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_25_M28-P06e_local_component_plan.md](../../../plans/202612/20261211/20261211_25_M28-P06e_local_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06e-local-component`, on `main` (`b87f233`); the plan is `2aa3bbc`
- Program version: 0.9.58

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/local/` (`lico-local 0.0.1`; dependencies `lico-driver`, `lico-convo`, `lico-llm-http`, `lico-llm-wire`, `lico-toolloop`, `serde_json`; dev `lico-llm-fake`): `model.rs` moved with `git mv` (196 lines), `lib.rs` (282 lines) holds `Local`, `Keys`, the port `Surface` with `Begin` and `Answer`, the worker, the handle and the plain words of an end line; `SPEC.md`. |
| S2 contract and receipt | `tests/contract.rs` (12 tests, a recording `Surface` and the fake server), `src/tests.rs` (6 unit tests: the words of every end of a turn, the words of a record that cannot be opened, what a session needs); `cargo xtask test lico-local --record` (18 tests in 1.0 s of 30, peak 3.8 MiB of 256, compile 3.3 s); `check`, `graph`, `verify` clean. |
| S3 the host | `local/mod.rs` (186 lines): `Port` (a `Driver` that downcasts the two handles and plugs the component in; `with_kind` for the tests), `HostSurface` (the six methods; `finish` is the whole former `Worker::finish` under one lock, then the peer reply and the notice outside it), `register`, `key_command`; `keys.rs` (37) loses the trait; `hosttools.rs` (36) has the tools of the host, the call and the mapping of an answer (`answer`); `tests.rs` (319 lines, 12 hub tests); `system_tests.rs` unchanged (4). |
| S4 testmap and selection | no new host file, so no new line of `tests/testmap.toml` (`local = ["host"]` is there); `tests/test_selection.py` has `lico-local` in the set for a `Cargo.lock` change; the classifier of staged paths names no file that would select everything; `tools/`, `tests/`, `components/` searched for the old paths of the module (none). The graph test of the tools still holds: the adapter is outside the cycle and only `main.rs` names `local::register()`. |
| S5 the rest | mutants (below), measure (below), the four system tests against the release program of the commit, 0.9.58 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## Where each of the 13 tests went

| Today (13) | Component | Host |
|---|---|---|
| the status names the model from the start | | stays as it was |
| a message streams the answer | line by line to the host, both sides into the record, the first request, no key | the real log has the lines and `[turn completed]`, the tools offered are the host's, in its order |
| a tool round | the call goes to the host, its answer is in the record and in the next request, a refusal and a picture are told in words | the real tool `sessions` answers |
| a tool that needs a card | waiting ends the turn after one request, the next message goes on | the real card tool leaves its card and the decision message starts the next turn |
| a key only when asked | all of it | |
| a server that is gone | the lines and the recovery | the session stays running and idle and takes the next message |
| a close cancels | the cancel within about a second, the record without the cut answer, `purge` | the real close keeps the record and ends the stream |
| a resume | a second start shows the earlier turns, a full queue says busy | the real resume reads the record again |
| a damaged record | the torn line is cut and said, the damaged one refused and said | the real resume of a damaged record |
| chat only, window, Ollama | all of it | |
| the key command refuses | | stays |

None dropped. The host keeps nine of the thirteen, each with fewer assertions, and has three new ones (below).

## Measured (one run each unless said, said as it is)

| | Before (the cold build and the release program: the commit before, built again in this session; the others: the figures of P06d, an earlier session) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,150 MiB | 1,135 MiB (401 MiB under the bound of 1,536) |
| Build after a host edit (host tests) | 738 MiB (P06d) | 736 MiB |
| Build after a host edit (window tests) | | 687 MiB |
| Build after a window edit | 685 MiB (P06d) | 684 MiB (684 in the second run) |
| Component test build | | `lico-local` 161 MiB |
| `lico-local` alone | | 18 tests in 1.0 s, peak 3.8 MiB (budget 256 MiB, 30 s) |
| Tests | 2,545 | 2,562 (926 window + 1,005 host + 18 `lico-local` + the other components as before) |
| Release program (built fresh the same way, the commit before in a worktree) | 15,574,672 bytes | 15,650,960 bytes (+76,288, +0.49%), the same 6 warnings |
| Host graph | 210 modules, biggest cycle 52 | 209 modules, biggest cycle 52, 418 production edges |
| Test selection for a change inside it | 1 prefix (`local::`), 180 Python files | `lico-local`: its 18 tests, the same prefix, the same 180 files |
| The four system tests of `local`, release program of the commit | | 4 passed in 1.01 s |

The host went from 1,006 to 1,005 listed tests: of its 17 for `local` (13 hub tests and 4 system tests) four hub tests left for the component (the key, and the chat-only, window and Ollama ones) and three hub tests are new, so -4 + 3 = -1; the component has 18, so the total moves by -1 + 18 = +17.

### The release program is 76,288 bytes larger

The first move to change it by more than a few hundred bytes (P06d: +192). To see where, I built both commits again with the symbols kept (`CARGO_PROFILE_RELEASE_STRIP=false`) and added the size of every symbol by name: the total is +59,803 bytes. The new crate's own functions are +20 KiB and the host's -13 KiB (net +7 KiB for the moved code). The rest is generic code of the standard library (`std::sync::mpmc` channels, `Arc::drop_slow`, `alloc`), `serde_json` and `hashbrown` instantiated in the new crate as well as in the host, because the release profile has `lto = false` and 16 codegen units, and inlining that shifted in functions the move did not touch (`claude::handle` +9.6 KiB, `board_ops::decisions::run` +6.8 KiB, and the opposite in others). That is the explanation the symbols support; I did not try to make the program smaller, because the profile is the owner's and a move changes nothing else.

## Changes of the code tried against the tests

Component (`private/scratch/202612/20261211/00012_m28_p06e_mutants/mutants.sh`, one change at a time, each restored after): the queue of 17 instead of 16; any target accepted; the purge that keeps the record; a stop that does not cancel; a stop that keeps the queue; a full queue that says "disconnected" instead of "busy"; a waiting answer counted as ok; an answer "pending" counted as done; a picture read as text; the last line of the record dropped; no tools offered; a torn last line not said; a damaged record not said; a refusal of a tool counted as done; the name of the tool not said; the key always sent; the key written to a note; the text-only decision forgotten; the dropped turns not said; the window of an Ollama server not asked; the window the person gave overruled; a message too big sent; a default window of 4096. All 23 fail at least one test. One ("picture") first survived because the string I changed was the one in a comment; with the whole literal of the code it fails the test, and the file was checked to be as before.

The host's glue (`mutants_host.sh`): the model not named in the status; the record in another folder; the line of the model not appended; the end lines not noted; the turn never idle; the deferred replies not flushed; the peer reply not delivered; no notice; `ok` ignored (the reply of a failed turn sent); no tools; a picture read as nothing; any target accepted. The first round: 6 of 12 survived (deferred, peer reply, notice, `ok`, picture, target). After the three tests added, **11 of 12 fail at least one test**. The one that does not: **no notice**. `notify::on_turn_finished` does nothing under `cfg!(test)`, so no hub test can say it. The four system tests run the real program but I did not run them against this change, and the rig takes the desktop bus away (`DBUS_SESSION_BUS_ADDRESS` is removed), so I do not expect them to say it either. It is said here and left.

## Deviations, said plainly

1. **The host has 12 hub tests, not nine.** Three were added after the first round of the glue's mutants: a session with no target, or with an empty model, is refused through the driver (and the mapping of a tool's answer, a picture is not text, became the function `answer` so that it can be said); the answer of a turn that ended well goes back to the session that asked and the words of a failed turn do not; a reply that waited for the turn is sent to the model when the turn ends.
2. **The selection of tests does not get narrower.** The module was already named by one prefix and 180 Python files; the component adds its own 18 tests to the same.
3. **The release program grew by 76,288 bytes** (above).
4. **`cargo xtask system` does not run any entry.** It builds the release program and then looks for the test program of the package `lico`, which has no tests (the system tests are in the library of `lico-host`), so each of the ten entries fails with "running 0 tests" in 0.0 s. Its code is unchanged by this phase and I did not run it on the commit before. I ran the four entries of `local` directly: `LICO_BIN=<release program of the commit> cargo test -p lico-host --lib -- --ignored --test-threads 1 local::system_tests` (4 passed). The runner is for the re-look of the host's tests in P08.
5. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, the build guard 1,536 MiB, the 800-line limit holds (the largest file touched is `contract.rs` at 464).

## Open observations (not done here)

- Everything from the P06b and P06d reports that was left open is still open (`bytes_text`, five private `O_NOFOLLOW` copies, the `external` line of `lico-util`, the 30 s `agy` process of the moved terminal test).
- The notice at the end of a turn is not pinned by any test (`cfg!(test)` turns it off).
- `lico-local` exposes `Keys` with one method; the keyring and `lico local-key` stay in the host because the keyring is also the accounts' module.

## Not done

P06f to P06g, P07, P08. `drift check` before publication (P06e is local, on `main`).
