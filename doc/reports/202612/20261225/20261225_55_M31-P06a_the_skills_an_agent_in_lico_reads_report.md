# M31-P06a Report: The skills an agent in Lico reads

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #84, main at 42a2607c
- Version: 1.0.1
- Plan: [M31-P06a plan](../../../plans/202612/20261225/20261225_54_M31-P06a_the_skills_an_agent_in_lico_reads_plan.md) (1.0.0)
- Branch: `phase/M31-P06a-the-skills-an-agent-in-lico-reads`
- Verdict: pending (the owner's try)

## What a person sees

`lico skill list` lists the skills of two places, and `lico skill show NAME` prints one:

| Place | Where | Who writes it |
|---|---|---|
| the person's | `CONFIG/lico/skills/NAME/SKILL.md` (CONFIG is `XDG_CONFIG_HOME` or `HOME/.config`) | the person; the skill `lico` by the program itself |
| the project's | `.lico/skills/NAME/SKILL.md` in the project folder (found from any folder below it) | the project |

A skill of the project hides the person's of the same name. The skill `lico` tells an agent that it runs inside Lico when `LICO_SESSION` is set, how to see its own session and the others (`lico status`), how to ask another session by its name and read the answer (`lico session send NAME --from "$LICO_SESSION" --wait TEXT`), that the handles of a terminal program do not exist here, and where skills lie. Its text is a part of the program and is written again whenever it differs, so it changes with the commands it describes.

## The change

- `components/cli/skill/lico/SKILL.md`: the text of the basic skill (commands only).
- `components/cli/src/skill_cli.rs` (new): the two places, the list, the program's own skill kept in the person's place, the command. `components/cli/src/cli.rs`: the command and its lines of the usage text. `lico-cli 0.0.9`.

## Test

| Test | What it pins |
|---|---|
| `the_programs_own_skill_is_kept_in_the_persons_place_and_a_skill_of_the_project_is_found_from_a_folder_below_and_hides_the_persons` (`skill_cli.rs`, new) | the program's text comes back after an edit by hand; a skill of the project is found from a folder below it, hides the person's of the same name and is not seen outside the project; a folder that is no name and a file with no head; the wrong command lines |

The built program, run in a private settings folder and a made-up project (from a folder below the project's): `skill list` printed the project's `release` and the program's `lico` with their files, `skill show release` its text, `skill show nothing` ended with 2.

The gate of this change: 203 tests in 20 files passed, 17.9 s, peak 629.6 MiB (2 kept their receipts); the unit tests of `lico-cli`, 44 passed.

## Left

- The three programs do not read these places by themselves (see the plan). Until that is built an agent is told once: `lico skill show lico`.
- The window shows no skills.
- Not tried inside a real session of a program.
