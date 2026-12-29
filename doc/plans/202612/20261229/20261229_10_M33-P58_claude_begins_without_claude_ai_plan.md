# M33-P58 — Claude begins without the skills and connectors of claude.ai (2026-12-29)

> Status: in_progress
> Approved: card 56 of the Dashboard, answer A (2026-12-29): both off, and to be turned on again in the settings of Lico. Not approved with it: deleting a skill file, a change of the connectors of the claude.ai account, a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: the owner asked whether the 34,000 tokens that every conversation begins with can be fewer.

## Measured (Claude Code 2.1.358, first request of an empty conversation, `Say ok.`)

| Start | Tokens | Tools | Skills |
|---|---|---|---|
| as it was | 30,307 to 30,360 | 85 | 42 |
| `disableClaudeAiConnectors` | 27,830 | 46 | 42 |
| and each `anthropic-skills:*` off in `skillOverrides` | 24,053 to 24,106 | 46 | 27 |

A name the program does not know in `skillOverrides` does no harm. In a program that runs, `apply_flag_settings` takes the skills away at the next `/clear` and leaves the connectors.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | `claude_home::without_claude_ai`: `disableClaudeAiConnectors`, and `off` for each skill of Anthropic in `skills/synced/*/manifest.json` of the home the program runs in. A skill of the person's own and a skill their settings name stay | `the_skills_that_came_from_claude_ai_are_off_by_name_and_those_of_the_person_and_their_own_word_stay` |
| S02 | Every start of Claude is given it with `--settings`: in an account, in the person's own home and on another computer | `claude_begins_without_the_skills_and_connectors_of_claude_ai_until_the_person_wants_them`, `far/work.rs` |
| S03 | The setting `claude_ai`, off by default: More > Settings "Claude has my claude.ai skills and connectors", `lico settings --claude-ai on\|off` | `theme_tests.rs`, `menu_tree.rs` |

## Left out

- `syncClaudeAiSkills: false`: the documentation says that it stops the download, and not what becomes of the files that are there. Deleting them is not approved, and some skills are said to come always.
- A program that runs already: it goes by the setting when it is started again.
- On another computer the names are those of the copies on this one.

## Manual inspection

A new session of Claude is asked which skills and connectors it has: no `anthropic-skills:*`, no Gmail, no Claude Docs. After `--claude-ai on` a new session has them.
