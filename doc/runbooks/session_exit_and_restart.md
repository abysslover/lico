# Ending and restarting a session (세션 종료 및 재시작)

Version: 1.6.0

This page is kept up to date. It says what the two marks of a session mean, what the ways to end or shorten a session do, and when to take which.

## The two marks

| Mark | Says | Colours | What to do |
|---|---|---|---|
| Square (left) | **Ctx**: how much the conversation holds, what the program sends to the model with each request | green; orange from 240k tokens; **red from 300k**, or the point where the program compacts by itself | red asks for an action: shorten or renew the session |
| Disc (right) | the memory of the session's processes | green; orange from 400 MB; red from 500 MB | nothing: heavy work takes memory. It is information, and nothing is closed for it |

The line under the conversation says the same as `Ctx: 25% (251k/1.00M)`, in the colour of the square. The colour follows **the tokens in use, not the percentage**: a model with a window of a million is red at 300k too. For a model with a small window, 70 and 90 percent of the window count when they are less.

## A long conversation goes on by itself

Near its limit a conversation of Claude, Codex or agy is **not compacted**. When an answer has ended and the session rests, Lico changes its program for a new one with an empty context. You keep the tab, the name, the folder, the account, the model and the whole conversation on the screen; a light green line `[new context]` marks the place. Nothing is asked, no turn is spent, and what you write during the change is delivered after it. Your next message carries the last part of the conversation (about 20,000 tokens) and the path of the whole record.

| Program | Goes on from | Its own compaction |
|---|---|---|
| Claude Code | 30,000 tokens before the point it names: 237k | 267k |
| Codex | four fifths of the window of the model: 207k of 258k | 245k (measured) |
| agy | your limit: 300k | none by itself |

It is never later than your own limit. **It waits** while a question or an approval is open, another session waits for the answer, or a goal of Codex is active: these belong to the running program and would be lost.

**Background work** of Claude and Codex goes on (since 0.10.99): the program stays, only its conversation is emptied, and the end of each command, sub-agent or watch comes to the new one, which was told of them. The timers of Claude go on too. A session of agy waits for the end of its background work.

One single answer that grows past the point of the program is still compacted by the program.

If the new program does not start, the earlier conversation is taken up again, and Lico does not try again for this session until it is started anew. To switch it off: More > Settings > "Long conversations go on by themselves", or `lico settings --go-on off`. A session of a local model, and one on another computer that cannot be read, is as before.

**The rule (the owner, 2026-12-28).** A conversation that goes on stays one conversation, whichever way it goes on: no second window or session, everything that was said stands above the light green line, Chats has one card for it, and the conversation before it leads to the same session. Records are never deleted or moved. `tests/stage/tests/all/talks/goes_on/one_conversation.rs` holds every way to this rule; a new way is added there, and the test is not loosened without the owner's word.

## Where the program compacts by itself

Such a place is marked with a **sky blue** line `[compacted]`, in contrast to the light green `[new context]` of Lico.

Claude Code can shorten a conversation by itself (`autoCompactEnabled` and `autoCompactWindow` in its `settings.json`). When you set that, Lico asks nothing: the square follows that point, and the line says `Ctx: 23% (230k/1.00M), compacts itself at 267k`. A window of 300,000 compacts at 267,000. A session of an account of Lico gets your own two values, unless the account has its own.

agy, Codex, and Claude Code without that setting follow the limit of 300k.

## The ways

When the session in front is red, does not go on by itself (a local model, or the setting is off) and nothing else is open or typed, Lico asks once. The same dialog opens at any time with the right mouse button in the chat, **Reset session...** (세션 초기화...), and with a click on the square or on `Ctx:`.

| Way | Key | The conversation | The program and its background work | Take it when |
|---|---|---|---|---|
| **Compact** | `C` | goes on, shortened to its gist | **lives on** | something runs or is waited for that cannot be started again |
| **Exit and Continue** | `E` | a new, empty context that begins with a hand-over of the one before | **Claude with something under way: lives on** (see below). Otherwise it ends and a new program starts; a command of agy may go on alone | the cleanest way to go on: always for Claude at rest, for Codex and agy when nothing runs |
| **Continue in** Claude, Codex, agy or a local LLM | `1` `2` `3` | a new session of the same name and folder, which begins with the hand-over | end; the new session takes the place of the tab | another program shall do the rest |
| **Exit** | `X` | ends; it stays in Chats and can be opened again | ends | the work is done, or you go on later |
| **Not now** | `N` | unchanged | unchanged | you decide later |

