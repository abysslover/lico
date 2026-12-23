# M30-P07 Plan: A read with a time limit goes on after an interruption, and the test of the record that fails now and then

- Status: done (2026-12-23, `0.10.7`; [report](../../../reports/202612/20261223/20261223_15_M30-P07_interrupted_reads_report.md))
- Version: 1.0.2
- Branch: `phase/M30-P07-interrupted-reads`
- Base: `main` (`3d5a71d`, `lico 0.10.6`; the work was done on `bb0c44f`, `lico 0.10.5`, and put on top of M30-P08 when that phase was published first)
- Target release: `0.10.7`
- Approved: the owner's word of 2026-12-23, after the close of M30: go on as recommended, improve what was not done and the limits, then go to the next step

## Problem

Two things that M30 left open, both found while its tests were made steady.

1. **A read that an interruption cuts short.** A program that is stopped and then goes on (the computer sleeps and wakes, a person presses Ctrl+Z and `fg`, a debugger attaches) gets, from a read of a socket that has a time limit, the answer "interrupted" in place of bytes. Nothing was said of the other end by it: the connection is as it was. M30-P02 found one such read (the question to the model server over ssh) and repaired it. The same form is in other places of the program, and each of them read the interruption as the end of the connection or as an error:
   - the guard of the browser tab (`lico-proxy`): a page that was loading is cut, an answer ends early, a tunnel is closed;
   - the reader of the HTTP door of the host: a request that was whole is answered `400 bad_request`;
   - the first words with the keyring of the desktop (`lico-creds`): "no keyring", although there is one;
   - the stand-in model server of the tests (`lico-llm-fake`) and one fixture of a probe.
2. **The test of the record that failed twice.** `a_computer_that_does_not_answer_has_no_python_or_goes_silent_is_said_so_within_the_time_given` failed twice in some 300 runs of all the tests of the record component: its first write, the only one with a time limit of one second, was answered "unreachable". The failure message has said since M30-P02 how long the write waited, so that a late answer can be told from a far end that ended; it has not failed since.

## What is built

1. **Every read of a socket says what an interruption is.** In each of the places above an interrupted read is read again, with the time that is left of its limit; a limit that has passed is still the limit. No new time is given to anybody: the loops count the time from their start.
2. **A rule that keeps it so.** A source rule in the guard tests: in a Rust source of the program that names a TCP or Unix stream, every `.read(...)` is the subject of a `match` that names the interruption. A new read of a socket that forgets it fails the guard, with the file and the line.
3. **Tests that stop and continue the process for real.** For the guard of the browser tab and the stand-in model server: a helper stops the test process and lets it go on every 70 ms while a request, its answer and a tunnel are carried in slow parts. For the reader of the HTTP door and the words with the keyring: a reader that is interrupted between its parts, and one that ends early (which must still be refused).
4. **A real measure of the HTTP door.** A host of its own, a request sent in four parts with waits between them, the host stopped and continued the whole time: the published program and the repaired one, side by side.
5. **The test of the record.** The failure is looked for with a build of the tests that writes the time of every step of a write on both ends, run some hundreds of times, beside measures of what the machine does at such a moment (how long a small write with its sync takes while a build or a large write runs, how long the processes wait for memory, the disk or a processor). If the cause is found it is repaired where it is. If it is not found, that is said as it is, with what was ruled out and the numbers; the time limit of the test is not raised to make it quiet.

6. **What interrupts** (added while the work ran, 1.0.1). M30-P02 wrote that it could not say what interrupts the reads of the test program. The question is asked again with two tools: a watcher that asks the system for every stop and continuation of the test program, and a small program of its own that tries one suspect at a time.

## Personal data and security

- No request, answer or stored datum changes its form. The guard of the browser tab refuses what it refused: the checks on the name and the address are made before the bytes are carried, and are not touched.
- A read that is taken up again reads from the same connection; nothing is connected again and nothing is sent twice.
- The time limits are the ones that were there: an end that sends nothing still ends at its limit.

## Out of scope

- Reads that the system takes up again by itself (a read without a time limit, pipes) and the readers of the standard library that already read again (`read_exact`, `read_line`, `read_to_end`): the web socket component, the client of the model server, the wire of the host socket. They were read and are named in the report.
- Writes: `write_all` writes again after an interruption.

## Checked by

| Criterion | Checked by |
|---|---|
| The guard of the browser tab carries a request with a body, its answer and a tunnel whole while it is stopped and continued | `components/proxy/tests/interrupted_read.rs` |
| The stand-in model server reads a slow question whole and keeps a held connection while it is stopped and continued | `components/llm-fake/tests/interrupted_read.rs` |
| The reader of the HTTP door reads a request across interrupted reads; one that ends early is still refused; what a refused client still sends is read past and the reading ends | the tests in `src/host/hostd/src/http.rs` |
| The first words with the keyring are read across interrupted reads; a bus that ends or never ends its line is still "no bus" | the test in `components/creds/src/dbus.rs` |
| Every read of a socket in the program names the interruption | `tests/test_tab_press_rule.py` (the guard file of the rules of source text; it keeps the name of its first rule) |
| The real host: a slow request while the host is stopped and continued is answered `200`, where the published program answers `400` | `measure_p07.py` in the scratch folder |
| Red runs: each repair taken away fails its test, and the rule finds a read that forgets | kept in the scratch folder |
| What interrupts a read in the test program is said with a measure, or said to be unknown | `watch_stops.py`, `sigchld_blocked.py` in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

Nothing to look at in the window: the change is in what the program does when it is stopped and goes on. What the owner can read is the table of the real measure in the report (the same request, the published program and this one).

## Progress

- [x] S1 the reads of the guard of the browser tab, the HTTP door, the keyring, the stand-in server, and their tests
- [x] S2 the rule of the guard tests
- [x] S3 red runs and the real measure
- [x] S4 the test of the record: 400 probe runs, none failed, the cause not found and said so; what interrupts a read: found
- [x] S5 the changelog, the milestone note, `PLAN.md`, version `0.10.7`, gate, report
- [x] S6 (added by the gate) the stand-in programs of the tests of `lico-screen-tools` are written through a child; the rename of the guard file is taken back
