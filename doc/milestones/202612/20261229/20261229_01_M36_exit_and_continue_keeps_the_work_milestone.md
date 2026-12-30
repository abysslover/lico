# M36 - Exit and Continue Keeps the Work

- Status: in progress (P01 is installed as `dbadbcc3`; P02 and P08 are built and not installed; P03 is next)
- Version: 1.0.0
- Project: Lico
- Updated: 2026-12-29
- Follows: M35
- Asked for: the owner's words of 2026-12-29: the next milestone of Exit and Continue empties only the context of the main session, without losing the work the session keeps going, in all of claude, agy and codex.
- Not approved with it: a move to `main`, a push to GitHub, a release, a session of the real programs that costs tokens beyond the check of P10.
- Decisions: section 11, cards 57 to 61 of the Dashboard, decided automatically on 2026-12-29 while the owner was away. The owner may still change each of them.

Only P01, P02, P05 and P08 are built. Written 2026-12-29 against the tree `1f40c73a` (M33-P58).
Programs: Claude Code 2.1.358, codex 0.180.0 (model gpt-6.2-sol), agy 1.6.5. All were run with a private empty home, a fake key and a stand-in model.

Marks: **[M]** measured with the real program. **[R]** read in the code of Lico. **[N]** not measured, or only inferred.

Goal: Exit and Continue empties the context of the main conversation and ends nothing else.

## 1. The answer in short

- **claude**: the same program, `/clear` with `priority: now`. A turn that runs is first ended between two steps, as the automatic cut does it today.
- **codex**: the same program, a second thread. The first thread stays open and holds what still runs.
- **agy**: the same program and the same conversation, `/compact`, then the hand-over as the next message. The context gets small (about 12,000 characters in the probes) but not empty. agy has no way to an empty context that keeps the work.
- One path in the host for the pressed and the automatic renewal. They differ only in who starts it.
- A new process only for a session that holds no work, for a session that is off, or when the person says yes to a list of what ends.
- Some work cannot be carried by any program: goals and timers after a restart, task lists, and the reach of codex to its old agents. Lico remembers these itself and gives them back or names them.

## 2. What the person sees

**The question (Reset session...).** For claude and codex:

> Exit and Continue: The conversation goes on in an empty context and is told the last turns. What runs goes on: 2 commands, 1 sub-agent, 1 timer.

For agy: "...goes on in a short context...". When a turn runs, one more sentence: "The step that runs is finished first." The words "ends with it" stay only for Exit, for "Continue in ..." and for a session of a local model.

**While it runs.** The window does not stand still. `session.renew` answers at once, and the row of the session says what is waited for:

| State | Line |
|---|---|
| a step runs | `goes on after this step: cargo test` |
| a question is open in the main conversation | `goes on after your answer` |
| the context is being emptied | `new context` |

While it waits there are two buttons. **Now** does not wait; it says first what is cut (section 7). **Keep** takes the renewal back, and the work goes on as it was. Messages written meanwhile are shown as waiting and go to the new context, in their order.

**After it.** The light green line `[new context]` as today. The list of background work is the same as before. No turn is spent when nothing was cut: this is new for the pressed way, which today makes the program write three lines. When a turn was cut or a goal is active, the work goes on at once.

**Near the limit.** The same, without a question. agy no longer has to wait for the end of its background work.

Today the dialog recommends Compact while something runs. With this milestone the reason is gone: it recommends Exit and Continue always (card 60).

## 3. The one path

One function in `src/host/hostd/src/ipc/renewed.rs` replaces the two bodies of `begin` and `by_itself` for a running session. The field `Session::renewing` holds the state (since P01 it says that a change was asked for and is not over). It replaces the guesses from `going_on`, `begins_anew` and `Step`.

