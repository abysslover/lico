# M33-P14 Report: Who Is Spoken To Is Seen

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #114, main at 198b7edb
- Version: 1.0.1
- Plan: [M33-P14 plan](../../../plans/202612/20261227/20261227_13_M33-P14_who_is_spoken_to_is_seen_plan.md) (1.0.0)
- Branch: `phase/M33-P14-who-is-spoken-to-is-seen`
- Release: `lico 0.10.89`

## What there is now

| Colour | Who speaks to whom |
|---|---|
| Plain | The agent to the person |
| Teal | Another session to this one |
| Pale yellow | This session to another one |
| Pale orange | The person |

- What an agent sends to another session is a yellow card where it was sent: to whom, when, how much, and its first 12 lines. A click opens the call at that message.
- The answer to a question of another session is one yellow line; its text is read in the Call tab.
- A paragraph `@NAME text` that was sent is shown once, as the yellow card.

**What can be pressed is marked.** `>>` stands in the first line of a message that folds, or whose line opens a call; every other line has `|`. What is copied is as it was written.

**In a call** the names of files and pictures are links as in a conversation. A name without a folder is looked for in the folder of the session that wrote it. A message of two lines or more, or a long one, is taken by a click and folded by a second one. The head of an answer was not known as a head there, and what the person said after an agent was drawn as that agent's: each message is now its own, in the colour of the one who said it.

**A menu leaves nothing behind.** While an agent worked, every right click left its menu on the screen: the window uses the picture of the lines again when new ones come, and the menu was missing in the list of what forbids it. So were the menu of the folders and the search for local models.

## The cause of the mix-up

After an answer of another session an agent often spoke to that session in its own reply. That reply goes to nobody but the person, so the person read words that were not for them, and the other session never got them: in one real pair three answers were lost so. The agent is told now under each such answer, in the instructions of the tools and in the skill `lico`.

## Limits

- Messages sent before this version have no yellow card.
- An agent can still write to the wrong reader: it is told, not held to it. What was really sent is always the yellow card.
