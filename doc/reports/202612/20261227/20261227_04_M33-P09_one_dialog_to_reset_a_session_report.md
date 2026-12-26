# M33-P09 Report: One Dialog To Reset A Session

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #109, main at 3445e5a9
- Version: 1.0.1
- Plan: [M33-P09 plan](../../../plans/202612/20261227/20261227_03_M33-P09_one_dialog_to_reset_a_session_plan.md) (1.0.0)
- Branch: `phase/M33-P09-one-dialog-to-reset-a-session`
- Release: `lico 0.10.84`

## What there is now

- The right mouse button in the chat has one more line, **Reset session...** (세션 초기화...). It opens the dialog that the square of a session opens. One press does it: Compact, Exit and Continue, Continue in Claude, Codex, agy or a local LLM, Exit, Not now.
- **Exit and Continue** goes on in the same program and the same session. **Continue in ...** makes a new session of the same name in the same folder, in the place of the tab; the earlier one ends and stays in Chats. When the new one cannot be made, the earlier one is as it was.
- **A local LLM** asks which server and which model first. It gets as many of the last turns as it can hold, and no path of a file.
- **The name** goes along. A session without one gets the project of its folder (`17_lico` is `Lico`). When at least two other projects have the same word before or behind their names, it is used too (`Pri-Lico-Review`). No such word is built in.
- A decision that waits on the Dashboard goes along: the answer reaches the new session.
- By command: `lico session renew ID codex`.

## Limits

- A pinned Bot is its session: it goes on in the same program only.
- The new session starts with the default model, effort and account of its program.
- The doubles of the programs were used, no real turn was taken.
