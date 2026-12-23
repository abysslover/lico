# M30-P07 Report: A read with a time limit goes on after an interruption, and the test of the record that fails now and then

- Status: done
- Version: 1.0.0
- Plan: [20261223_14_M30-P07_interrupted_reads_plan.md](../../../plans/202612/20261223/20261223_14_M30-P07_interrupted_reads_plan.md) (1.0.2)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P07-interrupted-reads`
- Base: `main` (`3d5a71d`, `lico 0.10.6`). The work and its measures were done on `bb0c44f` (`lico 0.10.5`); M30-P08 was published first (below), and this phase was put on top of it
- Program version: `0.10.7`
- Approved: the owner's word of 2026-12-23 (go on as recommended, improve what was not done and the limits, then go to the next step)

## What this phase takes away

Two open points of M30, written down at its close:

1. "Some 30 other timed reads of the tree were not looked at": they were read, the ones that took an interruption for the end of a connection are repaired, and a rule of the guard tests keeps a new one from being written.
2. "What interrupts a timed read on this machine was not identified": **it is identified now**, and it is not rare in a program like the host (below).

One point stays open and is said so: the single test of the record that failed twice was not made to fail again, and its cause is not found.

## What interrupts a read (found in this phase)

M30-P02 saw reads of the test program end as "interrupted" in 5 to 6 runs of 100 and could not say why: no code installs a signal handler, and nobody stops the test program.

**The cause is the end of a child process.** The kernel throws the signal of a child's end away at once when nothing handles it, with one exception: when the thread that is the child's parent has the signal blocked at that moment, it is queued for the process and **another thread is woken for it**. A read of a socket with a time limit in that thread ends with "interrupted", although no handler ever runs. The C library blocks every signal in a thread while it starts a child or makes a thread, so a program that starts programs and threads (the test program with its stand-in for `ssh`; the host with its sessions) meets this in the ordinary course of its work, with no sleep of the computer and no Ctrl+Z.

| Shown by | Result |
|---|---|
| A small program of its own (`sigchld_blocked.py`, `sigchld_blocked_2.log`): one thread reads a quiet socket with a limit of 1 s, another starts a child that ends at once; no handler | parent thread with the signal open: **0 of 20** reads interrupted (all ended at their limit). Parent thread with the signal blocked: **20 of 20** interrupted, 0.20 s after the start, at the end of the child |
| The test program of M30-P02 (the build before the repair), run as a child of a watcher that asks the system for every stop and continuation (`watch_stops.py`, `watch_stops_1.log`) | 150 runs: **5 with interrupted reads** (the two tests of the model server failed in each), and **in none of them was the test program stopped or continued** |
| The same program started with that signal blocked in every thread (`watch_stops_2_sigchld_blocked.log`) | 200 runs: **none with an interrupted read**, all 43 tests passed in each (5 of 150 against 0 of 200: by chance alone about 1 in 70) |

So the repair of this phase is for a thing that happens in ordinary use of a host that starts and ends programs, and the tests that stop and continue the process are one way of several to get the same answer from the system.

## What changed

| Step | What | Where |
|---|---|---|
| S1 | The guard of the browser tab: five reads (the head and the body of a request, the head and the body of its answer, both directions of a tunnel) are read again after an interruption, with the time that is left of their limit. Before: a request dropped, `502` for an answer that was coming, an answer cut, a tunnel ended | `components/proxy/src/lib.rs` (`lico-proxy` `0.4.3`) |
| S1 | The reader of the HTTP door of the host: the head, the body, and what a refused client still sends. Before: `400 bad_request` for a request that was whole | `src/host/hostd/src/http.rs` |
| S1 | The first words with the keyring of the desktop. Before: "no bus", which reads as a desktop without a keyring | `components/creds/src/dbus.rs` (`lico-creds` `0.0.2`) |
| S1 | The stand-in model server of the tests (three reads) and the fixture of one probe | `components/llm-fake/src/server.rs` (`lico-llm-fake` `0.1.1`), `src/host/hostd/src/browser/real_probe.rs` |
| S1 | The read of the host's own socket has no time limit today, so the system goes on with it by itself; it names the interruption all the same, and the rule holds it to that | `src/host/hostd/src/ipc.rs` |
| S2 | The rule: in every Rust source of the program that names a TCP or Unix stream, each `.read(...)` is the subject of a `match` that names the interruption. It reads 489 files and finds 19 such reads, all named. It lives in the guard file that held the rule of the tab press, which keeps its name (below) | `tests/test_tab_press_rule.py` |
| S6 | A test of the clipboard picture failed once in the second gate with "Text file busy": the tests of `lico-screen-tools` wrote their stand-in programs themselves and started them at once. They are written through a child now (the repair M30-P02 made for the stand-in of `ssh`), and the loop that tried a refused start again, up to 20 times with a wait of 25 ms, is taken away | `components/screen-tools/src/test_support.rs`, `screentools/tests.rs`, `helper/tests.rs` |

Read and left as they are, because they read again by themselves: the web socket component, the client of the model server, the wire of the host socket, the model server over ssh (repaired in M30-P02), and every reader that uses `read_exact`, `read_line`, `read_to_end` or `lines` of the standard library. Reads without a time limit and reads of pipes are taken up again by the system. `accept` and `write_all` go on by themselves in the standard library.

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00016_m30_p07_interrupted_reads/`).

