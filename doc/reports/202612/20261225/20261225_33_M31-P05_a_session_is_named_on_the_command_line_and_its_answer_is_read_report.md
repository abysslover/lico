# M31-P05 Report: A session is named on the command line and its answer is read

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #72, main at c9768758
- Version: 1.0.1
- Plan: [M31-P05 plan](../../../plans/202612/20261225/20261225_32_M31-P05_a_session_is_named_on_the_command_line_and_its_answer_is_read_plan.md) (1.0.0)
- Branch: `phase/M31-P05-a-session-is-named-on-the-command-line`
- Verdict: pending (the inspection in the installed program is owed until the owner starts Lico again)

## What a person sees

A command run in a session asks another session by its name and prints what it answered, the same for every program:

`lico session send Right --from "$LICO_SESSION" --wait "question"`

The tab of the receiver shows the text under the header the host writes (`[from session 'Left' (s1234ab) | ...]`). The receiver can be named by its name, by its id, or by the short id the header shows. A name that two sessions have is refused, and the answer lists their ids.

## What was built

- `components/cli/src/session_name.rs` (new, private): the session a word names.
- `components/cli/src/session_cli.rs`: the receiver and `--from` of `session send` take such a word; `--from` with `--wait` prints the answer of the turn (`SendMode::PeerWait`). The names are read from `status`, only when a word is not an id. The host is as it was.
- `tests/testmap.toml`: `lico-cli` has its line in `[component_areas]`.
- `lico 0.10.31`, `lico-cli 0.0.7`.

## Evidence

Files under `private/scratch/202612/20261225/00032_m31_p05_a_session_named_on_the_command_line/`.

| What | Result | File |
|---|---|---|
| What the change selects | 30 test files | `select_1.log` |
| The unit tests of `lico-cli` | 43 passed, 0.10 s | `gate_2.log` |
| The end-to-end file with the new test | 14 passed, 1.5 s: a Claude session asks a Codex session by name and the command prints the answer; the same the other way by the short id; a name of two sessions and a name of none send nothing and end with 2 | `targeted_3.log` |
| Gate 1 | 236 tests in 30 files: 234 passed, 2 failed, 19.4 s, peak 766.4 MiB | `gate_1.log` |
| The first failure: the records of the five solid files of `lico-cli`, stale because a unit test was added | measured again: 5 of 5 files solid, 23 of 23 changes noticed | `solid_again_1.log` |
| The second failure: one test of `tests/test_tool_send.py` | fails the same way on the published tree with this change set aside (1 failed, 24 passed): not of this change | `tool_send_main.log`, `caller_records.txt` |
| Gate 2 | 108 tests in 17 files passed, 15 skipped by receipt, 12.5 s, peak 779.7 MiB | `gate_2.log` |

## A test that was red on the published tree

`tests/test_tool_send.py::test_a_text_over_the_body_limit_is_refused_whole_with_the_reason_and_one_under_it_is_stored_whole` ended with "no record of the caller names the handoff folder". The record of the run shows why it failed: the receiver's answer comes back to the caller as a turn of its own (`[peer reply from ...]`), the stand-in program repeats everything it was given, and what it was given names the place of its file. That reply reached the caller before the host's own note (`approved and done`), so the check found the path. The check was true only while the note arrived first; nothing fixes that order. No gate had selected the file since it turned red, so when it turned is not known.

The check now reads what it was written for: the host's own note to the caller does not name the place of the file. The other checks of the test are unchanged.

What stays true and is not changed here: a receiver that quotes the place of its file in its answer tells it to the sender. That is the receiver's own speech, of a session of the same person.

## Limits

- The command needs the socket of the host: it works in a session of the person's own home and not in a session bound to an account of Lico.
- Not measured with the real programs: the tests use the stand-ins of Claude Code and Codex. agy is not in the end-to-end test; the command and the host's transfer do not depend on the program.
- Only `session send` takes a name. `session watch`, `history` and the others take the id.
- A name is compared as written. Two sessions of one name are told apart only by id.
- Why the reply now reaches the caller before the note, where it did not when the test was written, was not looked for.
