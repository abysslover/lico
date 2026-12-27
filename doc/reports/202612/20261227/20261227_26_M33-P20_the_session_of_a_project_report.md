# M33-P20 Report: The Session of a Project

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #120, main at 9a8c8918
- Release: `lico 0.10.95`
- Version: 1.0.1
- Plan: [M33-P20 plan](../../../plans/202612/20261227/20261227_25_M33-P20_the_session_of_a_project_plan.md) (1.0.1)
- Branch: `phase/M33-P20-session-of-a-project`

## What there is now

- **The session of a project** (the owner's words of 2026-12-27: their start script did this, and Lico is to do it). A project folder may say how its session is called. An agent that is told "open the session of that project" opens it there under exactly that name, tells it who it is and to begin nothing yet; when that session is open already, the agent is told which one it is and no second one is made. An agent of agy has this tool too, which it had not.
- **In the window** a session that is opened in such a folder without a name has the project's name, and the Name row says so before the start. A second session beside the first one has none.
- **The name lives in the project** (the owner's question of 2026-12-27: does it not belong in a `.lico` folder?). `.lico/project.json` holds `{"name": "..."}`, beside `.lico/skills`, which was there before. In the new-session window the row under the name says `This session only` or `Keep as this project's name`; the second writes the file, and nothing else makes the folder. What else the file holds stays. The older `agent_project.json` with a `title`, which the owner's console writes, is read after it and never written.
- **What it is not.** The file gives a name and nothing more: no permission, no command, no sign-in, no conversation. It may go into git.
- **A folder without the file is as before.** No rule of naming is built in: the name comes from the file.
- **A notice less.** Whether a window showed the session is asked when its turn ends and not after the hooks; a window that was left in between made a desktop notice for something that had been seen.
- **An offer is a question.** Agents ended with "If you like, I will start on it" and waited, and nothing reached the Dashboard. Such an end is known now, and the agent is reminded to make a card.
- **A script runs from its name.** The menu of a file that runs (a script, a program) begins with `Run in a terminal`: a terminal tab in its folder, where it is seen and can be stopped. Below it are its text and its folder. The files window asks in the same way at the second click, and so does the list at the left.

## What it costs

The list of tools that an agy session is given grew from 2173 to 3142 bytes, by the tool that opens a session. The bound in the test was raised by the owner's request for that tool.

## Limits

- The last conversation of the folder is not handed to a new session of the project; the owner's script did that for agy.
- A file on another computer is not run from its name, and a name is kept only for a folder of this computer; a new worktree is not the project.
- Only the name is kept. A project's own program, model and effort are not there yet.
- Whether real agents make a card for each offer is seen in use: the reminder is given, the card is theirs to make.

## Checks

- The whole suite with the release build: 1150 tests in 216 files passed, 104.7 s, peak 2.8 GiB of all workers together.
- The run before it failed in two tests:
  - `test_claude_get_usage_quota_and_symlink_dir_and_file_navigation` pressed a script in the list at the left and expected its text at once. That is what this phase changed; the test now takes the line `Show as text` of the menu.
  - `test_worktree_lifecycle_cli_desktop_notifications_and_parent_repo_safety` saw a desktop notice for a turn that a window had shown. The host asked for the window only after the hooks of the turn's end; it asks first now. The moment itself was not caught again.
- The architecture guards found a cycle of two modules (`new_session` and `create`) while the phase was built; the seat of a project is a module of its own since.
- Looked at in a test window: the menu of a script and its run, the files window, the row that keeps a name, the file it writes, the name of a project in the next form.
- 77 of 77 records of the design rules hold, every component receipt matches.
