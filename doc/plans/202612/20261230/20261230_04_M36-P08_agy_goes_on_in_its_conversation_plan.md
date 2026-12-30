# M36-P08 — agy goes on in its conversation (2026-12-30)

> Status: in_progress
> Approved: the owner's words of 2026-12-29 (`20261229_01_M36_exit_and_continue_keeps_the_work_milestone.md`, cards 57 to 61). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P52-live-search`
> Motivation: `Exit and Continue` of an agy session ends its program, and with it every background command, timer, sub-agent and worker of a swarm.

agy has no way to empty its conversation, but it can make it short while it works: `/compact` is taken into a turn that is open, and what runs goes on (measured with agy 1.6.5). P08 uses that. The
session stays in its program and in its conversation; the conversation is short afterwards, and the hand-over is its next message. An agy that holds nothing starts a new program with an empty context,
as today (card 57). The path, the marks of the session and the late state are the ones of P02.

## What is wrong today

| What | Before |
|---|---|
| A press while a command runs in the background, a timer waits or a sub-agent works | The program is ended, and all of it with it. |
| A press while a turn runs | The turn is cut, the step that runs is lost. |
| Near the limit with work in the background | Nothing happens until the work has ended; agy then shortens the conversation by itself, in the middle of its work. |
| The end of `/compact` | The record says `[compacted]` whenever the prompt ends without an error. agy ends it so also when it could not make the summary. |
| `/compact` while a question of agy is open | It becomes the answer to the question. |

## Who stays and who starts anew

agy stays when it holds something:

| It holds | How Lico knows it |
|---|---|
| a turn, also one that only waits for its work | the prompt is not answered |
| a background command, a timer, a cron, a daemon it was seen to start | its tool call has not ended; a daemon's call stays open when the turn ends |
| a sub-agent, a worker of a swarm, a goal | a call `invoke_subagent`, `manage_subagents` or `swarm`, or a message that begins with `/goal` or `/swarm`, was seen since the program was started. These calls end at once while the helper lives, so one is enough. |

What Lico cannot know is taken for held:

| What | What is done |
|---|---|
| A daemon that a command started by itself (`nohup`, a service) | It is not agy's: it lives on in both ways. |
| A program that an older build of Lico started | It counts as holding something until it is started again, and can be made short. |
| A sub-agent that ended meanwhile | It counts as alive until the program is started again. |
| The transcript cannot be read here (no such file, or no home known) | Lico would not see the sign. It asks agy nothing, says that it is not possible here, and everything stays. To close and open the session is the way out. |

A program that was just started or resumed holds nothing: agy ends everything with its process (measured).

## The way of one change

1. The hand-over is written to the disk (as P02 does), and agy is given `/compact` with one short line, alone.
2. The sign is a new step `CHECKPOINT` in the transcript of the conversation, written after `/compact` was sent. The end of the `/compact` prompt proves nothing.
3. On the sign the line `[new context]` is written and the hand-over goes. Into a turn that is open it goes at once, with the word to go on. When no turn is open and something is known to run it goes as a
   message of its own. When nothing is known to run it waits on the disk for the next message. Then comes what waited.
4. The `/compact` was answered and no sign came within a second: the conversation is as it was. The record, the row and the answer to the press say so, and a turn that was open is told to go on. agy tries that
   summary again with its next question to the model and says nothing of it (measured: `k3.fail`). So the hand-over is kept aside for that program (`<session>.late`), the transcript is looked at on, and the sign
   brings the words whenever it comes.
5. With no turn open agy asks its model once more after the summary, and the prompt stays open for that: up to 60 s until its first word, 3 s of silence after one. Only then it is a turn that goes on. What agy
   says there is nobody's answer.
6. The words were made before the step ended. What was said since, by the person too, and the last 1,500 letters of what the steps gave are added on the sign: the summary is one line and holds none of it.

While a permission or a question of agy is open nothing is sent: agy refuses a prompt during the first and takes it for the answer of the second. The change waits for the person's answer. When agy asks before it
has taken the `/compact` up, the words of the host and what waited are no answer either: only what the person writes after the question is.

