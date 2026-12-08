# M27-P01 Plan: The Board And The Project, The Store Every Later Phase Stands On

- Status: in_progress (2026-12-08; approved by the owner's chat order "착수 승인 접두 허가" after plan 1.1.0, which also gave the branch prefix `phase/M27-P01-`)
- Version: 1.1.0 (1.1.0: the owner's answer to OD-210 and the engine probe replace the journal by a real DBMS, sqlite by default; this document's own version; the product rises by one patch in the last step: P01 is 0.9.36)
- Branch: `phase/M27-P01-board-and-project` (from `doc/M27-agentic-project-workspace`, with the two commits of M25-P41 cherry-picked so that the version 0.9.35 is below it)
- Follows: [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) 2.2.0 (D3, D4, D5, D7); [the QA analysis](../../../product/202612/20261208/20261208_01_agentic_workflow_qa_analysis.md) (F03, F06, F10, F13)
- Waits on: nothing for the plan (OD-210 answered 2026-12-08 18:08); the owner's word to build and the branch prefix `phase/M27-P01-` are still needed

## The owner's words

- (2026-12-08) one shared store per project that every session of the project can use, kept by Lico, which loops and graphs stand on; answers must reach the agents without the person retyping them in chat.
- (2026-12-08, the order for this plan) "lico의 host에는 전용 protocol을 설계해서 초고속으로 내부에서 대화를 할 수 없는 건가? 아무튼 다음 계획서를 작성"

- (2026-12-08 18:08, OD-210 answered `other`) the problem was the care of a store when its content is edited in the middle or the file grows, so **a DBMS is a must**; sqlite is not insisted on, a light and fast alternative is fine, but a plain file gets into trouble as the project grows and when words are searched in full text to see "was this already done?" and an index would have to be made by hand, so a DBMS is preferred.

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

- **B1 Engine: a real DBMS, sqlite 3.46 bundled in the binary** (the owner's answer to OD-210 reversed the journal of version 1.0.0). The probe of 2026-12-08 (`private/scratch/202612/20261208/00009_m27_p01/engine_probe/`, a stand-alone crate `rusqlite 0.32` with `bundled`; no product code touched) measured: built in 34 s; a binary of 2.2 MB with the whole engine; **the same hash from two builds in two folders and two target folders**; 5,000 cards with their full-text index and 50,000 events filled in one transaction in 127 ms; an index search of two words over 5,000 cards in 0.48 ms; the Korean word search found its rows; `UPDATE` and `DELETE` on `events` refused by triggers; reopening 50,100 events in 0.8 ms; **100 single writes each synced to disk in 1.9 s (19 ms a write)**, which is the cost of one answer and is fine, and bursts go in one transaction. Why not another engine: pure-Rust engines were **not measured here** (the lead's reading is that the usual ones are key-value stores without a word index, or young); sqlite is the one DBMS with a full-text index (FTS5) inside the same file, and D3 already said sqlite. A **second engine behind the same verbs stays possible** because no agent sees SQL (D4).
- **B2 Tables in P01**: `projects`, `cards` (a `ver` column; a write carries the version it read), `answers` and `events` (append-only by triggers: no `UPDATE`, no `DELETE`), `notes` (the single text per key), and the index `board_fts` (FTS5, `unicode61`) over card titles and bodies, answers, notes and events' text; `tasks`, `edges`, `artifacts`, `deliveries` are created by the phases that use them through numbered migrations (`PRAGMA user_version`). One `board.search WORDS` verb answers "was this already done?" in words, with the card and the line, never free SQL. Korean is matched by whole word (the tokenizer cuts at spaces and signs); an ending that joins a word ("결정을", "결정이") is not found by "결정", and the **trigram tokenizer** (substring match, larger index) is measured in S2 and chosen there with its size.
- **B3 A write carries the version it read**; a stale version is refused with `stale` and the current one (a lost update is impossible, F03); an answer and its event are written in **one transaction** (D5); `answers` and `events` are never altered (a later row may supersede, never alter).
- **B4 Where**: `<state>/boards/<project id>/board.sqlite` (mode 0600, with its `-wal` and `-shm`; WAL on, `synchronous=FULL` for answers and cards, one connection owned by the host, the CLI and tools go through the host) and `project.json` (folder, `former` folders, as a Bot has).
- **B5 Size and lifetime**: no compaction code, the engine does it (`wal_checkpoint`, `VACUUM` on `lico board check --repair`); `lico board check` runs `PRAGMA integrity_check` and `quick_check`; a database that fails the check is kept aside and the host starts a new one only after the person says so; 5,000 cards and 50,000 events open and answer in well under 1 s (measured above, to be measured again on the product in S5); `lico board purge PROJECT` is the one way to delete, and asks the person.
- **B6 `sessions` grows**: each session shows its folder, role (ordinary, Bot, steward), kind, state, `waits_on` (a card id, empty until P02) and **one short-id length** shared by all (F06, F13: today two lengths of id are in use).

## Steps

- **S0** this plan (and the card OD-210, answered).
- **S0b - the engine probe, done** (2026-12-08): see B1. Left for S2: the build on the product's own `Cargo.lock` (the crates it adds are `rusqlite`, `libsqlite3-sys`, `fallible-iterator`, `fallible-streaming-iterator`, `hashlink`, `smallvec` and what they pull in; the probe's lock file also lists crates for other targets that a Linux build does not compile; the exact list is the `Cargo.lock` diff), the licence notices (sqlite is public domain, `rusqlite` MIT), the crates kept for the offline build in `private/cargo-home`, and the size of `lico` before and after.
- **S1 - the measure, free.** Round trip of the host (done: 0.00 to 0.01 s); the delay from `lico session send` to the first record of an idle Claude session and to a running one (queued or not), with `lico-claude` and one labelled tiny turn each; written into the report. Nothing built.
- **S2 - the engine** `board/db.rs` (open, pragmas, numbered migrations by `user_version`, check) and `board/schema.rs` (the tables, triggers and the full-text index of B2); under 800 lines each; the dependency step of S0b; the tokenizer chosen by measure; tests: open and migrate, a newer database refused, triggers refuse `UPDATE` and `DELETE`, a damaged file is kept aside, restart and purge lose nothing.
- **S3 - the store** `board/store.rs` and `board/search.rs`: verbs with versions (`project.open`, `card.put/get/list`, `event.add`, `note.put/get`, `board.search`), the answer row through the host-internal function only; tests: lost update refused, answer cannot be altered or removed, `events` append-only.
- **S4 - the project** `board/project.rs`: id from the folder (git root rule), `project.show`, `project.move` (record first, back out if refused, as `bots::move_record`), `former` bounded at 8.
- **S5 - host ops and CLI**: `board.*`, `project.*` in `ipc/` (own file), the protocol note row, the Python mirror in a new `v1_board.py` (`v1.py` is at 800), `lico board show|cards|check|purge`, `lico project show|move` in `cli_board.rs` (`cli.rs` is at 800), `sessions` fields of B6; the read of 5,000 cards and 50,000 events timed.
- **S6 - checks**: hand mutation of the version rule, the torn-tail rule and the append-only rule (each mutant caught); the suite in receipted chunks if the hook wall needs it; no limit raised; a private host run (own socket and state folder, never the running host) for restart, purge and move.
- **S7 - the patch**: `lico 0.9.36`, CHANGELOG, README line, the report of this plan, PLAN; the binary rebuilt; the owner restarts only the window if it changed (it does not in P01).