1. **Ask.** Set `renewing`. From now on inputs wait in Lico (`going_on`). Settle nothing: `peer_turn`, `waiting`, approvals and the work lists are not touched.
2. **Stop gently.** Let the running step end, not the work (section 4). Skipped when no turn runs. The end of this turn is Lico's own: no `[turn stopped]`, no notice, no answer to another session, no command marked `quiet`.
3. **Read.** Only now make the hand-over, so that it knows the last step. Write it to disk before anything is emptied (`smooth::keep`, as today).
4. **Empty.** One call of the program port, `begin_anew`. It ends with a sure sign from the program, never with a time that has passed.
5. **Give.** In this order: the hand-over, what came during steps 3 and 4, the goal, the messages that wait, and "go on" if a turn was cut and nothing else begins a turn.
6. **Free.** Clear `renewing`, save, remove the file of the hand-over when a turn has used it (as today).

Rules of the path:

- **Words** are the short ones of M33-P57 (`recent`, 4,000 tokens) for both ways. New in them, one line each and only when it is there: the running work with id and output file; work that ended since the last finished turn; the tool calls of the last step with the end of their results; the goal; timers; open tasks; the plan file; answers owed to other sessions.
- **Answers owed** stay in `peer_turn`. The words are given with `wait` and `hand_over`, not with `send_led`, because `dispatch` calls `peer_turn.at_rest()` when nothing waits and that wipes the debt [R].
- **Messages the program already has but has not read** are taken back first and wait in Lico.
- **An emptying that does not answer** is not taken for failed. Today `link.anew` stays set and every later one answers `busy`, while a late `/clear` can still act with its hand-over file already removed [R]. New: the file stays, the state stays, the row says so, and the late sign still finishes the job.
- **What failed** leaves the session in its old conversation with all its work, and the waiting messages go there.
- **A new build of the host** waits for steps 3 to 5 (`become_it` counts them like `DOORS`). In step 1 or 2 it takes `renewing` along (`session/handed.rs`), and the new build goes on from there.

`smooth::rests` then needs less: background work, waiting messages, an owed answer, a chosen model and an active goal no longer block. What still blocks: no running program, no conversation, a compaction that runs, a question of the **main** conversation, a model that is being chosen. Questions of sub-agents, and Lico's own requests in the same list, no longer block. Each block is lifted in the phase that solves it, not before.

## 4. How each program is emptied

### 4.1 claude

**Stop gently** (a turn runs):

1. For each message Lico gave that the program has not read: `cancel_async_message` with its uuid. `cancelled: true` puts it back into the waiting list; otherwise the running turn has it, and the hand-over names it as not answered.
   Needed: without it, the program begins a turn with that message in the OLD conversation right after the stop, and the message is lost. With it, it is not **[M: `design/c1.waits.out`, `c1.back.out`]**.
2. For each foreground call that has a `task_started` with `is_backgrounded: false` and is not of a sub-agent: `background_tasks` with its `tool_use_id`. The same for each one that begins until the turn ends. Commands and foreground agents live on **[M]**. The event comes 2 to 4 s after a command began; before that the request does nothing **[M]**.
3. The answer to the next `PostToolBatch` hook of the main conversation is `continue: false`. The turn ends with `hook_stopped`, and nothing is killed **[M]**. This is the cut of M33-P41 with another reason (`claude/between.rs`). An MCP call is simply waited for and its result is kept.
4. A turn that calls no more tools ends by itself. For a goal that goes round without tools, a `Stop` hook answers `continue: false` **[M]**. This is done only while a goal is active and a renewal waits.

Never send `interrupt`. It kills all sub-agents and workflows, also when no turn runs **[M]**.

**Empty**, in one breath:

```
user  /clear                                priority: now
user  <the hand-over>   shouldQuery: false  priority: now
user  /goal <condition>                     (only when a goal is active)
```

