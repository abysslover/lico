# M31-P06a Plan: The Skills An Agent In Lico Reads

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P06a-the-skills-an-agent-in-lico-reads`
- Approved: the owner's own words to OD-248 (2026-12-25): a basic skill as in option A, kept in the home of Lico, and the skills of a project in `.lico/skills` of that project's folder
- Updated: 2026-12-25

## Why

A session the owner moved from a terminal program to Lico said it correctly: it sees `LICO_SESSION` and the `lico` command, the names of the other program are gone, and it has no skill for Lico. What it needs exists (its own id, the names of the other sessions, a message to another session by name); nothing tells an agent. The owner decided where such texts lie: one basic skill with the program, in the home of Lico, and the skills of a project in the project's own folder.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The two places: the person's, `CONFIG/lico/skills/NAME/SKILL.md` (CONFIG is `XDG_CONFIG_HOME` or `HOME/.config`), and the project's, `.lico/skills/NAME/SKILL.md` in the folder or the nearest one above it; the project's hides the person's of the same name | one unit test |
| S02 | The basic skill `lico`: its text is a part of the program (`components/cli/skill/lico/SKILL.md`) and is written to the person's place when the command runs and the file is not that text | the same test |
| S03 | `lico skill list [--cwd DIR]` and `lico skill show NAME [--cwd DIR]`, which need no host | the same test, and the built program run in a private settings folder |
| S04 | `lico-cli 0.0.9`, `lico 0.10.41`, the guide | the gate of what changed |

## Not done

The programs do not read these two places by themselves: Claude Code, Codex and agy each look for skills in places of their own. An agent learns of them from `lico --help`, from the basic skill once it is shown to it, or from the line that starts the session. Giving the two places to each program by that program's own means (each has a way to be given a folder at its start) needs a measure with each real program and is a phase of its own.

## Personal data & security

The command reads files of the person in two folders and prints them to the same person; a `SKILL.md` larger than 256 KiB is not read. The text of the basic skill names commands only: no path, host or person.

## Manual inspection

`lico skill list` in a project folder that has `.lico/skills/NAME/SKILL.md` lists that skill and `lico`; `lico skill show lico` prints the basic skill.
