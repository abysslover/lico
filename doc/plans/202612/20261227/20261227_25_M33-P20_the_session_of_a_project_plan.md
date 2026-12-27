# M33-P20 Plan: The Session of a Project

- Status: done
- Version: 1.0.1
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P20-session-of-a-project`
- Approved: the owner's words of 2026-12-27: Lico is to do what their own start script did for a project (S01, S02); a question that an agent puts as an offer has to reach the Dashboard (S03); a script that is pressed is expected to run (S04); what Lico knows of a project belongs in a `.lico` folder of the project (S05)
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Every agent, one of agy too, can open a session of Claude, Codex or agy in a folder it names; a folder that says so gives the name, and the session that sits there is told instead of a second one | `src/host/hostd/src/create/tests.rs`, `tests/test_agy_bot_tool.py` |
| S02 | A session the person opens in such a folder without a name has the project's name | `src/host/hostd/src/create/tests.rs`, `src/host/gui/src/gui/newsession_tests.rs`, `tests/test_everyday_comfort.py` |
| S03 | An offer to begin the work ("If you like, I will start on it") counts as a question for the Dashboard | `components/board` |
| S04 | The menu of a file that runs begins with `Run in a terminal` | `src/host/gui/src/gui/runnable_tests.rs` |
| S05 | The name is read from `.lico/project.json` (`name`) first and from the older `agent_project.json` (`title`) after it; the new-session window keeps a name there when the person chooses it, and at no other time | `src/host/hostd/src/create/tests.rs`, `src/host/gui/src/gui/newsession_tests.rs`, `tests/test_new_session_screen.py` |

## Personal data & security

Both files are read for one name only (a plain file of at most 16 KiB, no link, and `.lico` no link either): such a file may come with a repository of somebody else, so it never gives a permission or a command. No conversation, sign-in or token is ever kept in `.lico`; those stay in the person's own state folder. A file that is not understood is not written over. The name passes the same cleaner as one that an agent gives. The folder an agent names passes the check every folder of a session passes. A script is run only by the person's own choice of the line, in a terminal they see; a name with a control character in it is never typed into a shell, and the line does nothing within half a second after the menu opened.