- The hand-over stands first in the new conversation, in all rounds **[M]**. With a goal, one turn begins that has both, and the end of a moved command came to the new conversation **[M: `design/c1.goal.out`]**.
- `priority: now` is needed also at rest. With the plain `/clear` of today, a turn that begins just before it swallows the hand-over, and Lico takes the emptying for failed **[M, R]**.
- **Sign:** `conversation_reset` with the uuid of our `/clear`. The number of the new conversation comes from `init`; the one in `conversation_reset` is wrong **[M]**.
- A turn that began in between ends with `aborted_...` just before the reset **[M]**. The host must know this end as its own. What that turn was given (the end of a task, a message) is told to the new conversation as an ordinary message after the reset. This replaces today's second and third emptying **[N for this combination]**.
- Before `/clear`, send `apply_flag_settings` with the skill settings a new start would give **[M: the skill text is gone after `/clear`]**.
- Do not leave `settings.model` pinned: today the in-place branch calls `keep_model` and never puts the person's choice back **[R]**.

**A new process** is used only by the rule in section 6.

### 4.2 codex

One way only: the second thread. `thread/revert` is not used. It ends the commands of the thread, destroys agent results that wait unread, refuses older ("legacy") threads **[M]**, and leaves Lico reading the old record file **[R]**.

**First a repair.** The host does not look at `threadId` **[R]**. The end of any sub-agent's turn therefore counts as the end of the main turn: it closes an owed answer and marks the session idle. This is a fault of today. Every message must be sorted: the main thread, a holder, an agent, unknown.

**Stop gently** (a turn runs):

1. If a goal is active: `thread/goal/set` with `paused`, marked as Lico's own. This stops only the next turn; the running one works on to its end **[M]**.
2. `turn/steer` with a short word: finish the step, leave running commands running, say in eight lines how the work stands, end the turn. The words count as given only when their `userMessage` item is heard.
3. Wait for `turn/completed` of the main thread.

Do not send `turn/interrupt` by itself. It loses the rest of a script, a running MCP call, `clock.sleep`, and words steered just before it **[M]**. It is sent only for **Now**. **[N]**: whether a real model ends its turn soon when asked.

**Empty:**

1. `thread/backgroundTerminals/list` on the old thread; the agents at work from the host's own list.
2. `thread/start` (4 to 20 ms **[M]**) with `thread_unload_delay_secs` of a few seconds, for the day this thread is closed. **Sign:** its answer with the new thread id.
3. The old thread becomes a **holder**. Its commands and agents go on **[M]**.
4. The hand-over goes with the first message, as today. If a turn was cut or a goal is active, it is sent at once with `turn/start`.
5. Then the goal: `thread/goal/set` in the new thread, active, with the budget that is **left**. The counts begin at 0 **[M]**. Words first and goal second, because an active goal begins a turn at once **[M]**.

**What a holder does.** The end of a command is told to the new thread, as today. The final answer of an agent reaches the client in plain text **[M]**; the host writes it to disk at once and tells it to the new thread. An agent's question can still be answered **[M]**. Answers of agents that ended before the renewal are named in the hand-over, since the old thread may not have read them.

**What the new thread cannot do:** write to an old command, or give an old agent work **[M]**. A small command `lico work list | read | stop` lets it see and stop them, in the holder's name and without a model call. The calls for commands, and an interrupt of an agent, work **[M]**.

**Closing a holder:** `thread/unsubscribe`, only when it has no command, no agent, no turn and nothing untold. Never `thread/archive`: it ends the work **[M]**. Several renewals leave several holders; they cost memory only, about 5 MB for 1 MB of text **[M]**.

### 4.3 agy

`session/new` beside the old conversation is not used. The work would live, but the new conversation could not see or stop it, and each end of a work would cost a request with the whole old context **[M]**.

**Stop gently:** nothing is stopped. `/compact` waits for a step that runs and is taken into an open turn; background commands, timers, cron, sub-agents and swarm workers live on **[M]**. Two things must be answered first:

- an open permission question: agy refuses the prompt, nothing is lost **[M]**;
- an open `ask_question`: agy takes `/compact` as the **answer** **[M]**. Sign: the prompt was answered while the tool call `Run ask_question` is still `pending` **[M: `check_agy/k4.form.out`]**.