A compaction asked for during a turn waits for its end. The line says `compacts after this turn`, then `compacting`, and Lico does not ask again. When Lico is updated in between, it is sent again.

**Why Compact exists.** A background process, a sub-agent or an answer that a session waits for belongs to the running program. Where a new program starts, the session loses it: a sub-agent and a wait end and cannot be brought back. For Codex, and for Claude in the middle of an answer that shall not be cut, Compact is the way that keeps it. In every other case Exit and Continue gives the better context.

## Claude stays in its program

Since M36-P02 Exit and Continue of a running Claude session ends no work. The program stays, and only its conversation is emptied.

| What | What becomes of it |
|---|---|
| Background commands, sub-agents, workflows, monitors, timers | go on; the end of each comes to the new context, and `BG: 2` stays |
| The model, the effort, the mode | stay as they are |
| An answer that is being written | is cut, and the work is taken up again in the new context |
| A command that runs in that answer | goes on in the background |
| A call of an MCP tool in that answer | is cut |
| A goal set with `/goal` | ends with the conversation: set it again |

**Nothing was cut:** no answer is spent. The hand-over stands before your next message, or before the end of a task when that comes first.

**When the program is started again all the same.** A Claude session that has nothing under way gets a new program: nothing can be lost, and a new version of Claude Code is taken up. Something is under way when a turn, a background task or a private display of the session runs. Lico does not see timers and goals, so it takes them for there when the program ever set one, ran a sub-agent, or was started with an earlier conversation. To take up a new version in such a session: Exit, and open it again.

**When the program does not answer.** Claude says when its conversation is empty, mostly in a fraction of a second. After 10 seconds without that word the session is free again. The line says `emptying not confirmed`, the hand-over is kept, and what you write goes to the program, one message after the other. Compact is not offered then; a `/compact` that you write waits, and is dropped when the word comes. When the word comes late, the change is finished then. Press **Exit and Continue** once more to start the program again: that ends what it runs. Closing and opening the session, or another mode, begins the new context too. What was said meanwhile, the answers to decision cards, and a message that the program had not answered, are told to the new context as well. An update of Lico in this time changes nothing: the new build waits for the word in its place.

**When the first answer of the new context does not come to its end,** because the session was closed or its program or Lico ended, the session is opened again where it was, with what was said and done there. Closed before that first answer began, it begins the new context once more, is told the message you had written there, and the hand-over says that what ran in the background ended with the program.

**A turn that you stop** in that moment is not taken up again.

## agy stays in its program and its conversation

Since M36-P08 Exit and Continue of a running agy session ends no work either. agy cannot empty its conversation, so Lico has it made short: `/compact` with one line, and then the hand-over as the next message, before all that waited.

| What | What becomes of it |
|---|---|
| Background commands, timers, crons, sub-agents, the workers of a swarm, a goal | go on; the end of each comes to the session as before |
| The model, the effort, the mode, the MCP servers | stay as they are |
| The turn that runs | is not cut: its step is finished first, and it goes on in the short context |
| The list of steps of the model | is lost |

**When a new program starts all the same.** An agy that holds nothing gets a new program and an empty context, as before. Lico knows what agy holds from its calls: a call that has not ended, a sub-agent or a swarm that was ever begun, `/goal` and `/swarm`. What it cannot know counts as held: a sub-agent that ended meanwhile, and a program that an older Lico started. To get a new program in such a session: Exit, and open it again.

**A question of agy that is open** is answered first. The line says `goes on after your answer`, and nothing is sent to agy until then; a `/compact` that you ask for waits too.

**How Lico knows that it is done.** agy writes a step `CHECKPOINT` into its own file of the conversation. The end of `/compact` proves nothing. No such step within 10 seconds: the line says `is being shortened`, the session is free, and a late sign finishes the change. agy finishes its step first, and the summary of a long conversation takes a while, so this is no fault. What you write waits for the end of the change; when agy ends before that, the hand-over tells it. A picture is refused as busy: send it again after the change. The window has no key that stops the shortening, because a stop ends what agy runs in the background too. Press **Exit and Continue** once more to start the program again: that ends what it runs, and the question before it says so.

**When agy cannot make it short** (its model did not answer, for example), nothing was changed: the conversation, the work and what waited stay. The record says `[not compacted]`, the line says `the context could not be shortened`, and it can be tried again. Near the limit Lico tries again after the next answer. agy tries that summary again by itself the next time it works; the hand-over comes then.

**Where that file cannot be read** the press is refused with nothing asked of agy. To get a new context there: Exit, and open the session again, then press while it holds nothing.

