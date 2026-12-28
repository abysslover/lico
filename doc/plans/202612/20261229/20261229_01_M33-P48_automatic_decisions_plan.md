# M33-P48 Plan: Automatic Decisions While The Person Is Away

- Status: asked for by the owner (2026-12-29)
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)

## Asked for

A picture and a slide switch left of the Call tab. While it is on, every question on the Dashboard is answered with what the agent recommends, so that work goes on while the owner sleeps.

The owner's worry with it: agents must not begin to ask less because "the person does not decide anyway", and nobody may be left wondering which decision led to where the work stands. So:

- Agents ask as often as when the owner sits there.
- The record says of each decision whether the owner or the switch made it.
- A decision that is not what the owner meant can be found and corrected later.

## How it works

| Part | What it does |
|---|---|
| The switch | Off until the person turns it on. The first question is answered 5 seconds after that, so a press by mistake can be taken back. It stays on over a restart of Lico until it is turned off |
| Which questions | Every open card of every project, also those that waited already. A card that recommends none of its options waits for the person |
| The record | The answer is written like any other, with `by` = `auto`. Answers are never altered: a later one of the person stands beside it as `earlier` |
| What the agent is told | That it was decided automatically, that the person looks at it later and may change it, and to go on asking a card for each choice that is the person's |
| The tab `Automatic` | The decisions nobody has looked at. `Keep it` makes one the person's own and disturbs nobody. `Change answer` corrects it |
| A correction | Told to the session also when it rests, and also when it had closed the card: put right what was built on it, and say what cannot be undone. A session over the limit of its context is not woken |
| The number beside the picture | How many decisions wait for a look, in all projects. A press opens them |

## What it never does

- It gives no agent the person's own screen: that card always recommends no.
- It answers no request for permission of Claude, Codex or agy. Those are not cards.
- No tool of an agent turns it on. The operation `decision.auto` is taken on the socket only, like `decision.answer`, and is trusted as far as that is.

## Checks

- The board: `components/board/src/auto_tests.rs`, `decision_tell/tests.rs`.
- The window: `src/host/gui/src/gui/auto_decide_tests.rs`.
- The whole Lico with a stand-in of Claude: `tests/stage`, `tools/decisions.rs` and `window/sessions/dashboard_window.rs`.