### The real measure (`measure_p07.py`)

A host of its own (private socket, state folder and home), its HTTP door on a port of its own. One request, `POST /v1` with `{"op":"status"}`, sent in four parts with 0.25 s between them. "Stopped and continued": the host process is stopped and let go on every 70 ms for the whole request.

| Program | Left alone | Stopped and continued |
|---|---|---|
| `lico 0.10.5` as published (build `222f9f924266c616`; `measure_p07_old_1.log`) | `200` five times of five | **`400 bad_request` five times of five** (9 stops each; the host closed the connection before the request was whole) |
| This phase (build `69d9db77a4432991`, on `lico 0.10.5`; `measure_p07_new_1.log`) | `200` five times of five | **`200` five times of five** (13 stops each) |
| This phase as it is published (`lico 0.10.7`, build `7d02d43b702667f3`, on top of M30-P08; `measure_p07_new_2_on_0_10_7.log`) | `200` five times of five | **`200` five times of five** (13 stops each) |

### Tests and red runs

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `cargo test -p lico-proxy --test interrupted_read` (`proxy_1.log`): a POST with its body in four parts, its answer in three, then a tunnel, the process stopped and continued every 70 ms | 1 test (new) | passed | 3.5 s |
| `cargo test -p lico-llm-fake --test interrupted_read`, `-p lico-creds --lib dbus`, `-p lico-host --lib http::tests` (`units_1.log`) | 1 + 1 + 2 tests (new) | passed | 1.9 s, under 1 s, under 1 s |
| Fourteen red runs (`red_runs.py`, `red_runs_1.out`, `red_1` to `red_14`): each of the five arms of the guard, the three of the HTTP door, the answer of the bus, the three of the stand-in server taken away; the arm of the host socket taken away and a read written outside a `match` for the rule | the test of that read, or the rule | **all fourteen failed as they must** (among them `502 Bad Gateway`, an answer cut after its first part, an ended tunnel, `NoBus`); the source was put back | |
| The guard tests (`selection_2.log`): the rule, the selection of tests, the size limits, the hidden characters | 66 tests | passed | 22.0 s |
| The receipts (`receipts_1.log`, `receipts_2.log`) | `cargo xtask stale`, `verify`, `cargo check --workspace --all-targets` | 10 components recorded again (8, then 4 after the wording of two specifications), none stale, every receipt matches, no warning. On top of M30-P08: 2 recorded again (`receipts_3_on_p08.log`), then `lico-screen-tools` after S6 (`receipts_4_screen_tools.log`) | |
| The whole suite on this tree (`gate_2_on_p08.log`, run `20261223-115928`; the rename of the guard file selected everything, with no receipt honoured) | 1,014 tests in 209 files, the unit tests of the host, the tools' tests, the tests of every component | **1,014 passed**; of the components one failed: `lico-screen-tools`, 1 of 49 tests, "Text file busy" (repaired, S6) | 295.9 s on a machine busy with other work (load 25 to 34; the limit of 180 s is judged for a plain run of the suite, which a run of the changed files is not), peak 1,150.5 MiB of 1,536 MiB |
| The gate of the changed files after the rename was taken back and S6 (`gate_3_no_rename.log`, `python -m lico_measure.suite run --changed --receipts`) | 16 tests in 4 guard files, the unit tests of the host that the change selects, the tools' tests, `cargo xtask verify`; 193 files and 5 components skipped by the receipts of the run above and of `receipts_4_screen_tools.log` | passed, exit 0 | 21.0 s, peak 448.4 MiB |
| The stand-in programs of `lico-screen-tools` (`busy_build.sh`, `busy_loop.sh`): the unit tests of the component built twice, with the writer as it was and with the writer through a child, each run 120 times side by side (load 20) | 120 + 120 runs of 49 tests | as it was: **1 run of 120 failed, with "Text file busy"** (`busy_loop_old_1.log`); through a child: **0 of 120** (`busy_loop_new_1.log`). One against none proves nothing by its count; the repair holds by how it is made: the test process never has the file open for writing | |

