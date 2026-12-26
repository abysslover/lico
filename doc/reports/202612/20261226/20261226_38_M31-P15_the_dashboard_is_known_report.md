# M31-P15 Report: The Dashboard Is Known

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #95, main at e9063c88
- Version: 1.0.1
- Plan: [M31-P15 plan](../../../plans/202612/20261226/20261226_37_M31-P15_the_dashboard_is_known_plan.md) (1.0.0)
- Branch: `phase/M31-P15-the-dashboard-is-known`

## What a person sees

- A new session of Claude, Codex or agy knows the Dashboard (대시보드) and puts a question of its work there as a card.
- When a session still asks in the text and has no open card, Lico tells it once to put the question on the Dashboard. The reminder is in the conversation as `[from lico | time | dashboard]`.
- Sessions that run already learn it at the first such question, and in full when their program starts again.

## Limits

- A question is recognised by its words, in Korean and English. A question in other words is not noticed; a sentence that only looks like a question can bring one needless reminder, which the session answers with one short sentence.
- When the person's own Codex settings have `developer_instructions`, nothing is added at the start; the text of the tool and the reminder remain.

## What the tests showed

A run of the tests stood still for 28 minutes in the own tests of `lico-core`. Two of these tests close a pipe and expect that nobody reads it; a program that another test starts at that moment holds a copy of it for an instant. Under load the test hung or failed in 21 of 400 runs. Both run now in a process of their own: 0 of 400. A test job that does not end within 300 seconds is now stopped and counts as a failure.

The stand-ins for `ssh` of ended tests were still running, 882 of them, with 6 GiB of memory. They end now with the host that started them.

## Open

- A real `ssh` tunnel would stay in the same way when the host is killed (not when it stops by itself).
