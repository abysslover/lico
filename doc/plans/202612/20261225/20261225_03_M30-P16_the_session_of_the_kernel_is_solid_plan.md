# M30-P16 Plan: The session of the kernel is held by its own tests

- Status: done
- Version: 1.0.0
- Branch: `phase/M30-P16-the-session-of-the-kernel-is-solid`
- Base: `main` (`894ae7a6`, `lico 0.10.14`)
- Target release: `0.10.15`
- Approved: the owner's standing word to go on and to publish without waiting ("계속 진행", "푸시 머지 승인 기다리지 않고 계속 진행."), for the next step that the report of M30-P15 named: `session.rs`.

## Problem

After M30-P15, 12 of the 17 source files of `lico-core` are solid (393 of 440 small changes noticed). One file with changes to try is not: `session.rs` (the session and the queue of a connection), 32 of 79. A change inside it still runs the tests of the 51 modules of the host that name the kernel.

## Measured before the design (`again_1.log` of M30-P15)

The 47 changes of `session.rs` that nobody in the component notices, by rule:

| Rule | Not noticed |
|---|---|
| the queue of a connection (`Sub`): a reader waits for a line; a connection that never reads is cut off; a line that does not fit drops the reader once with one word; the bytes that wait | 9 |
| what a new session is and what counts as a conversation (`has_conversation`) | 6 |
| a turn that opens and closes (`set_busy`); what a state that changes forgets (`set_state`) | 3 |
| what a restart restores (`recovered`): no process, text, the provider, the time of the state, the newest lines, the title of the first thing asked | 8 |
| a line for a deleted session; a record that failed (`append_at`) | 4 |
| the look of a session (`snapshot`) | 1 |
| who said a line and what names the conversation (`record_input`, `record_flushed_peer`) | 8 |
| how far a text was forwarded (`count_hops`) | 4 |
| the states of an input (`advance_input`); the bound of the questions that wait (`add_approval`) | 4 |

Unlike `core.rs`, these are rules of values: no process is needed for any of them.

## Design

1. **Two test files beside `session.rs`**: `session_queue_tests.rs` (the queue, with a reader on a thread of its own that is waited for a bounded time) and `session_rules_tests.rs` (the rest, each test on sessions of its own in a folder of the run).
2. **A record that fails** is made by a folder that is not there: the first line of a session cannot make its file.
3. **A place that no input can reach is taken away, with the reason**, if the measure shows one.
4. **Not in this phase**: `lico-creds` and the other components.

## Steps

- S1 the tests of the queue.
- S2 the tests of the rules of a session.
- S3 the caged measure of `session.rs`; what stays is read one by one.
- S4 the records of the kernel measured again; the pinned count.
- S5 versions (`lico-core` and `lico` by one patch), documents, gate, commit, publication.

## Acceptance

| Criterion | Checked by |
|---|---|
| `session.rs` is solid in the caged measure | `measure_session_*.log`, `tests/solid.toml` |
| Every record of the tree is of the tree as it is | the guard in `tests/test_tab_press_rule.py`, `solid verify --since main` at publication |
| The tests of the component stay inside its budget (30 s, 256 MiB) | the gate log, `cargo xtask check` |
| No ratchet raised, no file over 800 lines, the gate inside its limits | `tests/test_selection.py`, `tests/test_size_ratchet.py`, the gate log |
| A change inside `session.rs` selects the tests of the kernel only | `selection_after_*.log` |

## Personal data and security

No endpoint and no stored user data change. The tests write under the temporary folder of the run only and start no program but the test program itself. The changed sources of the measure run in the cage.

## Manual inspection

Nothing a person sees changes: no window, no word of the host. The numbers of the measure are the thing to look at.
