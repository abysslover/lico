# M25-P26 Plan: A Chats Card Of A Large `agy` Conversation Opens At Once On Its Last Part And Reads Earlier Parts By Page; The Program Starts Only At The First Input

- Status: in_progress (stage 1 done 2026-11-28: the tail is shown on opening; stage 2 not done; 2026-11-28; the owner said "계획부터 쓰고 진행하면됨"; the branch prefix `phase/M25-P26-` was approved by the owner's yes to the question on it, "둘 다 허가 (Recommended)", 2026-11-28)
- Version: 1.2.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P26-agy-paged-view` from `a3f67c4` (the tip of M25-P25; local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P05](../20261126/20261126_12_M25-P05_agy_window_plan.md) (a card resumes as a session, decision D8: what `session/load` replays is not copied).

## The owner's words (2026-11-28)

The top Chats card (an `agy` conversation, "DAS-Critique 세션 인수 보고") went green, then red, and its tab showed nothing. The owner asked why, and then: for a big conversation, instead of filling the memory of `agy`, open the part being looked at like a mapped file (paged access); and when the person scrolls up, read the pages above, backwards. Answer: "계획부터 쓰고 진행하면됨".

## What was found (read-only, 2026-11-28)

1. The conversation `f5968056-...` has 4,969 rows in `steps` (agy's own store, `~/.gemini/antigravity-cli/conversations/<id>.db`, 104 MB; `brain/<id>` 88 MB). Opening it as a session starts `agy acp` and asks `session/resume` (or `session/load`, which replays every step): the resident size of that process is large (measured, step 1: 368 MiB after a resume, 448 MiB after a load; the limit is 500 MB, warn 400; a live session of Lico's is about 217 MB). **The red disc itself was not reproduced** (448 would be orange).
2. The tab is empty because the mapper drops what a load replays (`agy/map.rs`, `update` while `loading`; D8) and the record of Lico holds nothing of a conversation that was made outside Lico. For Claude and Codex the host seeds the last lines of the program's own record on a resume (`chats/seed.rs`); for `agy` nothing does.
3. The store is SQLite and `steps.idx` is the integer primary key: a read of the last 50 steps took 0.6 ms, 50 steps below row 4000 3.1 ms, the first 10 steps 1.0 ms (a plan of `SEARCH ... USING INTEGER PRIMARY KEY`). So a backward paged read costs the page, not the conversation. Not done: what the 132 / 15 / 101 / 14 / 23 of `step_type` and the blob `step_payload` hold (`step_format` is 0 for all rows).

## Design

- **A reader of the store (`agy_store.rs`, pure + one file open):** opens the file read-only (`mode=ro`; `immutable=1` only when no `-wal` or `-shm` file stands beside it and no session of agy holds that conversation), pages by `idx` (`before`, `limit`) under a step limit and a byte limit, and **refuses** a layout it was not made for (the table and column names, `step_format` other than 0) in plain words, as `provider_record::READ_VERSIONS` does for Claude. It reads nothing but `steps`.
- **What a step says:** only the user's words and the agent's words become lines (cleaned and cut like every other agent text, `leads::agent_text`); a tool call is one short line (its name), a thought none. The mapping is fixed by step 2 below, on the owner's own file, and the test fixtures are synthetic.
- **Where it is read:** the host asks for a page for a card that has no session of the host (a new op beside `history`, the same `before` / `limit` shape); the window shows the last page at once and asks for the page above when the person scrolls to the top, keeping the place of the line the person was on.
- **When agy starts:** the first input. Opening a card starts nothing; the first input starts `agy acp`, asks `session/resume` (never `session/load` when `resume` works) and sends the input. The memory disc is then the live process's, as today.
- **No new sentence** (the owner's line: pictures, almost no text): a store that cannot be read shows the card as before (a click starts the session) and the lines it could not read are not shown; if one word must be said it is one host line of the kind that already exists (the sentence is shown to the owner before it is written).

## Steps

1. [x] **Measure (no code, 2026-11-28):** `agy acp` 1.5.18 started as Lico starts it (`acp --disable-telemetry`, the person's own home), the resident size of the process and its children from `/proc`, counts only:

   | | resident size | time | what came over the pipe |
   |---|---|---|---|
   | after `initialize` | 170 MiB | | |
   | after `session/resume` of the 104 MB conversation | **368 MiB** | 1.1 s | 2 messages, 4,960 bytes (no replay) |
   | after `session/load` of the same | **448 MiB** | 2.1 s | 1,059 messages, **32.8 MB** (1,057 updates of the replay) |

   So a click costs 198 MiB (resume) or 278 MiB (load) more than an idle program, and what Lico drops in the mapper is 32.8 MB that the host reads and throws away. **The red disc was not reproduced**: 448 MiB is over the warn level (400) and under the limit (500), so it would be orange, not red. What turns it red in the window (a figure that adds the host's share, the first turn, a second program under the first) is not found; the hint row of the card under the pointer says the state and the figure in words, and the owner can read it there (open question; step 6 keeps the disc of a card with no process a ring). The gain of this phase stays: no process and **no 368 MiB** until the first input.
2. [x] **Read the format (2026-11-28, the owner approved a look at the first characters of a few values: "1 유형 15 앞부분 확인해 됨"):** `step_payload` is protobuf; the person's words are type 14 at field path `19.3.1`, the program's answer type 15 at `20.8` (as it renders it) else `20.1`, the time `5.1.1` in seconds; `20.3` (thinking) and `20.7.3` (a tool's arguments) are never said; type 132 (tools, 70% of the rows) and 101 and 23 say nothing a person reads. The table is `steps(idx integer, step_type, status, has_subtrajectory, metadata, error_details, permissions, task_details, render_info, step_payload, step_format, PRIMARY KEY (idx))`: `idx` is the rowid (a record holds NULL there), the root page of `steps` is not page 1. A synthetic store builder for the tests is `tests/agy_store_db.py`, made with the real SQLite library, and its fixture `tests/fixtures/agy_store/paged.db`.
3. [x] **`agy_store/` (`sqlite.rs` the read-only reader, `proto.rs` the little of protobuf, `mod.rs` the pages) + unit tests (2026-11-28):** the table B-tree read from its right-most leaf backwards under a `before` and three limits (things said, bytes, steps looked at), overflow pages, the record format; refuses by name what is not SQLite 3, not UTF-8, of an impossible page size, cut, looped, another shape, a first column that is not `idx`, a file with frames in its `-wal` or a `-journal`, a link, someone else's or group-readable file. A protobuf varint is little-endian and SQLite's is big-endian: the first run read nothing because the reader used the wrong one for the steps, which the fixture made with the real library showed at once. On the owner's real 4,776-step conversation: 24 sayings of the person and 130 of the program, 114,367 bytes, the same counts as an independent read with Python; the newest 24 in 4 ms (341 pages of 3,188: most of the cost is the tool steps between the words, which the index `idx_steps_step_type` could skip; not needed at this speed).
4. [~] The host op and the card path. **Stage 1 (done 2026-11-28):** opening a conversation of agy (`start_driver_session`, `kind == "agy"`, a `resume_id`) seeds the session's log with the tail (`chats/seed.rs::read_agy_turns`, the limits of the seeding of Claude and Codex: 24 turns, 256 KiB), before the program starts; the program is still asked to `resume` and its replay is still dropped (D8). Host tests with the simulator: `tests/test_agy_store_resume.py`. **Stage 2 (not done):** the host op that answers the page above for a session or a card.
5. [ ] The window: the last page on opening, the page above on a scroll to the top, the place kept; window tests; a picture looked at.
6. [ ] The first input starts the program (`session/resume`); the disc of a card that has no process is the ring of a closed tab, not red.
7. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (after the owner's yes on the prefix), `~/bin/lico` rebuilt.

## Stage 2 design (found 2026-11-28 by reading the window and the host, before any code)

The window already pages the past of a session: scrolling near the top asks `history` (`session`, `before` = the number of the first line it holds, `limit`), the reply's lines are put in front by their sequence number (`ui_history`), the screen is counted from the bottom so the place is kept, and it stops asking when its first line is not above the host's `oldest`. So the page above of an agy conversation needs **no new window path**, only this:

- **The sequence number of a line of the store** is made, not appended: `seq = (idx - 2^32) * 1000 + k` (`idx` the step, `k` the line of the saying, at most 999 lines), negative and in the order of the conversation, so it is always below every line of the log and needs no table. The host's `history` takes a `before` that is negative (today `0..`), and when `before` is not above the first line of the log of an agy session that has a store, it answers from the store: the sayings below the step that `before` names (or, from the first line of the log, below the **cursor**: the step the seeded tail started at), whole sayings, with `oldest` = this page's first number minus one while there is more above and the first number when there is not.
- **The cursor** (the step the seeded tail started at) is written at seeding to a small file beside the session's log (`<id>.agybefore`, removed with the log) and not kept in the session: `session.rs` is at the 800-line ratchet and the registry would need a new field; a host restart keeps it.
- **The window** changes one condition (`first_seq > oldest_known.max(0)` becomes `first_seq > oldest_known`, the same for every log whose numbers are not negative) and shows the times of the lines of the store as it can (the time of a saying is in its step; the gutter of `stamps` may need them; looked at in the picture).
- **The program starts at the first input** (step 6): a conversation of agy opened from a card is created without starting the program (the state a killed host leaves, `disconnected`, with the tail seeded and the cursor kept), and the first input resumes it (`session.resume` is what the window already does for a disconnected session of the other providers; looked at first) and sends the input; the memory ring is that of a closed tab until then.

## Not in this phase

- Continuing a conversation in another agent (P19 steps 2-5), the two indicators of a Chats card (P16), the sample of other providers' stores (P20).
- A limit on what `agy` itself keeps in memory once it runs: only what Lico asks of it is changed.