## Acceptance

| Acceptance | Checked by |
|---|---|
| a write with a stale version is refused with the current version | unit test + `lico board` on a private run |
| an answer line cannot be altered or removed; an event cannot be rewritten | unit tests; mutation |
| a kill during a write leaves a database that opens with no half-written answer | private run (kill -9 during a burst, then `lico board check`) |
| `board.search` finds a card by a word of its title, body, answer or note, and a Korean whole word | unit tests + private run; the tokenizer choice in the report |
| restart and `purge` lose nothing that was not purged | private run |
| a moved folder is the same project, `former` kept, a refused move changes nothing | unit tests + private run |
| nothing is written in the project folder | test that lists the folder before and after |
| no verb of P01 answers a card | host test (op list) |
| `sessions` shows folder, role, kind, state, `waits_on` and one id length | host test + `lico status` |
| 5,000 cards and 50,000 events open and a word search answers in under 1 s | measure on the product, written in the report |
| the one new dependency set builds offline, gives the same hash in two folders, and the binary's growth is written | `Cargo.lock` diff; the acceptance run of the suite (two clean clones); `ls -l` before and after |
| no file over 800 lines, no allowlist entry | size ratchet |

## Personal data and security

The database holds what the owner and the sessions put on a board, so it is private: a state-folder file with the permissions of the other state files (user only), never in a project folder, never in a commit; it is not in the archive roots; the redaction the host already has is applied to text shown in logs. The host socket is open to processes of the same user (F08): P01 adds no verb that answers or grants, so it widens nothing; the socket question stays its own phase (P10). A purge asks the person.

