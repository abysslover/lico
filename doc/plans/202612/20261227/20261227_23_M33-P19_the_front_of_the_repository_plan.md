# M33-P19 Plan: The Front of the Repository

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P19-front-of-the-repository`
- Approved: the owner's instructions of 2026-12-27 (READMEs in twelve more languages, a sponsor file, a film, a first release); decision card 8 for the commit and the tag; the owner's words of the same day that input goes on and is taken in its order (S05), that a text in the box is there again (S06), and that a session takes no picture (S07)
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Twelve READMEs, a line of languages, the section "Support Lico", `.github/FUNDING.yml` | every relative link leads to a file |
| S02 | A film of 20 seconds as mp4 and gif, made with sample data and simulated agents | its frames, looked at |
| S03 | The numbers and the build command of the README are true today | a measurement at rest; a build from a clean clone |
| S04 | A tag `v*` builds the executable and puts it on a draft release | the first tag |
| S05 | An input of the person is taken however many messages wait | `components/agy/tests/contract.rs`, `components/local/tests/contract.rs`, `components/core/src/session_rules_tests.rs` |
| S06 | What stands in an input box and was not sent is there again after a restart, for each tab, with its cursor | `src/host/gui/src/gui/drafts_tests.rs`, `tests/test_workspace_restore.py` |
| S07 | A pasted, dropped or captured picture goes to agy and Codex sessions too | `components/agy/src/tests/joined.rs`, `tests/test_picture_input.py`, `tests/test_picture_paste.py` |

## Personal data & security

The film shows sample folders under `/tmp` and simulated agents: no account, no real conversation, no real limit. The workflow uses no action of a third party and no secret but the token GitHub gives each run; a person publishes the draft. The drafts are in `drafts.json` of the state folder, readable by the person alone (0600), and leave this computer in no way; what a form or a sign-in is typing is never in it.
