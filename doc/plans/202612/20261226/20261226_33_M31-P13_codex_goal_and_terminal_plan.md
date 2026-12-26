# M31-P13 Plan: The Goal of Codex, and a Conversation That a Terminal Has

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P13-codex-goal-and-terminal`
- Approved: the owner's words of 2026-12-26: a serious problem, repair it
- Updated: 2026-12-26

## Why

The owner ran Codex in a terminal because `/goal` and `/persistence` did nothing in a Codex session of Lico: the words went to the model as text, and a goal that had stopped at the usage limit stayed stopped although usage was left. The same conversation was then open twice, and the tab of Lico answered with an error of the program and a read-only box that did not say what to do.

## Measured first (Codex 0.180.0, a stand-in model, a home of its own)

- `/goal` and `/persistent` are commands of the terminal program alone. The `app-server` has requests for both: `thread/goal/get|set|clear` and `thread/settings/update`.
- A goal that stopped at the usage limit is lifted only by a request of the person that sets it active. No program looks by itself whether usage is back.
- The first turn of an active goal after a resume begins before the permissions of the session are set, and is read-only.
- Codex in a terminal asks for the mouse and for no arrow keys in place of the wheel (`?1003h`, `?1006h`, `?1007l`). Lico sent the arrow keys all the same, and Codex takes them as a walk through the earlier inputs.
- Codex keeps a conversation for 60 seconds after its terminal was closed. A second program that wants it is refused.

- A long conversation stood 0.9 to 1.3 seconds after a switch and moved in steps: 17 pages were asked for at each visit.
- Text and Enter in one write are not sent by Codex or Claude Code (0 of 5 each). With a pause of 20 to 300 ms Codex still does not send (0 of 5): it takes fast letters and the Enter after them for a paste. Text between the brackets of a paste, then Enter, is sent by both (5 of 5), also three lines and 3000 letters.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-offered`: the goal as a shape, the words of the person, the commands that are offered | `components/offered/src/goal.rs` |
| S02 | The host carries `/goal` and `/persistent` out; `Stop` pauses the goal first; a goal is set to work after a resume only when the permissions stand, and not when the conversation is over the person's limit | `tests/test_codex_adapter.py`, the real program with a stand-in model |
| S03 | The status carries the goal; the goal goes over to a new build of the host | `tests/test_codex_adapter.py`, `session/handed.rs` |
| S04 | The window: the line, the button `Continue the goal`, drawn again when only the goal or the holder changes | `goal_tests.rs`, `tests/test_model_effort_window.py` |
| S05 | A conversation that a terminal has: opened with no program of its own, plain words, a second line in the read-only box | `tests/test_codex_refused_thread.py`, `read_only_tests.rs` |
| S06 | The wheel over a program in a terminal that asked for the mouse goes to it as the wheel (the owner's second words of the day); lines that scroll off above a program's own last lines are kept | `view_tests.rs`, `components/vt/tests/screen.rs`, `tests/test_terminal_tab.py`, the real program in a window |
| S07 | A conversation the window has read is kept in two parts, so coming back asks for no page and draws once (the owner's third report) | `parted_tests.rs`, `scroll_rows_tests.rs`, `tests/test_scroll_after_return_window.py`, measured in a window |
| S08 | Talk with an agent in a terminal tab: `terminals` in `sessions`, `send` and `history` with the id of the tab, an Enter that waits until the text stands on the screen, the skill and the instructions (the owner's fourth) | `typed_tests.rs`, `pane_tests.rs`, `tests/test_pane_tool.py` |
| S09 | A file named by a title is shown as the title and opens with a click; a file that is gone says so (the owner's fifth) | `filetitle_tests.rs`, `weblink_tests.rs`, `tests/test_file_link_window.py` |

## Personal data & security

No new connection and no new file. The objective of a goal is text of the person: it is in the record of the session as every line, and in the status, cut at 200 characters, on the owner-only socket. A terminal's Codex is neither stopped nor adopted, and nothing is put into it by itself (SES-07). What a session sends to a terminal tab is typed there, as a person would type it, only while the person's switches for panes and for talk between sessions are on; the text has the header that names the sender, and it never goes into a shell. Lico does not work round a usage limit: it only passes on the person's own request to go on, and the provider decides.

## Not in this phase

- A goal does not start again by itself when the usage limit is reset; the person presses the button.
- Codex on another machine (ssh) was not tried with a goal.
