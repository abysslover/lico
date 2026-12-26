# Ending and restarting a session (세션 종료 및 재시작)

Version: 1.2.0

This page is kept up to date. It says what the two marks of a session mean, what the ways to end or shorten a session do, and when to take which.

## The two marks

| Mark | Says | Colours | What to do |
|---|---|---|---|
| Square (left) | **Ctx**: how much the conversation holds, what the program sends to the model with each request | green; orange from 240k tokens; **red from 300k**, or the point where the program compacts by itself | red asks for an action: shorten or renew the session |
| Disc (right) | the memory of the session's processes | green; orange from 400 MB; red from 500 MB | nothing: heavy work takes memory. It is information, and nothing is closed for it |

The line under the conversation says the same as `Ctx: 25% (251k/1.00M)`, in the colour of the square. The colour follows **the tokens in use, not the percentage**: a model with a window of a million is red at 300k too. For a model with a small window, 70 and 90 percent of the window count when they are less.

## Where the program compacts by itself

Claude Code can shorten a conversation by itself (`autoCompactEnabled` and `autoCompactWindow` in its `settings.json`). When you set that, Lico asks nothing: the square follows that point, and the line says `Ctx: 23% (230k/1.00M), compacts itself at 267k`. A window of 300,000 compacts at 267,000. A session of an account of Lico gets your own two values, unless the account has its own.

agy, Codex, and Claude Code without that setting follow the limit of 300k.

## The ways

When the session in front is red and nothing else is open or typed, Lico asks once. The same dialog opens at any time with the right mouse button in the chat, **Reset session...** (세션 초기화...), and with a click on the square or on `Ctx:`.

| Way | Key | The conversation | The program and its background work | Take it when |
|---|---|---|---|---|
| **Compact** | `C` | goes on, shortened to its gist | **lives on** | something runs or is waited for that cannot be started again |
| **Exit and Continue** | `E` | a new, empty context that begins with a hand-over of the one before | ends, and a new program starts | nothing runs in the background: the cleanest way to go on |
| **Continue in** Claude, Codex, agy or a local LLM | `1` `2` `3` | a new session of the same name and folder, which begins with the hand-over | end; the new session takes the place of the tab | another program shall do the rest |
| **Exit** | `X` | ends; it stays in Chats and can be opened again | ends | the work is done, or you go on later |
| **Not now** | `N` | unchanged | unchanged | you decide later |

A compaction asked for during a turn waits for its end. The line says `compacts after this turn`, then `compacting`, and Lico does not ask again. When Lico is updated in between, it is sent again.

**Why Compact exists.** A background process, a sub-agent or an answer that a session waits for belongs to the running program. A restart ends it, and it cannot be brought back. Compact is the one way that keeps it. In every other case Exit and Continue gives the better context.

## What Exit and Continue hands over

The session keeps its tab, name, folder, account and model. The new context begins with:

- the time, the name of the session, its folder, and how many tokens the earlier conversation held,
- the documents that are in the folder (`AGENTS.md`, `CLAUDE.md`, `README.md`), and the beginning of the ones that say where the work stands (`goal.txt`, `continue.md`, `STATE.md`, `PLAN.md`),
- the last tools that were used,
- the last sayings of the person and of the program, twelve at most, long ones cut,
- the path of the file with the whole record, to be searched when something is missing.

It says too that all background work has ended. If a turn was cut, the program goes on with the last request; otherwise it says in three lines where the work stands and waits.

A hand-over is only as good as what is written down: before Exit and Continue, let the session write its state into `STATE.md` or `continue.md`.

If the new program does not start, the session is left closed on its earlier conversation, and opening it again brings that back.

**In another program** the new session has the name, the folder and the permission mode of the earlier one, and the default model, effort and account of its program. The earlier session ends only when the new one has been told; before that nothing of it changes. What it asked on the Dashboard and is not finished belongs to the new session. A local LLM asks for the server and the model first, and gets fewer turns when it holds little. A pinned Bot goes on in its own program only.

**A session without a name** gets one: the project of its folder, and what you write before or behind the names of at least two other projects.

## The programs

| Program | Compact | While a turn runs |
|---|---|---|
| Claude Code | its own `/compact` | waits for the end of the turn |
| Codex | `thread/compact/start` | waits for the end of the turn |
| agy | its own `/compact`; the new size is known with the next answer (`--` until then) | waits for the end of the turn |

## A decision that waits

Lico never wakes a session over the limit by itself, and never shortens one by itself. (A session whose program compacts by itself is not over the limit.) When a decision card of such a session is answered, the answer waits until the session was shortened or renewed.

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