**Empty:**

1. Send alone, into the open turn: `/compact The summary may be one line: "Continued by Lico". Do nothing after it: the next message is from Lico.` Long words must not stand here: with long requests before it, 8,000 characters were cut to about 1,000 **[M]**.
2. **Sign:** a new step of type `CHECKPOINT` in `brain/<id>/.system_generated/logs/transcript.jsonl`. It was on disk before the first request of the new context **[M: `design/a1.ok.out`]**. The end of the `/compact` prompt is **no** sign: it says `end_turn` also when the summary failed, and with work running it may come much later **[M]**.
3. On the sign, make the hand-over and send it as the next prompt. An 8 KB one stood whole in the new context, the command went on, and its end was told there **[M: same run]**. When nothing runs, it waits for the next message and spends no turn.
4. Then the waiting messages.

**Failure:** the message `agent executor error: ... context summarization` and no `CHECKPOINT` **[M: `design/a1.fail.out`]**. The context is as before and all work runs. The row says "the context could not be shortened"; the automatic way tries again after the next turn. Today's plain Compact writes `[compacted]` here although nothing happened **[R]**; the same sign repairs it.

**What is left in the context:** the last ten requests of the person (about 10 KB at most), the summary, the running work, and the paths of the logs. So the hand-over must say that those old requests are done unless it says otherwise. The first request after the compaction goes out before the hand-over arrives; in the probe the stand-in began an old request again there **[M, but it only matches words]**. That is why step 1 says "do nothing".

Model, effort, mode, MCP servers and `/goal` stay **[M]**.

**When nothing at all runs**, agy starts a new process as today, because only that gives an empty context. "Nothing" now also means: no worker or sub-agent that still lives, no timer, no daemon, no goal. Whether Lico can see a daemon from outside is **[N]**; until it is known, a daemon seen to start counts as running.

## 5. What happens to each thing

"Stays" means: the same process goes on with it and its end reaches the new context.

| Thing | claude | codex | agy |
|---|---|---|---|
| Background commands, `lico wait` | stays [M] | stays in the holder [M] | stays [M] |
| Command of the running step | moved to the background, stays [M] | the turn ends first; what still runs stays | the step ends first [M] |
| Sub-agents | stays; can be written to by id [M] | stays; result told by Lico; no new tasks | stays [M] |
| Workflows, swarm workers | workflow stays [M] | none known | stays; the board too [M] |
| Monitors | stays [M] | none known | none known |
| Timers, cron, wake-ups | stays [M] | `clock.sleep` lives in the turn: waited for | stays [M] |
| Goal | set again after the hand-over; its turn count begins anew | set again with the budget left | stays [M] |
| Task list | stays when `CLAUDE_CODE_TASK_LIST_ID` is set at the start [M]; else told | told [N: not probed] | lost by agy [M]; told from Lico's record |
| Messages that wait | wait in Lico, delivered after | same | same |
| Messages half taken | taken back [M] | kept until heard | in Lico's queue |
| Answers owed to other sessions | stay owed | stay owed | stay owed; one that rests has answered already |
| Replies held back for this session | delivered after | same | same |
| Permission question, main | answered first | answered first | answered first |
| Permission question, sub-agent | stays open [M] | stays open [M] | answered first (agy refuses) [M] |
| Dashboard cards | stay | stay; open questions of the program itself are named | stay |
| Mode | stays [M] | sent with each turn | stays [M] |
| Model, effort | stays [M] | sent with each turn | stays [M] |
| Plan mode | stays, with a new plan file; the old path is told [M] | [N] | [N] |
| Worktree | stays; a `cd` of the shell does not [M] | same folder | [N] |
| MCP servers, virtual display, tool key | stay | stay; one server process in the probe [M] | stay |

Two things need a home in Lico, because the programs lose them later:

