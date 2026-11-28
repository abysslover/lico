# M25-P32 Plan: A Held Conversation Is Followed: What The Other Process Says Later Appears In Lico's Tab With Its Real Time, And The Program Of A Card Starts Only At The First Input

- Status: in_progress (approved by the owner on 2026-11-28 with "시작해도 됨"; split out of [M25-P30](20261128_07_M25-P30_read_only_when_another_process_holds_the_conversation_plan.md) at its close, by the owner's rule of the six-part message of 2026-11-28, item 6: "the phase is getting long: tidy the earlier content and start a new phase")
- Version: 1.2.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P32-follow-held-conversation` from the tip of M25-P31 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P30](20261128_07_M25-P30_read_only_when_another_process_holds_the_conversation_plan.md) (a conversation another process holds is read-only and marked; this phase makes the tab of such a conversation **live**) and [M25-P31](20261128_08_M25-P31_real_times_for_the_seeded_lines_plan.md) (the readers of a conversation give the time of each saying, and the time book can be written at a given time).

## Why

P30 stops the one harm (a second program on one conversation) and says why the input is closed. What the owner saw in the TRI-UI-Critique tab is still true: the tab is a **photograph** of the store at the moment of opening, while the other process (the Orca window) keeps writing three more questions into it (steps 1388, 1473 and 1656 of 1,761). A read-only tab that is also stale is half of an answer: the person reads it to know what is going on there.

## Design

- **The store is read with its write-ahead log.** The agy store reader (`agy_store`, P26) refuses a store that has a `-wal` file next to it, which is exactly the state of a conversation that a program is writing. It learns the log: the frames in order, the last committed frame of each page wins, a torn or foreign frame (wrong salt, wrong checksum, wrong page size) refuses by name and the reader falls back to the tail it has. Tested on a real SQLite file made in WAL mode by the real library (the test may use the system `sqlite3`/Python `sqlite3` as the oracle).
- **The follower.** For a session that is marked `held_by` and is showing in the window, the host looks at the conversation about every 2 s (the stat of the store and its `-wal`; only when either changed, the new steps are read from the last step it knows): the new sayings are appended to the session's log with their real time (P31's `append_at`), so the tab grows by itself and the gutter shows the right year-month-day-hour-minute. For Claude and Codex the same by the appended lines of the transcript (read from the saved offset). It stops when the mark goes away (the holder is gone: the tab is a session again and the next input starts the program on the conversation, resumed), when the session is not the one showing, and at a bound of work per second (a conversation that grows by megabytes is read in pages, never whole).
- **Stage 2b of P26.** The program of a card that is not held starts only at its first input (today it starts at the opening and a big conversation turns the disc red while it loads); the disc of a card with no program is the ring of a closed tab, not red.

## Steps

0. [x] **The first listing of the left column is asked again** (the owner's report of 2026-11-28, in the same message that approved this phase: "starting `lico gui` now shows `(loading...)` and `Cannot read (host_unreachable)` on the first screen"). The column asks the host for its first listing of the folders and for the list of Chats once, when the first line of the host's status is handled. The likely path (the owner's window was closed before it could be looked at, so this is read from the code and the host's log, not seen): a window of a new build replaces the host of an old one at its start, and the first status line it handles can be one that the old host sent before it was stopped; the request then finds no host (the new one is not yet listening), the answer is `host_unreachable` or `host_timeout`, and nothing ever asked again, so the column stayed on that text. Whatever the cause, a request that finds no host is now asked again. `gui/sidebar_heal.rs`: once a second (the tick) and at once when the window is attached to a new host (`reconnect`), a column that has no folder yet and whose error says the host was not there starts again as the first time, and a list of Chats with that error is fetched again; a refusal of the host itself, a column that has its folder, a request on the way and a window that is replacing the host are left alone. Tested by 3 unit tests (`gui/sidebar_heal_tests.rs`). The exact race could not be made to happen on purpose (the window handles the status line before the old host is stopped when the machine is quiet), so it is not pinned by an X-window test.
0b. [x] **The position is written down** (the owner's message of 2026-11-28, sent while step 0 was being committed: it must be clear in the philosophy document that Lico is in the family of `bash` run under `tmux`, not a replacement for the harness of agy, Codex or Claude, and not made to violate the terms of any LLM provider, if that was not written already). It was not: README (Design philosophy, first point), the product specification 0.1.1 (section 1, Position), the guide 1.58.0 (opening) and the local `AGENTS.md` (a boundary for every agent) now say it. Words only.

1. [ ] The `-wal` reader and its test on a real WAL file.
2. [ ] The follower for agy (the new steps, their real times) and its host test with a store that another process (the test) appends to.
3. [ ] The follower for Claude and Codex (the appended lines from a saved offset) and its host test.
4. [ ] The window test: a held conversation, a saying written by "the other process", the line in the tab within seconds with its real time; the holder gone, the input open.
5. [ ] Stage 2b of P26.
6. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (after the prefix is approved), `~/bin/lico` rebuilt.

## Personal data and security

- The follower reads files the program keeps and the host's own session log; it writes only the host's own log. It never writes a program's store (a `-wal` is opened read-only; never a checkpoint, never a lock that blocks the writer: the reader takes no lock and re-reads when a frame changed under it).
- Bounded work: at most one read per session per 2 s, pages of at most 256 KiB, and no read at all for a session that is not showing.

## Manual inspection

Open the TRI-UI-Critique card while the Orca window still drives it, ask a question in the Orca window: the line appears in the Lico tab within a few seconds with its real time; the strip says read-only the whole time; close the Orca program and the strip clears and the input opens.

## Not in this phase

- Showing tool calls as one line; opening the earlier session that a conversation continues (both proposed to the owner, neither built).
