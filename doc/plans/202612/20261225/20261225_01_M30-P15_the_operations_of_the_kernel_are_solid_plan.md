# M30-P15 Plan: The operations of the kernel are held by its own tests

- Status: done
- Version: 1.0.0
- Branch: `phase/M30-P15-the-operations-of-the-kernel-are-solid`
- Base: `main` (`a7efc05c`, `lico 0.10.13`)
- Target release: `0.10.14`
- Approved: the owner's standing word to go on and to publish without waiting ("계속 진행", "푸시 머지 승인 기다리지 않고 계속 진행."), for the next step that the report of M30-P14 named: `core.rs`, then `session.rs`.

## Problem

After M30-P14, 11 of the 17 source files of `lico-core` are solid (292 of 440 small changes noticed). The two files that are not are the two largest: `core.rs` (the operations: 11 of 91 noticed) and `session.rs` (11 of 79). A change inside either still runs the tests of the 51 modules of the host that name the kernel.

## Measured before the design (`survey_core_1.log` of M30-P14)

The 80 changes of `core.rs` that nobody noticed, by operation:

| Operation | Not noticed | What holds it today |
|---|---|---|
| the start of a synthetic agent (`start_session`) | 8 | the tests of the host through the socket (Python) |
| the place of a tab opened again (`open_tab`) | 2 | the tests of the host |
| what the status says of a session (`status_entry`, the seconds of a stall) | 11 | the tests of the host |
| the stop of the host (`host_stop`, `end_providers`) | 9 | one test of the component (the reply does not wait for a lock), the rest in the host |
| a driver's session (`start_driver`), deletion, return | 12 | the tests of the host |
| the views (`view_attach`, `drop_connection`) | 11 | the tests of the host |
| the counts of the host (`resources`) | 4 | the tests of the host |
| a page of lines (`events`) and the lines sent after a place (`replay`) | 23 | the tests of the host |

Unlike the files of M30-P14, nothing here is a rule with no test at all: every operation is tested, but from outside, by tests that start a host and talk to it through its socket. Those tests cannot be moved into the component (they are the tests of the host as a whole), so the rules get tests of their own in the component, written against the functions.

## Design

1. **Six test files beside `core.rs`** (`core/*_tests.rs`), each for a group of operations, on a state built by hand in a folder of the run (`core/test_support.rs`): no socket, no host process.
   - `views_tests.rs`: where a view stands when it is attached (what it missed, a gap, a stale generation), the limit of views of one connection, the views of a connection that closed, a page of lines from memory and from the record, a gap when the lines are no longer there, the lines sent after a place (from memory, from the record, to a reader that falls behind and to one that is full), the counts of the host.
   - `status_tests.rs`: what the status says of a plain session and of a session of a program; a working session that said nothing for long is stalled unless it waits for the person; a tab opened again is the last.
   - `life_tests.rs`: a driver's session that is alive, ended, refused; a deletion (the parts asked in order, the driver stopped, the reader told, nothing of another session touched, the worktree only when a part agreed); the return of a program and of a driver's session (a new generation, a failed return leaves the old one).
   - `agent_tests.rs`: a session is announced when its first lines are there; a line written to its agent is submitted and one that could not be written is not; an agent that ended is an exited session. The agent is a stand-in program written through the test kit (`lico_testkit::stand_in`, a dev-dependency).
   - `stop_tests.rs`: the stop ends the process it runs in, and the seconds of a stall are read once for a process, so each test runs itself again in a process of its own and judges what that process printed: the refusals (another build, a session, a sign-in, a stop under way), the stop that waits for the list of sessions and still ends their agents, the process that ends though a part never returns, the seconds the environment names.
2. **One rule gets a name.** A view with no connection expires ten minutes after it was made; the test of that was inside a closure of `view_attach` with the clock read in it. It becomes `view_stays(view, now)`, a private function of two values that a test can give.
3. **A place that no input can reach is taken away, with the reason** (as in M30-P14), if the measure shows one.
4. **Safety of the tests.** No test sets the process number of a session to anything but a process the test itself started; where the point is only that a session was asked to stop, the flag of its broker is looked at and no signal is sent. A changed source is built and run in the cage only.
5. **Not in this phase**: `session.rs` (68 not noticed; the next phase), `lico-creds`.

## Steps

- S1 `view_stays`; the shared helpers; the tests of the views, the pages and the replay.
- S2 the tests of the status, the deletion, the return and the drivers.
- S3 the tests of the agent (stand-in) and of the stop (a process of its own).
- S4 the caged measure of `core.rs`; what stays is read one by one: a test, or the place taken away.
- S5 the records of the kernel measured again (`solid again`); the pinned count.
- S6 versions (`lico-core` and `lico` by one patch), documents, gate, commit, publication.

## Acceptance

| Criterion | Checked by |
|---|---|
| `core.rs` is solid in the caged measure | `measure_core_*.log`, `tests/solid.toml` |
| Every record of the tree is of the tree as it is | the guard in `tests/test_tab_press_rule.py`, `solid verify --since main` at publication |
| The tests of the component stay inside its budget (30 s, 256 MiB) | the gate log, `cargo xtask check` |
| No ratchet raised, no file over 800 lines, the gate inside its limits | `tests/test_selection.py`, `tests/test_size_ratchet.py`, the gate log |
| A change inside `core.rs` selects the tests of the kernel only | `selection_after_*.log` |

## Personal data and security

No endpoint and no stored user data change. The tests write under the temporary folder of the run only, start only programs they wrote there or `sleep`, and send a signal only to a process they started. The changed sources of the measure run in the cage.

## Manual inspection

Nothing a person sees changes: no window, no word of the host. The numbers of the measure are the thing to look at (`measure_core_*.log` and the table of the report).