- **Timers of claude.** They live over `/clear`. But at the next start of the program with `--resume` the new conversation has none, and a `ScheduleWakeup` never comes back **[M]**. This already happens today after an automatic emptying. The host keeps its own list, from the calls `CronCreate`, `CronDelete` and `ScheduleWakeup` and from the `session_crons` of a `Stop` hook. After any start it tells the program: call `CronList`, and set what is missing.
- **Agent results of codex.** Written to disk when they come, removed when told.

`CLAUDE_CODE_TASK_LIST_ID` is set to a name made from the Lico session. Side effects **[M]**: sub-agents write into the same list, and the shell inherits the variable. The list is deleted with the session.

## 6. When a new process is used

A program that runs takes up some changes with `/clear`: new skills, `CLAUDE.md`, `settings.json`, skill switches **[M, claude]**. Only a new process takes up: a new version, its environment, its start arguments **[N, by the nature of processes]**, and the switch for claude.ai connectors (written so in the plan of M33-P58).

The rule, one function `needs_a_new_process(session)`:

1. At each start Lico notes the version of the program and a hash of its arguments and environment.
2. When a renewal comes and one of the two differs from what a start would give now, look at what the session holds.
3. **It holds nothing** (no work, no timer, no goal, no running virtual display): the new process starts. The restart path of today, repaired by P01.
4. **It holds something:** stay in the program. The row says `new version waits: 2 commands run`. Every later renewal asks again.
5. **The person can force it:** "Start the program again" lists by name what ends, and asks.

An update alone never ends work. For a session with a lasting timer the line stays until the person decides.

**Every restart that is left must tell the truth.** Commands of claude and agy survive the kill of the program as orphans; only those of codex end **[M]**. Today the new context is told that they ended and shall be started again, so work can run twice **[R]**. New: a restart the person asked for ends the process groups of that work, found before the kill. After a crash the words say "may still run: look first".

## 7. What cannot be kept, and what the person is told

| Case | What is lost | Words |
|---|---|---|
| **Now** in claude while an MCP call runs | its result; the tool may have done its work [M] | "The result of `<tool>` is dropped. It may already have acted." The new context is told the same |
| **Now** in codex | the rest of a script, a running MCP call, a sleep [M] | named one by one; the new context is told what it waited for |
| codex, always | writing to an old command; new tasks for an old agent; what an agent wrote to its parent before its end | "Old sub-agents finish their task and report. They take no new ones." |
| agy, always | an empty context; the step list of the model | "goes on in a short context" |
| claude, a moved command | it may be stopped after 30 minutes. The program says so [N] | in the hand-over |
| claude, a stopped workflow | `resumeFromRunId` does not find it in the new conversation [M] | the hand-over names the old folder |
| Crash, reboot, Exit | all work in the process | the hand-over names it as ended, or as "may still run" |
| Local model | works as today; it has no background work | as today |
| "Continue in ..." another program | all work of the old program | the list of what ends, as today |

## 8. Phases

Each can be installed and looked at alone. New rules get a stage test with the stand-in programs. Every new way is added to `one_conversation.rs`, and that test is not loosened. New probes are TypeScript or shell.

**P01 - Nothing that Lico holds is lost.** No change of the way yet.
- Do not clear `waiting`: deliver it after the start. Keep `peer_turn` over a pressed renewal. Messages, replies and notices during a renewal wait. For "Continue in ...", waiting messages and held replies go to the new session. Pass agy's effort in `choose_again`. Say the truth about orphans. A new host build waits for a renewal.
- Files: `hostd/src/ipc/renewed.rs`, `hostd/src/renew.rs`, `components/calls/src/{input.rs,continuation/handoff.rs}`, `components/core/src/session/handed.rs`.
- Tests in `goes_on/here.rs`: a message that waits, an owed answer, a held reply and a message written meanwhile, each over a pressed renewal; a new build in the middle.
- Look: press it while another session waits for an answer; the answer comes.

