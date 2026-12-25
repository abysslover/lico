# M31-P06 Report: A project session is started in Lico with the hand-over line

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #78, main at 588eab8f
- Version: 1.0.1
- Plan: [M31-P06 plan](../../../plans/202612/20261225/20261225_42_M31-P06_a_project_session_is_started_in_lico_with_the_hand_over_line_plan.md) (1.0.0)
- Branch: `phase/M31-P06-a-project-session-started-in-lico`
- Approved: OD-245, A (2026-12-25)
- Verdict: pending (the owner's first use)

## What a person does

From a folder of a project: `python3 TOOLS/pri_lico_start.py --program claude` (`TOOLS` is the tools folder of his documents repository; `--program` is `claude`, `codex` or `agy`). A session of that program appears in Lico in the folder of the project, under the name the project's session has today, and its first turn is the hand-over line. `--dry-run` prints what would be asked of Lico and asks nothing. `--resume-session` goes on with the earlier conversation of the same program in place of the hand-over line.

## What was built

Nothing in this repository. In the owner's tools repository, on its local main only (that repository is not published by this session): the command (188 lines) and its test (139 lines). The launcher file and its changes that are not committed are as they were.

## Checked

| What | Result |
|---|---|
| 6 tests against a fake `lico` | passed, 0.5 s: a new session with the hand-over line as its first turn; a resume sends only the person's own prompt; a name already listed starts nothing (exit 3); a refusal of Lico is told by the command's name and never by the text; a dry run asks nothing and the default `lico` is refused under a test runner; no earlier conversation |
| The command against a real host of Lico that is private (`lico 0.10.35`, the simulator of `agy acp`) | exit 0; the host lists one session of agy, running, under the name of the project, in the folder of the project; the first turn the program got starts with the marker of the hand-over line and holds the person's prompt; a second run ends with 3 and the host still lists one session |

The command ran with an empty home of its own in that check, so it read no conversation of the person.

## Limits

- A session bound to an account of Lico cannot run the command itself: such a session is confined to the home of its account by design (M31-P01). The command is run from a terminal, or from a session of the person's own home.
- Going on with the earlier conversation of the same program gives the id that the launcher finds to `lico session create --resume ID`. This was tried against the fake only: that the host resumes that conversation of a real program is not measured.
- Closing the session of the same name in the other terminal program is not done by this command; the owner's sessions are moved one at a time, each on his word (M31-P08).

## Left

- The owner's first use with a real program.
