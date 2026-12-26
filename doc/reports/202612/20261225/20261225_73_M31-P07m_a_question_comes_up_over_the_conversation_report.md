# M31-P07m Report: A question comes up over the conversation

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07m plan](../../../plans/202612/20261225/20261225_72_M31-P07m_a_question_comes_up_over_the_conversation_plan.md) (1.0.0)
- Branch: `phase/M31-P07m-a-question-comes-up-over-the-conversation`
- Verdict: pending (the owner's try)

## What a person sees

A question of an agent comes up over the conversation, which stays visible behind it: background, options with what speaks for and against, the recommendation. A click answers it and the window goes to the conversation that asked. `Later` closes it, and an orange number on the Dashboard icon says how many wait.

## The change

- `src/host/gui/src/gui/question.rs`: when a question comes up, `Later`, the number on the icon, the way to the session that asked.
- `src/host/gui/src/gui/overchat.rs`: a box over the conversation, for the next question of this kind as well.
- `src/host/hostd/src/ipc/decision_tick.rs`, `parts.rs`: the open decisions in the status.
- `src/host/hostd/src/mcp.rs`: what the sessions are told.
- `src/host/gui/src/gui/statusline.rs`: how long the news of a restart is shown.

## Test

`tests/test_dashboard_window.py`: the question comes up, is answered, is put off and comes back, in a real window. Unit tests: `question_tests.rs`, `statusline_tests.rs`, `dashboard_host_tests.rs`.

The gate: 933 tests in 196 files, 931 passed, 210.5 s, peak 1,364.2 MiB. One of the two failures was a test of this phase that worked out the place of a tab by hand; it was changed. The other, `test_a_chat_another_lico_has_open_is_not_deleted_and_the_question_says_where_it_is_kept`, waited in vain once under load; its file passed alone (8 tests). The second gate, over what had failed, passed.

## Left

- Not tried with a real program: the first question of a session started after the update is the first use.
