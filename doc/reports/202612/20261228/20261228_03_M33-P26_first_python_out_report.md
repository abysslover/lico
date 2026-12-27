# M33-P26 Report: The First Part of the Python Is Out

- Status: done (2026-12-28)
- Published: 2026-12-28, pull request #126, main at 24b2eb5c
- Version: 1.0.1
- Branch: `phase/M33-P26-python-first-batch`
- Release: none (tests and tools only; the program stays `lico 0.10.99`)
- Plan: [From Python to Rust](../../../plans/202612/20261228/20261228_02_M33-P26_from_python_to_rust_plan.md)

## Asked for

The owner on 2026-12-28: the folder `src` shows where the Python is; go on in the direction of a repository that is wholly Rust.

## What went

- 25 files of `src`: the reference host in Python and the scripts of measurements that were made once. Their results stand in the reports; the scripts stay in the history (last in `a8e218b9`).
- 7 files of `tests` that tested only those scripts, and four tests in other files that did the same.
- The parts of the shared test rigs that only they used.

| Python | Before | Now |
|---|---|---|
| `src` | 838,584 bytes, 68 files | 568,439 bytes, 43 files |
| `tests` | 2,833,090 bytes, 230 files | 2,792,578 bytes, 223 files |
| the repository | 3,687,087 bytes | 3,376,430 bytes |

## What became Rust

One of the scripts was not only an old measurement: it sent hostile requests to the local HTTP door and the local socket, and no daily test did that. `src/host/hostd/src/hostile_tests.rs` does it on every run now, in about two seconds:

1. a request on the local socket that is not allowed is refused with its code and changes nothing;
2. a request without an end is cut off at the largest size;
3. a peer that asks and never reads is cut off, and its answers are not kept;
4. fifteen HTTP requests that are not allowed (key, host, origin, path, method, size) get their codes, and no answer repeats the key;
5. a burst is slowed down, for one that guesses and for the holder of the key;
6. a request that trickles in ends at one deadline, and more idle connections than the limit are told so.

Six faults were put into the guards, one after another: each was caught. The first form of test 3 did not see its fault, because another limit cut the peer off later; it is stricter now.

One Python test was added to `tests/test_protocol_conformance.py`: more connections and more sessions than the host takes are told that it is busy, and the others are served.

## Limits

- One check is gone without a follower: the arithmetic of a five per cent limit of the frame cost. It tested the tool that computed it; the daily run never measured that limit.
- Five comments still name `lico_measure move-measure` and `place-measure`. They say how something was measured then, and the scripts are in the history.
- Most of the Python is left: the tests are about five sixths of it. The next step is a kit in Rust for tests with the real program.

## Checks

- The whole suite with the release build: 1,099 tests in 209 files, all passed, 117 s, nothing skipped by a receipt. (Before: 1,152 in 216 files; the difference is the tests of the scripts that went, less the new ones.)
- The six hostile tests: 6 passed; with six faults put in, each was caught; the sources were put back and compared.
- The architecture guards (10), the selection tests (74), the records of the slow-to-run files (77), the component receipts: all good.
- On the way: the licence test failed because crates for Windows, unpacked by the trial build of 2026-12-27, lay in the shared crate folder. They were moved out, and the trial has a folder of its own.