### The test of the record that failed twice

`a_computer_that_does_not_answer_has_no_python_or_goes_silent_is_said_so_within_the_time_given`: its first write, the only write of the tests with a time limit of 1 s, was answered "unreachable" in run 83 of 120 and in run 50 of 120 during M30-P02.

| Looked for with | Result |
|---|---|
| A build of the tests that writes the time of every step of a write on both ends (`probe.patch`, `probe_loop.sh`, `probe_loop_1.log`), all 43 tests of the component, while builds, red runs, two builds of the gate and a write of 4 GiB ran beside it | **400 runs, none failed** |
| The earlier runs of M30-P02 with the time of the first write | 150 runs: 2 to 53 ms, median 3 ms, none failed; 60 more on a quiet and on a busy disk: at most 12 ms |
| How long a small write with its sync takes in the temporary folder of the tests (`fsync_tail.py`): during a build of the gate, and during a write of 4 GiB at 1.4 GB/s to the same disk | 5,734 syncs, median 2.4 ms, at most **9.3 ms**; 3,425 syncs, median 2.4 ms, at most **12.3 ms** |
| How long the processes of the session stood still in any one second of those runs, waiting for memory, the disk or a processor (`psi_watch.sh`, `psi_watch_1.log`) | 1,038 s watched: at most 0.75 ms for memory, 41.5 ms for the disk, 274 ms for a processor |
| What the machine wrote down at the times of the two failures (the journal of 02:50 to 03:45) | ordinary lines only: no kill for memory, no stall |
| The end of a child (the cause found above) | does not reach this write: it waits on a channel and reads a pipe, and the system takes such reads up again |

**Not found.** A sync that takes a second is ruled out by measure (the largest seen is 80 times shorter). A process that stood still for a second was not seen. The time limit of the test was **not** raised: with no cause known, a longer limit would only hide it. The failure message of the test says how long the write waited (since M30-P02), so the next failure tells an answer that came late (1.0 s) from a far end that ended (less).

## Mistakes of this phase, said as they are

