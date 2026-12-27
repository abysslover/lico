# M33-P22 Plan: A Session By Its Short Id

- Status: done
- Version: 1.1.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P22-a-session-by-its-short-id`
- Approved: the owner's words of 2026-12-27: find out whether the tool errors of the last days ("there is no session with that id") are a fault of Lico or of the program that called, and see to it that they do not come again; and why a Bot asks for an approval in every situation, for the same tool again and again
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The records of the owner's sessions are read for errors of Lico's tools, and each kind is traced to its cause | the report |
| S02 | `send` and `history` take a session as a header shows it: `s1234567`, `NAME (s1234567)`, `@NAME (s1234567)` | `components/calls/src/mention.rs`, `components/calls/src/calls/tests.rs` |
| S03 | More than one session is meant: the answer says so, and nothing is sent | the same |
| S04 | The refusals say what to do next | `components/host-guard/src/call_limits_tests.rs` |
| S05 | What the real agy asks for is measured with a stand-in model | the report |
| S06 | A request for a tool of Lico, or for a command that only reads the folder, is answered by the host in the mode that asks | `src/host/hostd/src/agy/tests.rs`, `components/agy/src/reads.rs` |

## Decisions

- A name goes before a part of an id, and a whole id before both, as on the command line.
- Fewer than seven signs name nothing without `@`: a header never shows fewer.
- Of several sessions that begin alike the one that runs is taken, when it is the only one. Else none is chosen for the caller: a text to the wrong session cannot be taken back.

- The list of commands names what is known to read, not what is known to write. A program, an option, a sign of the shell or a path that is not on it is asked: a redirection, a substitution, `sort -o`, `find -exec`, `git diff --output`, a path outside the folder.
- The tools of Lico are named one by one. A tool of another server is asked.
- A Bot still only reads: everything that may write is put to the person, as before.

## Personal data & security

Nothing new is kept or sent. What a session may do to another one is asked after the session is found, as before.