What the person writes while the change waits is kept by Lico. It goes to agy when the change is over, in its order, and is told in the hand-over when agy ended before that. A picture is refused as busy.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | A press on an agy that runs something keeps its program, its conversation and what runs. A step that runs is finished first. | `goes_on/shorter.rs` |
| S02 | Only a `CHECKPOINT` written after the `/compact` is a sign: not the end of the prompt, not an older step, not the word in somebody's text. | `components/agy/src/tests/shorter.rs`, `goes_on/shorter.rs` |
| S03 | The hand-over is the next message, before all that waited, each once and in order. | same |
| S04 | With no turn open the hand-over goes at once when something runs, and waits for the next message when nothing does. | `goes_on/shorter.rs` |
| S05 | A failure changes nothing: same conversation, work, hand-over files and waiting messages; the turn goes on; record, row and answer say it. | same |
| S06 | A plain `/compact` says `[compacted]` only with the sign, and `[not compacted]` without it. | `components/agy/src/tests/shorter.rs`, `goes_on/shorter.rs` |
| S07 | With a permission open the change waits for the person's answer, and the row says so. | same |
| S08 | A question of agy never gets a `/compact` as its answer, neither Lico's nor the person's. The next message of the person is its answer. | same |
| S09 | Near the limit the same happens by itself, also while work runs in the background. After a failure it is tried again after the next turn, and not in a circle. | `goes_on/shorter.rs` |
| S10 | An agy that holds nothing starts a new program with an empty context, as before. | `goes_on/shorter.rs`, `goes_on/here.rs` |
| S11 | No sign for ten seconds: the late state of P02. A late sign finishes it; another press starts a new program; a new build of the host goes on with it. | `goes_on/shorter.rs` |
| S12 | An unreadable transcript: nothing is sent to agy. | same |
| S13 | The words say "short context", that the earlier requests above are done, and never that work was stopped. They are otherwise those of P02. | `components/calls/src/continuation/handoff.rs` |
| S14 | An answer that is owed to another session stays owed: neither the `/compact` nor the hand-over settles it. | `goes_on/shorter.rs` |
| S15 | The session stays one conversation. | `goes_on/one_conversation.rs` (five ways more: work in the background, in a turn, by itself with work, a late sign, a failure that agy makes up for) |
| S16 | The question of the window says that agy goes on in a short context, what goes on and what is lost; the row says what it waits for and that it failed. | `gui/ctxask_tests.rs` |
| S17 | A turn that the person stops before the sign is not gone on with: no word to go on, and the hand-over says that it was stopped. | `components/agy/src/tests/shorter.rs`, `goes_on/shorter.rs` |
| S18 | A `/compact` of the person takes words again from its sign on, not only when its prompt is answered. | `components/agy/src/tests/shorter.rs`, `goes_on/shorter.rs` |
| S19 | What the last step gave, and the answer to the question that was open, are in the hand-over. | `renewed/shorter_tests.rs`, `goes_on/shorter.rs` |
| S20 | A question of agy is answered by nothing that was written before it, and by no word of the host. | `components/agy/src/tests/shorter.rs`, `components/calls/src/input.rs`, `goes_on/shorter.rs` |
| S21 | A shortening that failed and that agy makes up for brings the hand-over. | `smooth_tests.rs`, `renewed/shorter_tests.rs`, `goes_on/shorter.rs`, `goes_on/one_conversation.rs` |
| S22 | With no turn open the change waits for the line that agy says after the summary; who asked in that moment gets the answer to the question alone. A stop from outside (`session.interrupt`) reaches agy with no turn open too, and ends what it runs in the background; the window offers the second press instead, which says so. | same, `components/calls/src/input.rs` |
| S23 | The error text of agy is a record and no answer. | `components/agy/src/tests/shorter.rs`, `goes_on/shorter.rs` |
| S24 | What waited reaches the next program when agy ended: named in the words, or given as inputs in their order, never both. | `smooth_tests.rs`, `components/calls/src/input.rs`, `goes_on/shorter.rs` |
| S25 | A program that a build before P08 started can be made short: the host gives its home at the take-over. | `components/agy/tests/between.rs` |

Each rule was seen red without its code. Three were not at first, and their tests were made sharper: S09 (the word of the host to go on is no reason to try again), S11 (a sign that is written while no build of the host looks,
`components/agy/tests/between.rs`), S14 (a session that asks while the `/compact` is out).

## Expectations of earlier tests that change on purpose

| Test | Before | Now |
|---|---|---|
| `components/calls/src/continuation/smooth.rs`, the unit test of `rests` | agy with work in the background does not go on by itself | it does, in a short context |
| `goes_on/here.rs`, a turn that runs is cut and the program is told so | seen with agy | seen with Codex: a turn of agy is not cut any more |
| `goes_on/one_conversation.rs` | - | not loosened: its helper takes the way and what must stay as arguments, and five ways of agy were added |
| `goes_on/first_turn.rs`, Codex and agy | reads the new conversation at once | waits until the host has written it (seen to be read too early once, under load) |
| `tests/stage/src/stand_in/agy.rs` | `/compact` always goes well, and only alone | in the measured form: a step `CHECKPOINT`, a failure on request that is tried again with the next question to the model, into an open turn, a line of the model after it, a prompt that stays open while a command runs, a step that is finished first, results with their text, an end that wakes it with no prompt |

## Left out

- The step list of agy's model is lost with `/compact`; the hand-over does not carry it (`P03` and later).
- A turn that works is not shortened near the limit; the end of the turn, or the moment it only waits for its work, is. In between agy shortens its conversation by itself at its own limit.
- A helper, a swarm or a goal counts as alive until the program is started again. agy says nowhere that one is over: the calls that begin them end at once, and a goal runs "until completed or cancelled" with no
  command that ends it. A call that a failed turn left counts too, because a command in the background goes on after a failed turn (measured, `k3.fail`). It costs a short context where an empty one would do; the
  question of the window says beforehand which of the two it will be.
- Words that waited at the press already are named among the last turns of the hand-over and come once more as inputs, as with Claude in P02. Leaving them out of the words could lose them to a program that is
  started later.
- A question of another session, or a notice of the host, that comes while a question of agy to the person is open can be taken for its answer, as before P08.
- Codex (`P06`), and goals and swarms that go over to another program (`P03`, `P04`).
- Whether a real model keeps to the short line after `/compact` was not seen: the measurements used a stand-in for the model.

## Manual inspection

1. In an agy session run a command in the background that takes ten minutes, press `Exit and Continue`: the question says that it goes on in a short context and that the command goes on. The number of the
   process stays, the context falls, and the end of the command comes to the session.
2. The same while agy waits for a permission: the row says `goes on after your answer`; after the answer the context falls.
3. The same while a build runs in the foreground for a minute: the row says `is being shortened`, and what the build gave stands in the hand-over.
4. `Compact` with the network off: the record says `[not compacted]`, the row says that the context could not be shortened.