- **The rule was first a guard file of its own.** A new file that always runs raises the count of tests of every source file by one, and the ratchets of the test selection refused it (`selection_1.log`). The ratchets were not raised: the rule moved into the guard file of the tab press.
- **Then that file was renamed for what it holds, and the rename was taken back.** A test file that leaves the tree selects the whole suite with no receipt honoured, in the gate and again in the hook of the commit. The second gate (`gate_2_on_p08.log`) ran 1,014 tests in 209 files and the tests of every component in 295.9 s on a busy machine, where the hook allows 300 s. A name is not worth that run: the file is `tests/test_tab_press_rule.py` as before, and its first lines say why.
- **The first measure of the repair ran the old program.** The build of the gate had failed on the lock file (the version of a component had changed, and the build is `--locked`), so the measure started the build of M30-P06 and showed `400` five times. The version line of the program showed it; the log is kept under the name `measure_p07_gate_build_of_p06_not_the_repair.log`, the lock file was written again and the measure repeated.
- **The first trial of the cause said "no".** The reading thread of the trial had inherited the blocked signal from the thread that made it, so no thread could be woken at all (`sigchld_blocked_1.log`, 0 of 20 in both cases). With the reading thread open to the signal the two cases differ as the table says.
- **The first gate of this phase was red in four ways** (`gate_1.log`: 1,014 tests in 209 files, 2 failed and the tests of the tools failed, 285.2 s, exit 1). It ran the whole suite, because the phase renames a test file.
  1. The tests of the tools failed in 5 of 29: the rules of the module graph, which no phase since M30-P02 had run. That was not of this phase; it became M30-P08, which was published first.
  2. The test of the license notices counted 110 crates that are not listed. **My mistake**: I had written the lock file again with `cargo metadata`, and that command unpacked the sources of the crates of other platforms into the local registry, where the test counts them. The 110 folders were removed (their list is `unpacked_today_1.log`), the test counts none, and the lock file is edited by hand from now on.
  3. `tests/test_agy_resume.py` failed once: **a race of the test itself**. It waited for the third start line of the stand-in program and then asked at once for the third request of a resume, which comes a moment later. It waits for both now; the two tests with the same form were read and are sound.
  4. The whole suite took 285.2 s on a machine where other programs held 14 to 17 processors' worth of load. The limit of 180 s is judged for a plain run of the whole suite, not for a run of the changed files that selects everything, so no guard was broken and no limit was touched; I had first read it as broken. The second whole run is in the table above (295.9 s).
- The plan is in the same commit as the code, as in the phases before: the hook that guards a commit refuses one while other changes of `src/` or `tests/` are in the tree.

## Limits

- **The rule is a rule of text.** It finds `.read(...)` in a source that names a TCP or Unix stream. A read through a type that hides the stream in another file, or a read of the C library called directly, is not seen by it. The reads that exist were read by hand for this phase.
- **The reader of the HTTP door and the words with the keyring are tested with a stand-in reader** that says "interrupted" between its parts, and the HTTP door by the real measure besides. The keyring was not measured with a real bus that is stopped and continued.
- **The cause was shown in the test program and in a program of its own, not provoked in the host itself**: the moment (a child ends while its parent thread starts another) cannot be chosen from outside. The kernel rule is the same for every program.
- **Other tests still write a stand-in program themselves.** The form that failed in `lico-screen-tools` (a test writes a script, makes it executable and starts it) was read for in the tree: 17 more test files set an executable mode on a file themselves; not all of them start what they wrote, and none was changed here. One of them (the host's own tests of the screen tools) holds the same loop that tries a refused start again. They are M30-P11 (below), with a rule so that the form cannot come back.
- **The rare failure of the test of the record stays open** (above). One more case of the same answer was seen in M30-P08: one unit test of the host (`a_look_says_that_a_record_is_no_longer_there_...`) got "unreachable" from the first write of a record once, in a run of 221 tests while the load of the machine was 39; six runs of the nine tests of that kind after it all passed. It is written down as a data point, not as a cause.
- Not tried on the owner's desktop: his running host and window change when he restarts them himself.

## Open

- M30-P08 (the owner's mid-check of the modular structure) was done and published before this phase, as `0.10.6`: [report](20261223_17_M30-P08_one_way_host_report.md). The measures of the check that were taken in this phase's scratch folder are named there (`modular_check_1.log`, `fanout_at_*.log`, `host_edges_*.log`).
- M30-P09: the word search on the other computer, what it does not read today.
- M30-P10: what a person is told before a chat that another computer also opened is deleted.
- M30-P11, new: every stand-in program of a test is written through a child, and a rule of the guard tests refuses a test that writes one itself.