## What Exit and Continue hands over

The session keeps its tab, name, folder, account and model. The new context begins with:

- the time, the name of the session, its folder, and how many tokens the earlier conversation held,
- the documents that are in the folder (`AGENTS.md`, `CLAUDE.md`, `README.md`), and the beginning of the ones that say where the work stands (`goal.txt`, `continue.md`, `STATE.md`, `PLAN.md`),
- the last tools that were used,
- the last sayings of the person and of the program, twelve at most, long ones cut,
- the path of the file with the whole record, to be searched when something is missing.

Claude is told fewer of the last sayings, as when a conversation goes on by itself: its folder is the same and holds the work.

It says too what became of the background work. What Claude runs in the program that stays goes on. Where a new program was started, a command of Codex has ended with the old one; one of Claude or agy may still run, and the new context is told to look at it before it starts anything again; sub-agents and waits have ended. If a turn was cut, the program goes on with the last request. Otherwise Claude waits for your next message, and the others say in three lines where the work stands and wait.

A hand-over is only as good as what is written down: before Exit and Continue, let the session write its state into `STATE.md` or `continue.md`.

**What Lico holds goes over (since M36-P01).** Messages that wait, answers that the session owes to others and replies that were held back for it come after the hand-over, in their order. So does what is written, asked or answered on the Dashboard while the new program starts. A `/compact` that waits is dropped, with a line in the record: an empty context needs none. A picture is refused as busy during the change; send it again after it. When Lico is updated in that moment, it waits up to twelve seconds for the change.

If the new program does not start, the session goes on in its earlier conversation, with its goal and all that waits. If that cannot be started either, the session is closed on it, and opening it again brings everything back. If you close the session while the new program starts, it stays closed, and what waited is in the record only. A second reset in that time is refused as busy.

**In another program** the new session has the name, the folder and the permission mode of the earlier one, and the default model, effort and account of its program. The earlier session ends only when the new one is there; before that nothing of it changes. It goes on taking messages until then, and the new one is not in the list yet. If you close or delete the earlier one meanwhile, the new one does not begin. Messages that wait, owed answers, open calls and what waits for your approval go with it to the new session. What it asked on the Dashboard and is not finished belongs to the new session. A local LLM asks for the server and the model first, and gets fewer turns when it holds little. A pinned Bot goes on in its own program only.

**A session without a name** gets one: the project of its folder, and what you write before or behind the names of at least two other projects.

## Which context answered

The tab keeps its name, and the contexts of a session are told apart by a number, from 0 up (since M33-P59).

| Where | What it says |
|---|---|
| The light green line in the conversation | `[new context] #24 / Claude / ...`: context 24 begins here |
| The box on a tab or a chat card | `Context #24, Claude, Main, claude-opus-5-6, since 02:08`, and under it the ones before, the newest first |
| The word search, and `lico find` | the number and the model of the context the words were said in |

A new context begins with Exit and Continue, when a session goes on in another program (which goes on counting), with another account, with a `/clear` that you type in Claude, and when Claude carries out a plan in an empty conversation. **Compact begins none**, and a change that fails counts nothing. A session that was there before this version was counted once from its record; its old lines stay as they were written, without a number. Where it is not sure which context a conversation was, nothing is said. A session whose old record is not whole has no numbers at all.

## The programs

| Program | Compact | While a turn runs |
|---|---|---|
| Claude Code | its own `/compact` | waits for the end of the turn |
| Codex | `thread/compact/start` | waits for the end of the turn |
| agy | its own `/compact`; `[compacted]` only when agy wrote that it was done, else `[not compacted]`; the new size is known with the next answer (`--` until then) | waits for the end of the turn, and for your answer to an open question |

## A decision that waits

Lico never wakes a session over the limit by itself, and never sends it `/compact` by itself. (A session whose program compacts by itself is not over the limit.) When a decision card of such a session is answered, the answer waits until the session was shortened or renewed.

## Changing the limits

`memory.json` in the state folder, for the owner only:

```json
{"context_limit": 300000, "context_warn": 240000, "limit_mb": 500, "warn_mb": 400}
```

Without `context_warn`, four fifths of the limit count.

## By command

| What | Command | Operation |
|---|---|---|
| Exit and Continue | `lico session renew ID` | `session.renew` |
| Continue in another program | `lico session renew ID codex` (`claude`, `agy`) | `session.renew` with `kind` |
| Exit | `lico session close ID` | `session.close` |
| Compact | `lico session send ID /compact` | `input` |
| Open again | `lico session resume ID` | `session.resume` |