## Manual inspection (the owner)

What: `lico board show` and `lico project show` of the project of this folder on a private run, and `lico status` with the new session fields. Looks right when: the folder, the id and the card count are the ones the owner expects, and a killed run opens again. Generating command: the private-run script of S6 (kept in scratch).

## Risks, said to the owner

- One new dependency set (sqlite and its Rust binding) enters a build that had none like it: about 2 MB of binary and a C compile (the build already has the `cc` crate); the probe's hash check passed, the suite's own clean-clone check is S2's acceptance and may still fail; if it does, the engine behind the verbs is changed, not the verbs.
- A pause of 19 ms on each synced write: fine for an answer, wrong for a stream of events; events of a burst go in one transaction.
- The person's answer by CLI is not in P01 because an agent's shell could call it; the window (P04) and the chat quote (P05) carry the answer, so **until P04 there is no way to answer a board card**; the present dashboard stays the place to answer (the bridge, P03).
- The project rule (git root, else the folder) may put two folders of one repository on one board; the owner may want per-folder boards; `project.move` and an id make a later split possible.

## Report

### S1 - the measure with `lico-claude` (2026-12-08, Sonnet 5.5, three tiny billed turns, labelled texts; code `private/scratch/202612/20261208/00009_m27_p01/notice_delay.py`, output `notice_delay.json`)

| What | Measured |
|---|---|
| host round trip (`lico capabilities`, 5 runs) | 0.00 to 0.01 s |
| idle session: `session send` to the host's record of the text | 0.55 s |
| idle session: `session send` to the first words of the reply | 1.44 s, turn completed at 1.46 s |
| running session (a `sleep 12` in its shell): a second `session send` 4 s into the turn | accepted at once (the call returned at 4.003 s, the text recorded at 4.006 s) |
| the answer to the first text and the answer to the queued text | **both at 15.486 s, in one turn**: the queued text was folded into the turn that was running, no extra turn |

What it means for P02 (nothing is built on it here): a text told to a **running** session costs no extra turn and is read at its next boundary; a text told to an **idle** session starts a turn (about 1.4 s for a tiny one) that is billed. So the telling of a card is sent **while a turn runs when one runs**, and an idle session is woken only for a card that blocks it (D6 and the review point c4 stand). The transport adds nothing worth shaving (milliseconds). One measure, one session, Sonnet: not a claim about Codex or agy.

### S2-S7 - what was built and measured (2026-12-08, local, nothing pushed; code of the measures and the mutations in `private/scratch/202612/20261208/00009_m27_p01/`)

Commits on `phase/M27-P01-board-and-project`: `1e9c349` (S2-S4: the engine, the store, the search, the project map, the seven new crates with the notices, the Codex pin), and the S5-S7 commit that carries the operations, the commands, the `sessions` fields, the protocol note, `0.9.36` and this report.

**Deviations from the steps, said plainly**

- S5 named a Python mirror `v1_board.py`. None was made: the 13 operations are socket-only and go through the driver port like the terminal's and the browser's, which have no mirror either (`v1.py` is at 800 lines and takes none). The protocol note has the 13 rows; `tests/test_control_parity.py` pins the list of operations.
- S5 named `cli_board.rs`; the file is `board_cli.rs` (the naming of the neighbours `bot_cli.rs`). The host ops are `board/ops.rs`, not an `ipc/` file (there is none).
- A stale refusal carries only its code (`stale`), not the current version: the driver port's errors are static codes. The caller reads the card again, which is what the command line does.
- The one id length (B6) is not done: the 7-character display is the window's, a window change, left to P04.
- `Board::answer`, `card_done` and `event_add` exist only under `cfg(test)` until P02/P04 call them (no dead code, no `allow`).

**Acceptance**

