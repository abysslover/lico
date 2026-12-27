# M33-P12 Report: The Name Alone Opens the Window

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #112, main at 2a142c7b
- Version: 1.0.2
- Plan: [M33-P12 plan](../../../plans/202612/20261227/20261227_09_M33-P12_the_name_alone_opens_the_window_plan.md) (1.0.0)
- Branch: `phase/M33-P12-the-name-alone-opens-the-window`
- Release: `lico 0.10.87`

## What there is now

- A person who types `lico` gets the window. The terminal says one line (`Opening the Lico window. For the command line: lico -h`) and is free again; closing it does not close the window.
- An agent, a script or a pipe gets the common commands and no window. An agent is known by a name its program sets (`LICO_SESSION`, `AI_AGENT`, `CLAUDECODE`, `CODEX_CI`, `CODEX_THREAD_ID`), also when it runs `lico` on a terminal of its own.
- `lico -h` shows the common commands, `lico help` every one. The skill `lico`, which agents read, says so.
- `lico gui` is as it was, and is the one to put behind an icon.

## Found on the way

The commit hook refused the first commit with every test green: the program had a new dependency, and the selection asked for the unit tests `unified::`, which do not exist. A change of the two roots of the program now asks for all unit tests.

## Limits

- An agent of another maker that runs commands on a terminal and sets none of these names is taken for a person: the window opens.
- `lico` without a terminal now writes the common commands and ends with 0; before, it wrote every command as an error and ended with 1.