**P02 - claude at rest stays in its program.**
- `renewing`, steps 3 to 6 of the path. Always in place for claude, pressed and automatic. `priority: now`; its own aborted end; late signs; the model choice put back.
- Files: `renewed.rs`, `ipc/smooth.rs`, `hostd/src/claude.rs`, `claude/{anew,served}.rs`, `components/core/src/session.rs`, `continuation/smooth.rs`.
- Tests: `here.rs` (expectations with `generation + 1` change on purpose; the test where no new program starts needs a new cause), `tests/stage/src/stand_in/claude.rs` (priority, a turn that begins just before).
- Look: start a command and a timer, press, see both end in the new context.

**P03 - claude in the middle of a turn.**
- Stop gently, take back messages, **Now** and **Keep**, the row that says what is waited for. Correct the comment of `interrupt`.
- Files: `claude/between.rs`, `claude.rs` (`make_way` with an id), `gui/ctxask.rs`, the row of the session, `lang/ko.txt`.
- Tests: `here.rs` and `programs/claude_hears.rs`: a foreground command, a foreground agent, an MCP call, a waiting message, an open question of the main conversation and one of an agent.

**P04 - What `/clear` drops.**
- Goal, task list, timers (also after every `--resume`), plan file, work that ended last, skill switches.
- Files: `claude.rs`, a new `claude/keeps.rs`, `handoff.rs`, `components/core/src/session.rs`, the registry.
- Tests: goal goes on; the list is the same; a timer is named after a restart.

**P05 - codex knows its threads.** A repair of today, useful alone. Built, not installed: `20261229_13_M36-P05_codex_knows_its_threads_plan.md`.
- Sort by `threadId`. Follow agents, count them as work, write their answers to disk.
- Files: `hostd/src/codex.rs`, new `codex/{threads,messages}.rs`, `agent_answers.rs`, `codex/{left_running,after_turn,served,anew}.rs`, `components/host-guard/src/tokens.rs`.
- Tests: `programs/codex_turns.rs`: the end of an agent's turn does not end the main turn and does not answer another session. The stand-in codex learns agents.
- For P06: `Whose::Holder` is the place of a holder. An answer of an agent that ended before the renewal is told to the new conversation, so the hand-over need not hold it. Words of the person that were put into a turn just before it was stopped are lost in the program; the sign is the missing `userMessage` item (`codex/after_turn.rs`, `heard`).

**P06 - codex stays in its program, pressed and automatic.**
- Holders, closing them, hand-over then goal with the budget left, renewal with an active goal, stop gently by steer, open questions named. A command that ended while over the limit is told after the renewal.
- Files: `codex/anew.rs`, `codex/goal.rs`, `components/offered/src/goal.rs`, `renewed.rs`, `continuation/smooth.rs`.
- Tests: two renewals with one command from before the first; an agent that ends after the renewal; a goal that works in one thread only; steered words that were not heard.

**P07 - `lico work list | read | stop`** for the holders of codex.
- Files: `components/cli/src`, `hostd/src/ipc`, `codex/threads.rs`. Tests in `tests/stage/tests/all/cli`.

**P08 - agy goes on in its conversation.** Built, not installed: `20261230_04_M36-P08_agy_goes_on_in_its_conversation_plan.md`.
- `/compact` joins an open turn; the sign from `transcript.jsonl`; the hand-over behind it; failure said truly, also for plain Compact; `ask_question` blocks; near the limit with work running. While `renewing`, the joined prompt settles no owed answer.
- Files: `components/agy/src/{conn,lib,shorter,sign,lives}.rs`, `components/{agy-store,driver}`, `components/calls/src/{input,continuation}`, `hostd/src/agy/mod.rs`, `hostd/src/ipc/{smooth_late,renewed/shorter,renewed/shorter_tests}.rs`, `gui/{ctxask,row}.rs`.
- Tests: `components/agy/src/tests/shorter.rs`, `components/agy/tests/between.rs`, `goes_on/{shorter,one_conversation}.rs`; the stand-in agy writes `CHECKPOINT`, fails on request, and takes a prompt for the answer while a question is open.
- Open: a try with one real session (risk 3), and a session on another computer (risk 4), whose transcript is not read there: it is refused, and nothing is asked of agy.

