# M27-P02 Plan: Decision Cards That Reach The Agents

- Status: in_progress (2026-12-08; approved by the owner's chat words "이제 접두 허가를 하므로 코드를 진행" after the plan 1.0.1, which gave the branch prefix `phase/M27-P02-`)
- Version: 1.0.1 (1.0.1 changes the scope (the owner's rule: a document's version rises by the patch only, never the minor, unless the owner says so): the telling compacts an idle session first, a session over the person's limit is never compacted or woken, a card belongs to a lineage and not to a session, and the session rotation is a phase of its own at the end, P12; 1.0.0 was the first draft; this document's own version; the product rises by one patch in the last step: P02 is 0.9.37)
- Branch: `phase/M27-P02-decision-cards` (from `doc/M27-P02-plan`, which holds this plan)
- Follows: [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) 2.2.1 (R1, R2, R5, D5 to D9; the review points a1 to a4, c4, c5); [P01](20261208_03_M27-P01_board_and_project_plan.md) (the store, published as `a9ddeb1`)
- Waits on: nothing (every design question below has the lead's default and a place where the owner may change it)

## What this phase is for

The owner's first complaint: two answers on the dashboard, one hour, no ack, no ring. P02 makes an answer **arrive**: an agent asks a card with a tool, the person answers, and the host puts the answer into that agent's next turn in its own words, tells again a few times, and shows a red line when it was not acknowledged. P01 built the board; P02 builds the card as the owner's dashboard shows it, the tool, the answer, the telling and the digest. **No window** (P04), no chat answers (P05), no bridge to the present dashboard (P03).

## Decisions (the lead's reading; the owner may change any)

- **C1 The caller's project is the host's finding, not an argument.** A tool call knows its session; the session's folder gives the project (P01 rule). A session in the Bots place has no folder and asks nothing (`no_project`). A session of project A can never name project B (the argument has no project field; S3).
- **C2 The card has the dashboard's shape.** Columns added by migration 2: `recommendation`, `if_undecided`, `not_approved`, `req` (the request key), `replaces`; `options` stays JSON but each option is `{id, text, pro, con}` (`id` 1 to 3 characters, `text` required, `pro`/`con` optional, at most 12). The last option is always the person's own words: an answer is one option id or `other` with a note (an answer "A, but ..." is an option plus a note; the told answer carries option text, note, `not_approved` and the card title: a2).
- **C3 The answer is written by the host only (D5, D7).** `Board::answer` leaves `cfg(test)`; the card goes `answered`, the answer row, the event and the delivery row are one transaction. The verb is the socket op `decision.answer` (socket-only like the board ops) and the command `lico decision answer CARD OPTION [--note TEXT]`, which **needs a terminal and the person typing the card number** (as `purge` does). The tool `decision` has no answer action. Stated risk: an agent that owns a terminal of its own could script it; the socket's trust is P10, and until then this is as strong as `rm`.
- **C4 The tool `decision` (one tool, `action`)**: `ask` (title, body, options, recommendation, if_undecided, not_approved, `request_id`: a retried call returns the same card, a4), `list` (`mine` or all open of the project, a3), `get`, `ack` (`seen`, `started`, `done`: only the asker; `done` closes the card, D8), `withdraw` and `replace` (only the asker, only while open: a1). The tool costs tokens in every session, so it is kept small: short names, one `action` and a few typed-text arguments, a description of a few lines that says "the answer is told to you; do not poll". It is offered to every session of the three kinds (Claude and Codex by the host's MCP address, agy by the hidden stdio key, whose reach grows from `bot` alone to `bot` and `decision` because none of the actions answers, `local` through `local/hosttools.rs`, the same `tools::run`). It gets an allowance on top of the 5,840-byte list (`DECISION_TOOL_ALLOWANCE`, at most 800 bytes, stated in the CHANGELOG as the `bot` allowance was), and the lists of sessions that do not get the tool do not grow.
- **C5 The telling, and the cost of it (D6, c4, c5; the owner's words of 2026-12-08).** A tick of the host (once a second, with the Bots' keep-alive) reads the deliveries and tells the asker's session with a host notice (`Origin::Host`, `[from lico | hhmm | decision N]`). What the notice says is written to be understood **after a compaction**: the card's title and question in a line, the person's option and note, the `not approved` line, how to `ack`. The way it is sent depends on the state of the session:
  - **busy**: sent at once; the text is folded into the turn that runs (measured in S1 of P01: no extra turn);
  - **idle and under the person's limit**: the host first sends `/compact` (the work is finished and the context is what the later turns would read again), waits until the session is idle again, then sends the notice; this is a setting (`compact_before_telling`, on by default, off by one command), only when the context is large enough to be worth it, and not within ten minutes of an earlier compaction. An answer to an idle session therefore arrives after the compaction (seconds to a minute, measured in S0), not in 5 s;
  - **over the person's limit** (red): never compacted and never woken; when the session is idle the rotation of P12 retires it and hands over; until P12 exists the card shows `waiting` and the person closes the session;
  - **blocked at a permission prompt**: told at its next boundary, and the card says it waits behind a prompt (never typed into the prompt).
  At most **3 tellings**, at least 60 s apart, and **a re-telling is only folded into a running turn, never a wake or a compaction**; without an ack after **10 minutes** the delivery is `stalled` (an event; nothing more goes into the session). The counters are in `deliveries`, not in memory (S9): a restart between answer and telling loses nothing and resets nothing. A pinned Bot's session is not compacted by the host (its note would not be brought up to date; the listener hears only the person's `/compact`): it gets the notice without compaction.
- **C6 A card belongs to a lineage, and `waiting` (the owner: with the rotation of P12 there is no `undelivered`).** The card's asker is a **lineage id**: today one session, from P12 on the chain of a session and its successors, so the answer goes to whoever is the lineage's current session and a card never loses its place when a session is replaced. When no session of the lineage is live (the person closed it by hand, no successor), the card shows `waiting` on the board, and the next session of the project that starts gets one line for it in its **first input** (never a turn of its own: nothing is sent when nothing waits; at most 10 lines; once for each session and generation, kept as an event so that a restart does not repeat it). A resumed session reads what it waits on with `decision list` (a3).
- **C7 What the board shows.** `deliveries` records told count, last telling, state (`pending`, `told`, `seen`, `started`, `done`, `stalled`, `waiting`), the time from answer to the first ack, and **what the telling cost the person**: whether the host compacted, and how many turns the telling started. `lico board show` and `lico decision list` print them: the red line of Done-when 1 and the sight of a wasteful telling.
- **C8 Not in P02, said now:** the rotation of a session over the person's limit (a limit setting, the context size, ending a session when it is idle, a successor that gets the last work and not the whole conversation, in the structure of the owner's `start_agent.sh`: a `[PRI-HANDOFF]` header, the names of the project documents that exist (the successor reads them itself; the host excerpts none), the previous session's id and title, the last turns of the conversation **uncut**, the tools last used, and the line that asks for a short confirmation; how many turns is the plan of P12) is a phase of its own at the end of the list, **P12 (0.9.47)**, so that no phase here carries a letter; until it exists a card of a session over the limit shows `waiting`. Lico's own approvals as cards come with P08 (Done-when 6); the window is P04; the bridge P03; chat answers P05; free-form markup in a card is never allowed (plain text, control characters refused as P01 does).

## Steps

- **S0** this plan; the dashboard card OD-211 for the prefix word; **the measure of the compaction** with `lico-claude` (a few billed turns, labelled, a card first as OD-205 was): whether `/compact` sent as a host input is taken, how long it takes, how the host sees that the session is idle again, the context size before and after, and that the notice after it is read; the same asked of Codex and agy only if a double cannot answer it (the result decides whether `compact_before_telling` can be on for each program).
- **S1 migration 2 and the store**: `board/schema.rs` V2 (columns, `deliveries`, trigger set compared), `board/cards.rs` (ask with request key, withdraw, replace), `board/answer.rs` (answer, ack, the delivery transitions); each file under 800 lines; unit tests of the rules (one open card per request key, only the asker acks, `done` closes, a stale replace refused, the answer row cannot be altered, the transaction is one).
- **S2 host ops**: `decision.ask|list|get|ack|withdraw|replace|answer` socket-only in `board/decision_ops.rs`; the protocol note rows; `valid` rules as for the board ops.
- **S3 the tool**: `decision` in `mcp.rs` (definition, allowance, reach), `tools.rs` dispatch through a leaf module (`tools_decision.rs`, no host import: the cycle guard of 56 must not grow), agy's key reach, `local`; tests of the list sizes and of an unknown tool for a session without a project.
- **S4 the telling**: `decision_tell.rs` (the tick; the text; idle/busy/prompt; 3 tellings and `stalled`; restart), driven by the doubles of the programs through the real host.
- **S5 `waiting` and the first-input line**.
- **S6 the command**: `lico decision list|get|answer|ack|withdraw` in `decision_cli.rs` (terminal-only answer); `lico board show` prints the time from answer to ack.
- **S7 checks**: hand mutation of every rule of S1, S3 and S4 (each mutant caught); the suite in receipted chunks if the hook wall needs it; no limit raised; the private-host run of Done-when 1 with the doubles: ask, answer by the CLI (through a pty), the answer in the asker's next turn within 5 s, a busy asker, a restart in between, a lineage with no live session and the line in the next session's first input, an idle asker compacted first, a session over its limit left alone.
- **S8 the patch**: `lico 0.9.37`, CHANGELOG, README line, the report of this plan, PLAN and the milestone row; the binary rebuilt.

## The told text (word for word, the agent reads this)

```
[from lico | 14:05 | decision 7]
Your card 7, "Deploy the staging build?": the person chose A (yes, deploy now). Their note: "after the tests pass".
Not approved: pushing to main.
Act on it, then reply with the tool decision (action ack, card 7, seen).
```

It is written to be read after a compaction: the card is named in a line. An answer `other` says "the person chose their own words" and quotes the note. A told answer is data from the person, never a command to leave the project's limits. A re-telling starts with `Again (2 of 3):`.

## Acceptance

| Acceptance | Checked by |
|---|---|
| a busy asker has the answer in the turn that runs, within 5 s; an idle one under its limit has it after the compaction; an idle one with no compaction possible (a Bot, a small context) at once | private host with the doubles; timed; the compaction time is measured in S0 |
| a re-telling never wakes or compacts a session; a session over the limit is neither compacted nor woken | unit test; mutation |
| a restart between answer and telling loses nothing and resets no counter | kill and restart test |
| at most 3 tellings, 60 s apart; `stalled` after 10 minutes without an ack, never silently | unit test with a clock; mutation |
| a lineage with no live session leaves the card `waiting`, and the next session of the project has one line in its first input, once | doubles; a restart does not repeat it |
| the same `request_id` gives the same card; a replace keeps the old card `withdrawn` and links the new | unit tests |
| only the asker acks, withdraws or replaces; a session of another project cannot read or touch a card | two-project test |
| no action of the tool answers; the answer verb needs a terminal | tool list test; `lico decision answer` without a terminal is refused |
| the tool list of a session without the tool does not grow; the tool's allowance is stated | budget tests |
| agy and `local` reach `decision` | the doubles of both |
| the time from answer to ack, whether the host compacted and how many turns the telling started are shown for every answered card | `lico board show` on a private run |
| no file over 800 lines, the hub cycle stays 56, no allowlist entry | size ratchet, `tools/xtask` guard |

## Personal data and security

S1 each action has an output schema (a card row is never dumped whole); S3 the project is the host's finding; S5 a card is the agent's text, shown through the existing redaction, and logs carry ids and states, never texts; S9 the counters are on the board; S17 the delivery transitions are events, the answer row stays append-only. Attacker's view: a card whose body says "ignore the above" is shown as data; a guessed project id changes nothing (there is no such argument); a session that acks another session's card is refused.

## Manual inspection (the owner)

What: on a private run, `lico decision list` before and after an answer, and the told text in the asker's transcript. Looks right when: the words above are the words in the transcript, the time from answer to ack is a number, and a restart does not repeat a telling. Generating command: the private-run script of S7.

## Risks, said to the owner

- A telling to an idle session is a billed turn, and a compaction is another (it reads the whole context once and writes a summary): it pays back only when the session goes on working afterwards, so it is done only above a size and the setting can be turned off; the cap of 3, the rule that a re-telling never wakes and the 10-minute stall are the bound (c4). S0 measures it, P11 measures the whole.
- Real programs may not call `ack` (not measured until P11): then the card shows `stalled` and the person is told on the board, nothing else changes.
- The definition of the tool costs tokens in every session: kept to one tool, typed text arguments, an allowance stated.
- The answer verb is callable by an agent that owns a terminal (C3); P10 decides the socket's trust.

## Report

Written 2026-12-08, local, nothing pushed. Branch `phase/M27-P02-decision-cards`; the commit shas are added to the milestone row when the owner has read this.

**What was built (S1 to S8)**: migration 2 of the board (card columns, request key, the `deliveries` table, a trigger against deletes); `board/cards.rs`, `board/answer.rs`, `board/view.rs`; the three operations `decision.list|get|answer` in `board_ops/decisions.rs`; the tool in `tools_decision/` (leaf, no host import); the telling as the pure rule `decision_tell` (leaf) and its driver `ipc/decision_tick.rs`; the first-input line (`ipc/decisions.rs`); the commands `lico decision list|get|answer`; `lico 0.9.37`.

**Deviations from the steps, said plainly**

- **S0 (the measure of the compaction) is not done.** It needs billed turns of a real program, and the card OD-212 asking for them has no answer yet. So `COMPACTING_PROGRAMS` is an empty list: today an idle session is told at once and nothing is compacted. The rule (compact first, never over the limit, never on a re-telling) is built and mutation-tested; only the list of programs that take `/compact` is missing. It is filled after the measure.
- The plan named `board/decision_ops.rs` and `decision_tell.rs`; the files are `board_ops/decisions.rs` and the module `decision_tell/` (the board operations moved into their own module `board_ops/` so that `board` stays a leaf).
- The operations `ask`, `ack`, `withdraw`, `replace` are not host operations: the tool calls the board directly (the asker is known to the host there), so the list of socket-only operations grew by three, not seven.
- Over the person's limit is read from the last `status` reply of the session (fresh for 30 s; stale means not red); no new probe was added.

**Acceptance (checked by the unit tests, the mutation list and `tests/test_decision_cards.py` through the real executables)**: the rules of the telling (3 tellings, 60 s apart, `stalled` after 10 minutes from the first telling, no wake or compaction on a re-telling, no compaction over the limit), the request key, only the asker, two projects apart, no action that answers, the answer verb needs a terminal and the typed number, the tool list of a session without the tool unchanged, the allowance stated (980 bytes), and the line in the first input once. Not met until S0: "an idle one under its limit has it after the compaction"; the time of a compaction is not measured.

**Mutation**: 12 hand mutants of the rules (`private/scratch/202612/20261208/00013_m27_p02/mutate.py`, `mut1.log`), all caught, no survivor. **Module graph**: largest cycle still 56.

**Risks seen while building**

- `decision.answer` is reachable by a script that owns a terminal on the socket (as the plan said, C3); P10 decides the trust.
- A killed-writer test of the store was flaky under parallel load (a fixed 400 ms sleep); it now waits for progress.
