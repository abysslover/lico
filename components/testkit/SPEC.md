# lico-testkit 0.0.1 - specification

Written in M30-P11 (the plan is `doc/plans/202612/20261223/20261223_22_M30-P11_stand_ins_written_through_a_child_plan.md`). It is a component for tests only: every use of it is a `[dev-dependencies]` line, and no production build holds it.

## Purpose

Write the programs a test runs, through a child process. A test of Lico often stands in for a program (`ssh`, `curl`, `agy`, the engine of the browser tab) with a small script of its own, or runs a copy of a program. The tests of one test binary run in threads, and many of them start programs. A file the test process writes itself is open for writing, for a moment, also in whatever another thread has just forked and not yet replaced by its program, and the system refuses to run a file that is open for writing anywhere: "Text file busy". The test then fails with something that looks like the fault it was written to find (a computer that does not answer, a tool that is missing).

A file that only a child process ever had open for writing cannot be caught that way: the child holds no descriptor a thread of the test process could pass on, and it has ended before the function returns.

It owns no state, no policy and no knowledge of what the program is.

## API

| Name | Meaning |
|---|---|
| `stand_in(path: &Path, text: &str)` | writes `text` as the file `path` with the mode `0700`, whatever the umask of the process is, over whatever was there |
| `copied(from: &Path, to: &Path)` | copies the bytes of `from` to `to` and gives `to` the mode of `from`, as `std::fs::copy` does, over whatever was there |

The public names are exactly these.

## Invariants

- **I1** After `stand_in(path, text)` the file holds the bytes of `text` exactly (no line added, none changed), its mode is `0700`, and it can be run at once, also while other threads of the process start programs.
- **I2** After `copied(from, to)` the file `to` holds the bytes of `from` and has its mode; `from` is not changed; a copy of a program can be run at once, also while other threads of the process start programs.
- **I3** Neither function ever opens the file for writing in the calling process: the write is done by `sh` with `cat`, and the function returns only after that child has ended.
- **I4** A path is an argument of the child, never a part of its script: a name with a space is taken as it is, and so is a text with quotes, a `$` or a backtick.

## Errors

None cross the boundary: a test helper panics, with the path in its message, when the file cannot be written (the folder is missing, the place is not writable, the source of a copy is not there) or when `sh` cannot be started.

## Dependencies

The standard library only (`depends = []`). `external = ["sh"]`: the helpers run `sh`, `cat` and `chmod`, which every machine that runs the tests has.

## Tests

2 unit tests (`src/tests.rs`): 150 stand-ins and their copies are each run at once while 8 other threads start programs, and none is refused; a stand-in is closed to others under an open umask and writes over a file that was there.

3 contract tests (`tests/contract.rs`): the text is written byte for byte with the mode `0700` and the stand-in runs with its arguments; a copy has the bytes and the mode of its source (a file of data with `0640`, a program with `0700`) and writes over what was there; what cannot be written or copied panics.

## Measured

On 2026-12-23, with 8 other threads starting programs and 2,000 programs written and run at once in each of three runs (`busy_measure.rs` of the phase): written by the process itself, 240, 232 and 247 of 2,000 were refused with "Text file busy" (0.57 ms a program); written through a child, 0, 0 and 0 of 2,000 (2.54 to 2.56 ms a program). The helper costs about 2 ms a program; a test binary writes a few tens of them.

## The rule

`tests/stage/tests/all/tree/forms.rs` refuses, in the test code of every Rust source, the forms that write or copy a program in the process itself; its story names what the text of a source cannot show.
