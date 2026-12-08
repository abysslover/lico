# M27-P01 Plan: The Board And The Project, The Store Every Later Phase Stands On

- Status: draft (2026-12-08; written on the owner's chat order "다음 계획서를 작성"; not approved to build: the first phase of M27 needs the owner's G1/G2 word and a branch prefix)
- Version: 1.0.0 (this document's own version; the product rises by one patch in the last step: P01 is 0.9.36)
- Branch: none yet; the prefix `phase/M27-P01-` is not in the local guard and is added only with the owner's word
- Follows: [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) 2.2.0 (D3, D4, D5, D7); [the QA analysis](../../../product/202612/20261208/20261208_01_agentic_workflow_qa_analysis.md) (F03, F06, F10, F13)
- Waits on: the card OD-210 (storage engine, default B below); nothing else

## The owner's words

- (2026-12-08) one shared store per project that every session of the project can use, kept by Lico, which loops and graphs stand on; answers must reach the agents without the person retyping them in chat.
- (2026-12-08, the order for this plan) "lico의 host에는 전용 protocol을 설계해서 초고속으로 내부에서 대화를 할 수 없는 건가? 아무튼 다음 계획서를 작성"

## The owner's question, answered first (measured, not guessed)

Lico's host already has its own protocol: one JSON line per request over a unix socket (`v1`), and to Claude it speaks the provider's own `stream-json` over a pipe, not by typing into a terminal. A round trip to the host measured 0.00 to 0.01 s (`lico capabilities`, 5 runs, 2026-12-08). **The transport is not what is slow.** What is slow, and what costs money, is that every text delivered to an agent is a user message that starts a **model turn** (seconds, billed); a faster protocol cannot shorten that. What a protocol of our own can do, and what this plan builds:

1. **The board is read by a tool call, not by a turn.** An agent asks the host (`board.*`, in milliseconds) and gets structured data; nothing is typed to it. Writing to the board never starts a turn of another agent.
2. **A telling is a turn, so tellings are few.** (P02) a host notice goes with the next turn the agent starts anyway; an idle agent is woken only for a card that blocks it; at most 3 tellings, then `stalled`.
3. **One typed, versioned channel** for every board verb on the socket that exists (`board.*` ops with a request id, as `session send` has), so the window, the CLI and the tools share it; no new port (D17).

So the answer is yes for the part that can be fast (the board and its verbs), and no for the part that is the model's turn.

## How the lead reads the words (the owner may change any)

- **P01 builds only the store and the project**, nothing that reaches an agent (that is P02) and no window (P04). It is the part every later phase needs and the one that can be tested without any billed turn.
- **Project** = the folder a session works in, taken up to the nearest folder that holds a `.git` (the repository root), else the folder itself; the project has an **id** minted at first use and kept in the state folder, so a moved folder is the same project (`lico project move`, as `lico bot move` is). Lico reads the folder's name and the existence of `.git`; it **writes nothing in the folder** (D3).
- **No verb of P01 can answer a card.** The person's answer is written only by the window (P04) or a host-checked chat quote (P05). A CLI answer verb would be callable by any agent's shell, because a Lico session's shell carries nothing (no handle, FR6) that tells the host who runs it. P01 keeps the answer record and its trigger rules and tests them with a host-internal function only.

## Decisions (the lead's reading)

- **B1 Engine: an append-only journal, not a sqlite file** (default of the card OD-210; D3 says "sqlite", but Lico has only a sqlite reader, no writer, and the build is pinned and offline). One line per change: `{"seq", "kind", "project", "at", "body", "check"}`, written and synced before the host answers; the index lives in memory; a torn last line is cut at the next start and said in `lico board check`. An answer and its event are **one line**, so a half-written answer cannot exist (D5). If the owner answers A, a library step goes before this plan and the verbs below stay unchanged.
- **B2 Kinds of line in P01**: `project`, `card` (put/update with a version), `answer` (append-only), `event` (append-only), `note` (the Bot-style single text per key); `task`, `edge`, `artifact`, `delivery` are named in the format version and left empty until their phases.
- **B3 A write carries the version it read**; a stale version is refused with `stale` and the current one (a lost update is impossible, F03); `answer` and `event` lines are never rewritten (a later line may supersede, never alter).
- **B4 Where**: `<state>/boards/<project id>/board.journal` plus `project.json` (folder, `former` folders, as a Bot has); one writer, the host; the CLI and tools go through the host.
- **B5 Size and lifetime**: a journal is read at start in one pass (5,000 cards, 50,000 events well under 1 s, to be measured in S5); a compaction is not in P01 (a later phase if the measure asks for it); `lico board purge PROJECT` is the one way to delete, and asks the person.
- **B6 `sessions` grows**: each session shows its folder, role (ordinary, Bot, steward), kind, state, `waits_on` (a card id, empty until P02) and **one short-id length** shared by all (F06, F13: today two lengths of id are in use).

## Steps

- **S0** this plan (and the card OD-210).
- **S1 - the measure, free.** Round trip of the host (done: 0.00 to 0.01 s); the delay from `lico session send` to the first record of an idle Claude session and to a running one (queued or not), with `lico-claude` and one labelled tiny turn each; written into the report. Nothing built.
- **S2 - the journal module** `board/journal.rs` (append, sync, read, torn-tail cut, check line) and `board/model.rs` (kinds, version, ids); under 800 lines each; tests: round trip, torn tail, bad check refused, restart and purge lose nothing.
- **S3 - the store** `board/store.rs`: verbs with versions (`project.open`, `card.put/get/list`, `event.add`, `note.put/get`), the answer line through the host-internal function only; tests: lost update refused, answer cannot be altered or removed, `events` append-only.
- **S4 - the project** `board/project.rs`: id from the folder (git root rule), `project.show`, `project.move` (record first, back out if refused, as `bots::move_record`), `former` bounded at 8.
- **S5 - host ops and CLI**: `board.*`, `project.*` in `ipc/` (own file), the protocol note row, the Python mirror in a new `v1_board.py` (`v1.py` is at 800), `lico board show|cards|check|purge`, `lico project show|move` in `cli_board.rs` (`cli.rs` is at 800), `sessions` fields of B6; the read of 5,000 cards and 50,000 events timed.
- **S6 - checks**: hand mutation of the version rule, the torn-tail rule and the append-only rule (each mutant caught); the suite in receipted chunks if the hook wall needs it; no limit raised; a private host run (own socket and state folder, never the running host) for restart, purge and move.
- **S7 - the patch**: `lico 0.9.36`, CHANGELOG, README line, the report of this plan, PLAN; the binary rebuilt; the owner restarts only the window if it changed (it does not in P01).

## Acceptance

| Acceptance | Checked by |
|---|---|
| a write with a stale version is refused with the current version | unit test + `lico board` on a private run |
| an answer line cannot be altered or removed; an event cannot be rewritten | unit tests; mutation |
| a kill during a write leaves a journal that opens, with the torn line cut and said | unit test (torn tail) + private run |
| restart and `purge` lose nothing that was not purged | private run |
| a moved folder is the same project, `former` kept, a refused move changes nothing | unit tests + private run |
| nothing is written in the project folder | test that lists the folder before and after |
| no verb of P01 answers a card | host test (op list) |
| `sessions` shows folder, role, kind, state, `waits_on` and one id length | host test + `lico status` |
| 5,000 cards and 50,000 events open in under 1 s | measure, written in the report |
| no file over 800 lines, no allowlist entry; no new dependency | size ratchet; `Cargo.lock` diff |

## Personal data and security

The journal holds what the owner and the sessions put on a board, so it is private: a state-folder file with the permissions of the other state files (user only), never in a project folder, never in a commit; it is not in the archive roots; the redaction the host already has is applied to text shown in logs. The host socket is open to processes of the same user (F08): P01 adds no verb that answers or grants, so it widens nothing; the socket question stays its own phase (P10). A purge asks the person.

## Manual inspection (the owner)

What: `lico board show` and `lico project show` of the project of this folder on a private run, and `lico status` with the new session fields. Looks right when: the folder, the id and the card count are the ones the owner expects, and a killed run opens again. Generating command: the private-run script of S6 (kept in scratch).

## Risks, said to the owner

- A journal cannot be opened by a sqlite tool (card OD-210; an export can come later).
- The person's answer by CLI is not in P01 because an agent's shell could call it; the window (P04) and the chat quote (P05) carry the answer, so **until P04 there is no way to answer a board card**; the present dashboard stays the place to answer (the bridge, P03).
- The project rule (git root, else the folder) may put two folders of one repository on one board; the owner may want per-folder boards; `project.move` and an id make a later split possible.

## Report

Not written (the phase is not started).
