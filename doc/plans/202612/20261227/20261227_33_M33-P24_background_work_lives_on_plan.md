# M33-P24 Plan: Background Work Lives On

- Status: approved (the owner's decision of 2026-12-27, card 7, A)
- Version: 1.1.0 (Codex is included: measured, and as simple)
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Follows: M33-P17 (a conversation goes on by itself)
- Release: `lico 0.10.99`

## Why

Near its limit a conversation goes on by itself in an empty context (M33-P17). A session with background work was left out, because the change of the program would end that work. Such a session, one that runs a server or a long watch for example, was therefore still compacted: 81 s each time in the median.

## Measured first

Claude Code 2.1.358 with a stand-in model, a fake key and a home of its own:

| Question | Answer |
|---|---|
| Does `/clear`, sent as a message, empty the conversation of the program that runs? | yes, in about 20 ms, with a new number of the conversation |
| Do background commands, sub-agents and watches live on? | yes, all three |
| Where does the news of their end go? | into the new conversation, where it begins a turn |
| Can words be put into the conversation without a turn? | yes: `shouldQuery: false` |
| Do the model and the effort stay? | yes, chosen at the start or while it ran |

Codex 0.180.0, measured the same way: a second `thread/start` in the program that runs takes about 10 ms, a command of the first thread goes on, and its end is still told to the client, which is Lico, as long as the first thread is not closed.

So the earlier design, a second program beside the first until its work ends, is not needed.

## What is built

1. When something runs in the background, the program stays: Lico sends `/clear` and, right behind it, the end of the conversation without asking for an answer. It is put in at once and not with the next message, because the end of a task may come first.
2. The words name each task that goes on, since when, and where its output is written.
3. When a turn of the program's own comes between, the words are made again, so that they know of it.
4. None of the answers to the two messages is recorded as a turn.
5. The hand-over is marked with the process it went to. Another process of the session, before the first turn has ended, is told again.
6. When the program does not know the command, nothing has changed, and it is not tried again for this session.

7. Codex: the program stays and begins a new thread. Lico tells the agent itself when a command ends, so the hand-over goes with that notice or with the next message, whichever is first.
8. The line `[new context]` is recorded the moment the conversation is empty, before anything of the new one.

## Not in this phase

agy: a session of it waits for the end of its background work, as before.

## Checks

Unit tests of the rules and the words; the change with the stand-in Claude, with a task that ends before and after the next message, and with the stand-in Codex; both real programs through a private host with a stand-in model; the whole suite.
