# M33-P49 — the sessions of an account read the global rules of the person (2026-12-29)

> Status: in_progress
> Approved: card 49 of the Dashboard, answer A (2026-12-29). Not approved with it: a change of the person's own rule files, a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P48-automatic-decisions`
> Motivation: a session of an account has a home of its own. The rules a person has for all projects (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`) never reached it, and agents went on offering what the rules forbid.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | `account_rules.rs`: each start of a session of a local account copies the file of its program into the home of the account, read only, with a first line that names the file to change. Written only when it changed; taken away when the person's file is gone or the setting is off | `account_rules_tests.rs`; `agy/accounts.rs` with the whole program |
| S02 | A file the account has of its own is never touched: a copy counts as Lico's only while its sum fits the one kept beside it | `rules_the_account_has_of_its_own_are_never_touched` |
| S03 | The setting `global_rules`, on by default: More > Settings "Accounts read my global rules", `lico settings --global-rules on\|off` | `theme_tests.rs`, `menu_tree.rs` |
| S04 | `RUSTUP_HOME` is handed to the programs of an account: `cargo` found no toolchain in the home of an account, so every build of such a session stopped. `CARGO_HOME`, which holds sign-ins, is not handed on | `the_rust_programs_of_the_person_are_found_from_the_home_of_an_account_and_only_where_there_are_some` |

## Left out

- Accounts on another computer (ssh): the program there reads the files of that computer.
- Files that a rule file names (`@path`): the path is read as written there.

## Manual inspection

A fresh session of an account is asked in which language new tests are written; it answers from the rules without opening a file.