**P09 - A new process by rule** (section 6): version and start hash, the line in the row, "Start the program again", ending orphans.
- Files: `hostd/src/lifecycle.rs`, `renewed.rs`, `components/procs`, `ctxask.rs`.
- Tests: a changed version with and without work; no command runs twice.

**P10 - The real programs and the words.**
- The facts of this design as a check by hand beside `cargo drift check` (`tests/stage/src/drift.rs`): `priority: now`, the order after `/clear`, `hook_stopped`, holders, `CHECKPOINT`. To be run after each update of a program.
- One real session of each program with command, agent and goal, on the owner's yes. Runbook `doc/runbooks/session_exit_and_restart.md`, help of `lico session renew`.

Window words for a program change in the phase that changes its way, so the dialog never promises more than is installed.

Order: P01 to P04 serve most sessions first. P05 and P08 depend only on P01 and P02, so they can move forward if codex or agy matters more.

## 9. Risks

1. **`priority: now` is not documented** as far as seen. A new version may drop it. The check of P10 finds it; without the sign `conversation_reset` the session stays as it is.
2. **Gentle stops can take long:** a long MCP call, a codex turn that does not listen, a sleep of hours. That is why the row says what is waited for, and why there is **Now**. Near the limit the program may compact by itself first; in codex that keeps the work **[M]**.
3. **Real models were not seen.** Whether agy writes one line and then does nothing, and whether codex ends its turn when steered, is **[N]**. If agy does not obey, the context is larger but no work is lost; an old request begun again would be the worse case. Try it with one real session before P08 is called done.
4. **The sign of agy is a file of its own store.** Its form may change, and for a session on another computer Lico must be able to read it there **[N]**. Second sign to try: the token count that falls.
5. **Doing something twice.** A tool that acted while its result was lost. The hand-over names the last calls with their results, and **Now** says it.
6. **Tests that hold today's way** change on purpose (`here.rs`, `memory_guard.rs`, the unit test in `smooth.rs`). Each change is named in its phase plan.
7. **Programs live longer.** They give memory back and take updates later. Section 6 is the answer; a session that never rests keeps its old version.
8. **A lost holder.** A crash of codex ends the holder and all it holds. Only results already written are safe.
9. **Real sign-ins** may behave otherwise: connectors, feature switches, encrypted agent messages in codex **[N]**.

## 10. Not part of it, but found

- The person's **Stop** in claude also kills all sub-agents and workflows **[M]**. Card 61: it becomes gentle, built with P03.
- codex already goes on by itself today while its sub-agents work; their results then stay in the old thread, told to nobody **[R]**. P05 and P06 mend it.

## 11. Decisions (cards 57 to 61, all A, decided automatically on 2026-12-29)

| Card | Decided | Not approved with it |
|---|---|---|
| 57 | agy: with work running, a short context that keeps all of it; with none, a new program and an empty context | `main`, GitHub, a release |
| 58 | A question that is open in the main conversation is waited for, and the row of the session says so | Lico answers a question itself |
| 59 | A pressed renewal at rest begins no turn; the hand-over is read with the next message | a longer hand-over |
| 60 | The dialog recommends Exit and Continue also while work runs, for each program from the phase on that keeps its work | taking the Compact button away |
| 61 | Stop in claude ends only the turn of the main conversation, a second press ends everything (built with P03) | a change of Exit |

Probes: `private/keep_work_m36/` (not in git; one folder for each program and each check), and its folder `design` (`a1.ts` agy, `c1.ts` claude) for what was measured for this design.
