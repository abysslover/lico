# M25-P30 Plan: A Conversation Another Process Holds Open Is Read-Only In Lico (Input Blocked, The Status Line Says So)

- Status: in_progress (2026-11-28; the owner's first word of 2026-11-28 in the six-part message; the branch prefix `phase/M25-P30-` approved by the owner's yes, "셋 다 허가 (Recommended)", 2026-11-28; written after P29)
- Version: 1.1.0 (this document's own version; the product is `0.9.1`, this phase changes no product version). 1.1.0: the follower, the `-wal` reader and stage 2b of P26 left for [M25-P32](20261128_09_M25-P32_follow_a_held_conversation_plan.md) (the owner's rule of 2026-11-28, item 6: a phase that grows long is closed and a new one starts); this phase is the read-only half
- Branch: `phase/M25-P30-read-only-held-conversation` from the tip of M25-P29 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P26](20261128_03_M25-P26_agy_conversation_paged_view_plan.md) (a card of agy opens on the store's tail without a program; its stage 2b, the program starting only at the first input, goes to [M25-P32](20261128_09_M25-P32_follow_a_held_conversation_plan.md)).

## The owner's words (2026-11-28)

"다른 프로세스가 열고 있는 대화는 입력을 막고 상태창에 읽기 전용으로 표시" and, on the TRI-UI-Critique tab: "orca에서는 더 위로 스크롤되는데 lico에서 열린 창은 더 안 올라가는 이유 분석 후 수정".

## What was found (read-only, 2026-11-28, counts only)

1. **The tab is a photograph.** Lico opened the TRI-UI-Critique conversation of agy at 08:53 and read its tail from the store. The store has since grown by three more questions of the person (steps 1388, 1473 and 1656 of 1,761) said in the Orca window, where another `agy` process drives the same conversation. Lico's lines stop at the step of 08:53: nothing said later is in the tab, and a line typed in Lico would be sent to a **second** program on the same conversation, which is exactly what must not happen.
2. **Why Orca scrolls further up** is not a scroll fault. Lico reaches the conversation's first saying (store step 0): 63 sayings (26 of the person, 37 of the program) of 1,761 steps. The other steps are the program's tool calls and their output (1,167), its thoughts and tool arguments (379 of the 416 steps of its own), words that other agents sent in (142) and its summaries of its own context (7). Orca's terminal shows all of them; Lico shows only what was said, as the owner asked in M24-P08 ("Chats show only what was said"). The conversation's first answer also says it continues an earlier session, whose own store (another file) the Orca terminal may still show above it.
3. **Who holds a conversation can be seen from `/proc`.** Measured on the owner's machine: `agy` keeps `conversations/<id>.db` open (one process), Codex keeps its `rollout-*.jsonl` open (two processes); Claude Code keeps no file open between writes, so for Claude the test is a process whose command line names the session id, and else a write to the file in the last few seconds.

## Design

- **A holder test in the host** (`held.rs`): given the agent and the conversation id, returns the pid, the program's name and since when, by reading `/proc/<pid>/fd` of the user's own processes (a link to the conversation's file), `/proc/<pid>/cmdline` for Claude (`--resume <id>` or `--session-id <id>`), and the file's last write; the host's **own** driver process of the session is excluded. Nothing is read from `environ`. A pass over `/proc` is bounded (processes looked at, links per process) and cached for a few seconds.
- **The session says it is read-only.** `status` (what the window polls) carries `held_by` (the program's name and pid, or none) and the host answers `input` for such a session with a plain refusal (`read_only`), never sending a byte to the program. A session that Lico itself drives is never marked.
- **The window:** the input area is blocked (no cursor, keys do nothing but scroll) and the status strip at the bottom says `읽기 전용` with the holder's name (the only place that gets a word: the owner named it). The mark goes away by itself when the holder is gone (the next test), and the input opens.
- **Moved to [M25-P32](20261128_09_M25-P32_follow_a_held_conversation_plan.md):** following the new sayings of a held conversation (the store read with its `-wal`, the appended lines of Claude and Codex, the real times) and stage 2b of P26.

## Steps

1. [x] The holder test (`held.rs`) with a fake `/proc` tree (a root parameter, as the other readers do), every kind of holder above, the host's own process excluded, a bound on the scan (10 unit tests in `held/tests.rs`).
2. [x] `held_by` in `status` (the window's poll; `snapshot` and `session.list` carry no per-session mark) and the refusal `read_only` of `input`, `approval.answer`, `session.mode` and `session.choose` for a held session; the status schema learns `held_by` and the provider `agy`; a test through the socket with the simulator of agy (`tests/test_read_only_held.py`, 2 tests).
3. [x] The window: input blocked (typed keys, paste, composition, Enter), the box is one line that says `읽기 전용 (name)` and the status strip says so, the mark follows the test (5 unit tests in `gui/editor/read_only_tests.rs`; an X window test, `tests/test_read_only_window.py`: a held conversation, then the holder gone).
4. [x] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (the prefix is approved), `~/bin/lico` rebuilt.

## Personal data and security

- `/proc` is read for the user's own processes only: the link targets of file descriptors and the command line; never `environ`, never a file's content. The holder's name and pid reach only the owner's own window and socket (the socket is the owner's).
- A held conversation is **never written** by Lico: not the program's files, and not through a second program. That is the point of the phase.

## Manual inspection

Open the TRI-UI-Critique card while the Orca window still drives it: the strip says read-only, typing does nothing, Close the Orca program and the strip clears (within a few seconds) and the input opens. (That a question asked in the Orca window appears in the Lico tab is P32.)

## Not in this phase

- Following the new sayings, the `-wal` reader and stage 2b of P26: [M25-P32](20261128_09_M25-P32_follow_a_held_conversation_plan.md).
- Showing tool calls as one line (the owner may ask for it; today the rule is "only what was said"). The cause of the shorter scroll is explained above; nothing about it is changed unless the owner says so.
- Opening the earlier session that a conversation continues (a link at its top): proposed, not built.
