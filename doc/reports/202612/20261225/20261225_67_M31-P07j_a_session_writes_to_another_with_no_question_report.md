# M31-P07j Report: A session writes to another with no question

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07j plan](../../../plans/202612/20261225/20261225_66_M31-P07j_a_session_writes_to_another_with_no_question_plan.md) (1.0.0)
- Branch: `phase/M31-P07j-a-session-writes-to-another-with-no-question`
- Verdict: pending (the owner's try)

## What a person sees

No approval window when a session writes to another or reads its conversation. `More > Settings > Talk between sessions: always allowed`; a click changes it to `ask me`.

## The change

- `components/host-fs/src/host_settings/mod.rs`: the setting `agent_talk`.
- `components/calls/src/pending.rs`: `may`, asked at the three places that asked the person.
- `src/host/gui/src/gui/menu.rs`, `components/cli/src/settings_cli.rs`: the two switches.

## Test

One new test: by default a send and a history go through with no question, and with the setting off the question is back.

The first gate (929 tests) found three failures and four unit tests of the menus: the tests of the menus counted the entries, and the setting was read from one module too many (now by `notify.rs`). The gate after the repair ran together with M31-P07k: its report has the figures.

## Left

- Not tried with the real programs.