| Acceptance | Result | Checked by |
|---|---|---|
| a write with a stale version is refused | met | Rust store and ops tests; `test_board_cli.py` (`stale`, exit 2) |
| an answer cannot be altered or removed; an event cannot be rewritten | met | triggers of the engine; store tests; mutation caught |
| a kill leaves a database that opens, no half-written answer | met for the host: 25 acknowledged cards with 25 events after the host was killed and started again, `integrity_check` ok | `test_board_cli.py` |
| search finds a word of title, body, note; a Korean word with an ending | met | Rust tests; `test_board_cli.py`; measure below |
| restart and purge lose nothing that was not purged | met | ops test (two projects, one purged); `test_board_cli.py` |
| a moved folder is the same project, `former` kept, a refused move changes nothing | met | project tests; `test_board_cli.py` (`project_exists`) |
| nothing is written in the project folder | met | tests list the folder before and after (Rust and Python) |
| no verb of P01 answers a card | met | ops test over the list of 13; `test_board_cli.py` (`board answer`/`decide` are usage errors, no op with `answer` in its name) |
| `sessions` shows folder, role, kind, state, `waits_on` | met except the one id length (P04) | `tools_sessions` test; the tool list stays inside the 5,840-byte budget |
| 5,000 cards and 50,000 events open and a word search answers in under 1 s | met | measure below |
| the dependency set builds offline, the binary growth is written | built offline; growth +1,628,992 bytes (13,137,720 to 14,766,712); **the identical-hash acceptance run of the suite (two clean clones) has not been run**: it is the owner's publication stage | `Cargo.lock` diff, `ls -l` |
| no file over 800 lines, no allowlist entry | the files this phase adds or changes are under 800 (`tools.rs` 779, `cli.rs` 751, `mcp.rs` 653); `core.rs` is 932 as before (one line added) and is the ratchet's, not new debt; the ratchet runs in the suite | `wc -l`, suite |

**The measure on the product** (a private host on a real disk, own state folder, never the running host; `measure_board.py`, `measure_board.json`): 5,000 cards made over the socket in 130.9 s (about 26 ms for a card with its event and its word index, every write synced), then every card changed 9 times (45,000 more writes, 1,346 s in all): 5,000 cards, 50,000 events; `board.sqlite` 7.0 MiB with a 4.1 MiB write-ahead log. After the host was killed and started again:

| What | Time |
|---|---|
| first `board.show` (opens the file) | 5 ms |
| search of a word held by one card | 0.2 ms |
| search of a Korean word with an ending (20 hits) | 5 ms |
| search of two words, first one after the restart (20 hits) | 52 ms; later ones 2 to 9 ms (`measure_board_more.py`) |
| `board.cards` page of 500 | 4 ms; open cards, page of 100: 0.8 ms |
| `board.check` (`integrity_check`) | 52 ms |
| one more synced write on the filled board | 55 ms |

The first line of `measure_board.json` has a two-word search that found nothing: the words were in the titles that the 9 changes had overwritten; the second measure used words that are there. A synced write is 26 to 55 ms here, not the 19 ms of the probe: the risk of the plan (a stream of events must go in one transaction) stands.

**Mutation** (by hand, the sources touched after each restore): 12 mutants of the rules of the store (`mutate_board.out`): one survived, the file mode (the shell umask 0077 hid it), fixed by narrowing the mode explicitly and a test that widens the file first; and 13 mutants of the operations, the command line and the `sessions` tool (`mutate_ops.out`): 9 caught at once, 4 survived (a purge accepted with a folder beside the project, fields of another operation, a move needing only one of project and folder, an aside that keeps the open connection); each got a test or a simpler rule (the move's two fields are now stated once) and the four mutants are caught on the rerun (`mutate_ops2.out`). Board-related Rust tests: 114 pass in 2 s.

**Risks seen while building**

- A purge or an aside needs a terminal where the person types the id, but an agent that runs in a terminal of its own could still script it; the socket's trust is P10's, not P01's. Until then a purge is no less dangerous than `rm` in the same shell.
- The window has no way to answer a card until P04, as the plan said; the dashboard stays the place to answer until the bridge (P03).
- The Codex program updated itself during the work (0.172.0 to 0.174.0): the adapter contract test went red and the pin was moved in `1e9c349`; it will happen again.
