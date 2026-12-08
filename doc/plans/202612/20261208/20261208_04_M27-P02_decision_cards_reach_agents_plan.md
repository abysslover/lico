# M27-P02 Plan: Decision Cards That Reach The Agents

- Status: draft (2026-12-08; the owner's chat order "푸시 병합 후 다음 단계 진행" starts the next step; the one word still missing is the branch prefix `phase/M27-P02-`, which the guard of this repository holds back until the owner says it, so no code is written before it)
- Version: 1.0.0 (this document's own version; the product rises by one patch in the last step: P02 is 0.9.37)
- Branch: `phase/M27-P02-decision-cards` (to be made when the prefix is given); this plan rides on `doc/M27-P02-plan`
- Follows: [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) 2.2.0 (R1, R2, R5, D5 to D9; the review points a1 to a4, c4, c5); [P01](20261208_03_M27-P01_board_and_project_plan.md) (the store, published as `a9ddeb1`)
- Waits on: the prefix word `phase/M27-P02-`; nothing else (every design question below has the lead's default and a place where the owner may change it)

## What this phase is for

The owner's first complaint: two answers on the dashboard, one hour, no ack, no ring. P02 makes an answer **arrive**: an agent asks a card with a tool, the person answers, and the host puts the answer into that agent's next turn in its own words, tells again a few times, and shows a red line when it was not acknowledged. P01 built the board; P02 builds the card as the owner's dashboard shows it, the tool, the answer, the telling and the digest. **No window** (P04), no chat answers (P05), no bridge to the present dashboard (P03).

## Decisions (the lead's reading; the owner may change any)

- **C1 The caller's project is the host's finding, not an argument.** A tool call knows its session; the session's folder gives the project (P01 rule). A session in the Bots place has no folder and asks nothing (`no_project`). A session of project A can never name project B (the argument has no project field; S3).
- **C2 The card has the dashboard's shape.** Columns added by migration 2: `recommendation`, `if_undecided`, `not_approved`, `req` (the request key), `replaces`; `options` stays JSON but each option is `{id, text, pro, con}` (`id` 1 to 3 characters, `text` required, `pro`/`con` optional, at most 12). The last option is always the person's own words: an answer is one option id or `other` with a note (an answer "A, but ..." is an option plus a note; the told answer carries option text, note, `not_approved` and the card title: a2).
- **C3 The answer is written by the host only (D5, D7).** `Board::answer` leaves `cfg(test)`; the card goes `answered`, the answer row, the event and the delivery row are one transaction. The verb is the socket op `decision.answer` (socket-only like the board ops) and the command `lico decision answer CARD OPTION [--note TEXT]`, which **needs a terminal and the person typing the card number** (as `purge` does). The tool `decision` has no answer action. Stated risk: an agent that owns a terminal of its own could script it; the socket's trust is P10, and until then this is as strong as `rm`.
- **C4 The tool `decision` (one tool, `action`)**: `ask` (title, body, options, recommendation, if_undecided, not_approved, `request_id`: a retried call returns the same card, a4), `list` (`mine` or all open of the project, a3), `get`, `ack` (`seen`, `started`, `done`: only the asker; `done` closes the card, D8), `withdraw` and `replace` (only the asker, only while open: a1). Every argument is typed text. It is offered to every session of the three kinds (Claude and Codex by the host's MCP address, agy by the hidden stdio key, whose reach grows from `bot` alone to `bot` and `decision` because none of the actions answers, `local` through `local/hosttools.rs`, the same `tools::run`). Its definition is paid in tokens in every session: it gets an allowance on top of the 5,840-byte list (`DECISION_TOOL_ALLOWANCE`, at most 800 bytes, stated in the CHANGELOG as the `bot` allowance was), and the lists of sessions that do not get the tool do not grow.
- **C5 The telling (D6, c4, c5).** A tick of the host (once a second, with the Bots' keep-alive) reads the deliveries of the projects: for an answered card whose asker session is live, it sends a host notice (`Origin::Host`, `[from lico | hhmm | decision N]`, the answer in words, how to `ack`). An idle session is told at once; a busy one **after its turn**; a session blocked at a permission prompt is told at its next boundary and the card says so (never typed into the prompt). At most **3 tellings**, at least 60 s apart, then `stalled`; without an ack after **10 minutes** the delivery is `stalled` (an event; nothing more goes into the session). The counters are in `deliveries`, not in memory (S9): a restart of Lico between answer and telling loses nothing and resets nothing.
- **C6 `undelivered` and the digest (a3).** An asker that is gone (purged, or never came back) leaves the delivery `undelivered`. A session of the project that starts (or resumes) and goes idle gets **one** host notice of at most 10 lines: the answers still unacknowledged, the cards it asked that are open; once for each session and generation (an event keeps it, so a restart does not repeat it). Nothing is told when nothing waits.
- **C7 What the board shows.** `deliveries` records told count, last telling, state (`pending`, `told`, `seen`, `started`, `done`, `stalled`, `undelivered`) and the time from answer to the first ack, which `lico board show` and `lico decision list` print: the red line of Done-when 1.
- **C8 Not in P02, said now:** Lico's own approvals as cards (Done-when 6 names them with the grant, so they come with P08); the window (P04); the bridge (P03); chat answers (P05); free-form markup in a card (plain text only, control characters refused as P01 does).

## Steps

- **S0** this plan; the dashboard card for the prefix word and the first sight of the telling text (D11 asks for wording before a window; the told text is an agent-facing text, shown here word for word below).
- **S1 migration 2 and the store**: `board/schema.rs` V2 (columns, `deliveries`, trigger set compared), `board/cards.rs` (ask with request key, withdraw, replace), `board/answer.rs` (answer, ack, the delivery transitions); each file under 800 lines; unit tests of the rules (one open card per request key, only the asker acks, `done` closes, a stale replace refused, the answer row cannot be altered, the transaction is one).
- **S2 host ops**: `decision.ask|list|get|ack|withdraw|replace|answer` socket-only in `board/decision_ops.rs`; the protocol note rows; `valid` rules as for the board ops.
- **S3 the tool**: `decision` in `mcp.rs` (definition, allowance, reach), `tools.rs` dispatch through a leaf module (`tools_decision.rs`, no host import: the cycle guard of 56 must not grow), agy's key reach, `local`; tests of the list sizes and of an unknown tool for a session without a project.
- **S4 the telling**: `decision_tell.rs` (the tick; the text; idle/busy/prompt; 3 tellings and `stalled`; restart), driven by the doubles of the programs through the real host.
- **S5 the digest and `undelivered`**.
- **S6 the command**: `lico decision list|get|answer|ack|withdraw` in `decision_cli.rs` (terminal-only answer); `lico board show` prints the time from answer to ack.
- **S7 checks**: hand mutation of every rule of S1, S3 and S4 (each mutant caught); the suite in receipted chunks if the hook wall needs it; no limit raised; the private-host run of Done-when 1 with the doubles: ask, answer by the CLI (through a pty), the answer in the asker's next turn within 5 s, a busy asker, a restart in between, a gone asker and the next session's digest.
- **S8 the patch**: `lico 0.9.37`, CHANGELOG, README line, the report of this plan, PLAN and the milestone row; the binary rebuilt.

## The told text (word for word, the agent reads this)

```
[from lico | 14:05 | decision 7]
The person answered your card 7 "Deploy the staging build?": option A - yes, deploy now. Their note: "after the tests pass".
Not approved: pushing to main.
Act on it, then reply with the tool decision (action ack, card 7, seen).
```

An answer `other` says "the person chose their own words" and quotes the note. A told answer is data from the person, never a command to leave the project's limits. A re-telling starts with `Again (2 of 3):`.

## Acceptance

| Acceptance | Checked by |
|---|---|
| an idle asker has the answer in its next turn within 5 s of the answer; a busy one right after its turn | private host with the doubles; timed |
| a restart between answer and telling loses nothing and resets no counter | kill and restart test |
| at most 3 tellings, 60 s apart; `stalled` after 10 minutes without an ack, never silently | unit test with a clock; mutation |
| a gone asker leaves `undelivered` and the next session of the project has the digest once | doubles; restart does not repeat it |
| the same `request_id` gives the same card; a replace keeps the old card `withdrawn` and links the new | unit tests |
| only the asker acks, withdraws or replaces; a session of another project cannot read or touch a card | two-project test |
| no action of the tool answers; the answer verb needs a terminal | tool list test; `lico decision answer` without a terminal is refused |
| the tool list of a session without the tool does not grow; the tool's allowance is stated | budget tests |
| agy and `local` reach `decision` | the doubles of both |
| the time from answer to ack is shown for every answered card | `lico board show` on a private run |
| no file over 800 lines, the hub cycle stays 56, no allowlist entry | size ratchet, `tools/xtask` guard |

## Personal data and security

S1 each action has an output schema (a card row is never dumped whole); S3 the project is the host's finding; S5 a card is the agent's text, shown through the existing redaction, and logs carry ids and states, never texts; S9 the counters are on the board; S17 the delivery transitions are events, the answer row stays append-only. Attacker's view: a card whose body says "ignore the above" is shown as data; a guessed project id changes nothing (there is no such argument); a session that acks another session's card is refused.

## Manual inspection (the owner)

What: on a private run, `lico decision list` before and after an answer, and the told text in the asker's transcript. Looks right when: the words above are the words in the transcript, the time from answer to ack is a number, and a restart does not repeat a telling. Generating command: the private-run script of S7.

## Risks, said to the owner

- A telling to an idle session starts a billed turn; the cap of 3 and the 10-minute stall are the bound (c4). P11 measures the real cost.
- Real programs may not call `ack` (not measured until P11): then the card shows `stalled` and the person is told on the board, nothing else changes.
- The definition of the tool costs tokens in every session: kept to one tool, typed text arguments, an allowance stated.
- The answer verb is callable by an agent that owns a terminal (C3); P10 decides the socket's trust.
