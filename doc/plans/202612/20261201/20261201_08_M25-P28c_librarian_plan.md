# M25-P28c Plan: The Librarian Of A Pinned Bot: It Finds, It Reads A Session, It Keeps Its Own Memory Note, A Global Listener For Slash Commands Asks It To Update, And An FM-index Makes The Search Fast

- Status: in_progress (2026-12-01; approved by the owner's answer to the dashboard card OD-186 of 2026-12-01 23:32, which is an actionable directive in his own words, by his answer A to OD-185 of 23:29, by his second answer to OD-174 of 21:07, and by his chat order of 2026-12-01, "그래서 계속 작업해줘"; the branch prefix `phase/M25-P28-` is taken from those words)
- Version: 1.0.0 (this document's own version; the product rises by one patch at the end of each sub-phase: P28c-1 0.9.27, P28c-2 0.9.28, P28c-3 0.9.29, P28c-4 0.9.30)
- Branch: `phase/M25-P28-c-librarian` from `fe29610` (the tip of M25-P40; local, nothing is pushed or merged without the owner's word)
- Approved: OD-186 custom directive (2026-12-01 23:32), OD-185 A (23:29), OD-174 second answer (21:07), OD-173 to OD-176 as kept in [the P28 plan](../../202611/20261128/20261128_05_M25-P28_pinned_bot_plan.md)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P28](../../202611/20261128/20261128_05_M25-P28_pinned_bot_plan.md) (D6 and D8: the Bot reads, and answers like a librarian), [M25-P40](20261201_07_M25-P40_agy_tool_bot_plan.md) (the tool `bot` for all three programs), [M25-P19](../../202611/20261127/20261127_07_M25-P19_continue_in_another_agent_plan.md) (the record of a session as one text)

## The owner's words (the whole of them, kept)

- OD-174, second answer (2026-12-01 21:07): "읽기만 함, Bot이 쓰는 공간은 본인의 공간임. 즉 정확하게 말하면 본인이 한번 pin 되어서 들어간 상태에서 읽을 수 있고, 쓰는 것은 lico bot 공간 안에 본인 지정 URL에 저장함. 해당 프로젝트의 요약된 장기 기억 같은 것을 담당함. Diago-CBOT 프로젝트의 FM-index 등 구축이 필요할지 그런 것은 아직 확실하게 생각은 안 해봤지만, 세션이 바뀌어서 compact 등을 할 때 날아가는 정보를 줄여서 응답 정확도(해당 디렉토리에서)를 높이는 역할을 함."
- OD-186 (2026-12-01 23:32, dashboard `other`): "A로 하고, Diago-CBOT에서 구현한 fm-index 구현은 가져오고.. /compact 닫힘 전용을 만들지 말고 특히 / 가 붙은 게 실행되면 capture에서 실제 그 에이전트 프로세스에게 넘겨주는 전역적인 listener가 있어야 할 듯.."
- OD-185 (2026-12-01 23:29): A, "two tiny real agy turns in a new throwaway conversation (one in the Bots place, one after a pin), every approval denied except the call of the tool itself, nothing written in any folder of yours, and report what happened"; not approved: a turn in an existing conversation, a write in a folder of his, a third turn.

## How the lead reads the words (the owner may change any)

1. **A** of OD-186 = one plain text note for each Bot at `lico://bot/<id>/memory`, kept in Lico's own state and never in the owner's folder; written only by the Bot itself, through the tool `bot`, replaced whole each time (the version before it is kept once); short dated lines of what was decided, what was done, where it is written and what is still open; at most 64 KiB (the Bot is asked to condense it past 48 KiB, the host refuses a longer one); read by the Bot at every start and by anyone with `lico bot memory ADDRESS`; an update is asked of the Bot when the person asks and by the listener below, **never more than once in ten minutes for a Bot**; an update is a short turn of the Bot's own program, so it uses that account's quota.
2. **The FM-index of the owner's CBOT project is brought over** (it is the one the owner wrote there): the algorithmic core (the SA-IS builder and the FM-index with checkpointed counts and a sampled suffix array: build, count, locate, which document) is ported to Lico in pure Rust with no new dependency (no mmap, rayon or npy; the segment manager, the fuzzy finder and the streaming grep of CBOT are not brought, they are CBOT's own). The source is named in the module's first lines. The index serves `bot.find` over the Bot's folder, its sessions and its memory note; a scan with the same rule is the **oracle** it is tested against (a lesson of the CBOT critiques: an index with no equality test against a plain scan proves nothing).
3. **No dedicated `/compact` or "closed" detector.** One **global listener of slash commands** sits where every input of a person reaches a session (`core::input`, next to `mention::route_person_input`): a text whose first word is `/name` is handed over **unchanged** to the program of the session (the real agent process, as now) and **announced** to the listeners, with the session and the command name; no text is changed, held or answered. The first listener is the Bot's memory update. Because it hears every slash command, it covers `/compact`, `/clear`, `/new`, `/exit` and any command a program will add, without a list. A text the window handles itself (`/model`, `/effort`, `/rename`) never reaches the host, so it is not heard (said to the owner).
4. The Bot still **only reads** the folder and the sessions of the folder it is pinned in; its one write is its own memory note (D6 of the P28 plan, amended by OD-174).

## Step 0 - OD-185: two real agy turns (no product change)

`python -m lico_measure bot-tool-measure --accept-billing --out DIR`: a private test host (the double of the program as its own agy, a private home) makes a session in the Bots place; the entry the host gives its program at the open call (`lico mcp-stdio FILE` and the credential file) is passed to the REAL `agy acp` in ONE new throwaway conversation made in a private folder; turn 1 (Bots place) asks the model to call its tool `bot` with `action` `status` and write what it returned; the host then pins that session's private folder (`bot.pin`) and the real conversation is loaded again in that folder with the new entry (as the host does it after a pin); turn 2 asks the same. Every request of the program is denied except the call of the tool itself; a third prompt is never sent; no folder of the owner's is written; the real host is never touched (the test host has a private home and sockets). Dry run first with the double as the program (free). The result goes into the Report of this plan.

## Steps

- **P28c-1 - read (0.9.27)**: `bot_find.rs` (the search core: files with the rules of the file viewer plus a list of secret names, commits by message, conversations of the folder by title and bounded content, all bounded in files, bytes, hits and time); ops `bot.find` and `bot.session` (`lico bot find ADDRESS QUERY [--kind files|commits|chats] [--limit N]`, `lico bot session ADDRESS SESSION [--before N] [--limit BYTES]`); tool `bot` actions `find` and `session` for the Bot's own session; the librarian words in the note a pinned Bot starts with (D8: only read, answer from evidence with the place named, say "no evidence" when there is none, what the three commands are); `continuation::build` with an empty code writes no code line (a Bot reads a session, it does not continue it).
- **P28c-2 - memory (0.9.28)**: `bot_memory.rs` (the note: storage in the state folder with mode 0600, whole-replace write, one version kept, the 64 KiB limit and the 48 KiB hint, UTF-8 without control characters); op `bot.memory` (read) and `lico bot memory ADDRESS`; tool `bot` actions `memory` (read) and `remember` (write, only from the Bot's own session); `bot.list` shows the size and time of the note; the note's words in the librarian text (read it first, keep it short, dated lines).
- **P28c-3 - listener (0.9.29)**: `slash.rs` (parse the first word of a person's input; the listener list; the call in `core::input` after the input is accepted, for an input of a person only); the Bot's listener (the Bot whose folder holds the session's folder, never the Bot's own session, at most once in ten minutes, deferred while the Bot is busy and dropped after two minutes); the ask-by-hand verb `lico bot refresh ADDRESS` (same spacing, answers `too_soon` with the seconds left); the text the Bot is asked with (names the session and the command, tells it to read its note, add what is missing and write it back whole).
- **P28c-4 - index (0.9.30)**: `fmindex/` (`sais.rs`, `mod.rs`, `tests.rs`: build from documents, count, locate with document and offset, a small file format written atomically); `bot_corpus.rs` (what is indexed: text files of the folder under the same rules as `bot.find`, the text of the conversations of the folder, the memory note; segments of at most 8 MiB, rebuilt when the (path, size, time) list changes, built in the background one at a time, never in the answer of a call); `bot.find` uses the index when it is fresh and the scan when not; equality test of index against scan on random and on real data; the measure of build time, memory and size on the Lico repository and its conversations.

Each sub-phase is one commit with its tests, mutation checks on the new rules, the changed-files suite, the changelog, the manual and a section in the Report, and the patch rise. Not more than 100 new unit tests in a development turn (the owner's M25 test budget).

## Design (the lead's defaults)

- **Address of a Bot's memory**: `lico://bot/<id>/memory`; `lico bot memory` accepts the id, `lico://bot/<id>` and that address.
- **Who may call what**: the three reads (`find`, `session`, `memory`) and the write `remember` are tool actions of the Bot's own session (the key is bot-only, so the host knows the session, and the session is the record's `session` field); the ops `bot.find|session|memory|refresh` are for the person's own programs on the control socket, like `bot.list`. A Bot of another folder is never read: a session outside the folder is `not_in_folder`.
- **Reading rules**: a file is read only inside the Bot's folder (canonical path under it, no link followed, no hidden folder, no folder named `target` or `node_modules`, no file named like a secret: `.env*`, `*.pem`, `*.key`, `id_*`, `*credential*`, `*secret*`, `*token*`, `*.sqlite*`, `*.db`), at most 1 MiB, text only (no NUL in the first 4 KiB, valid UTF-8 or the lossy form); output of one call at most 64 KiB; one call at most 3 s and 64 MiB read.
- **A hit names its place**: a file hit is `path:line`, a commit hit is the short hash and the time, a conversation hit is the provider, the session or conversation id, the title and the time, so that the Bot can answer "it is written in X" and the person can look.
- **The listener never changes input**: the text reaches the program exactly as typed; the listener gets the session id, the command name (at most 32 characters of `[a-z0-9_-]`) and nothing else; a failing listener cannot refuse or delay an input.

## Acceptance

| Acceptance | Checked by |
|---|---|
| Two real agy turns call the tool `bot` through the relay, one in the Bots place and one after a pin, with nothing but the tool allowed and no third turn | Step 0 measure, result in the Report |
| `lico bot find` answers from the files, commits and conversations of the Bot's folder only, with the place of each hit, bounded, skipping secrets, and a query that matches nothing says so | Rust tests with temporary folders and a git repository made by the test; Python test through the real host with the doubles |
| `lico bot session` returns the record text of a session of the folder (a Lico session by its number, a conversation by `provider:id`), bounded, and refuses a session outside the folder | same |
| The tool `bot` has `find`, `session`, `memory`, `remember` for the Bot's own session and a Bots-place session or another Bot's session cannot read or write this Bot's note | host test with the doubles |
| The memory note is written whole, 64 KiB at most, the version before is kept once, the file is owner-only, a write from a session that is not the Bot is refused, and a restart of the host keeps it | Rust tests; host test with a restart |
| A slash command typed by the person into a session of the Bot's folder reaches the program unchanged and, at most once in ten minutes, makes the Bot an update request; the Bot's own session, a text that does not begin with a slash and a window-only command do not | Rust tests of the parser and of the spacing; host test with the doubles |
| The index finds exactly what a scan finds (count and places), on random text including Korean, and on the real folder; a changed file makes the index stale and the scan answers until it is rebuilt | Rust tests with an oracle; the measure on real data |
| Nothing is written outside the Bot's own state, the control socket stays owner-only, no secret or conversation text reaches a log | review against `05_security.md`, the host's log scan test |

## Personal data and security

S1-S12 of the personal rules apply to local data: (a) the Bot reads only its folder and the conversations whose folder is inside it; (b) secret names and hidden folders are skipped and the skip is counted, never listed; (c) the memory note holds what the Bot writes from conversations, so it is stored 0600 in the state folder, never in the repository, never in a log, never sent anywhere but to the Bot's own program (the same boundary as the conversation itself); (d) the reply of every call is bounded; (e) no patient identifier is put into the repository or into a test (fixtures are made up); (f) the listener passes the command name only; (g) the FM-index files are stored 0600 next to the note.

## Manual inspection (the owner)

Pin a Bot in a work directory; ask it "what did we decide about X and where is it written?" and see `lico bot find` and `lico bot session` in its answer; run any `/` command (for example `/compact`) in a session of that directory and see the Bot's note updated within about a minute (`lico bot memory ADDRESS`), not more than once in ten minutes; ask `lico bot refresh ADDRESS` twice in a row and see the second one say `too_soon`.

## Risks, said to the owner

- A text typed at the start of a message that looks like a command (a path such as `/etc/hosts`) is a command to the listener; the cost is at most one update request in ten minutes.
- Every update uses the account's quota of the Bot's program (A, as the owner chose).
- The FM-index of the CBOT project is brought on the owner's word; it is the owner's own code in another project of the machine, and the first lines of the module say where it came from.
- The text of a person's input reaches the listener only as a command name, but the slash line itself stays in the session's record as it always did.
- Search of a very large history is bounded until the index of P28c-4 exists.

## Report

(Written at the end of each sub-phase.)
