# M25-P30 Plan: A Conversation Another Process Holds Open Is Read-Only In Lico (Input Blocked, The Status Line Says So), And Its New Sayings Are Followed

- Status: draft (2026-11-28; the owner's first word of 2026-11-28 in the six-part message; the branch prefix `phase/M25-P30-` approved by the owner's yes, "셋 다 허가 (Recommended)", 2026-11-28; written after P29)
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P30-read-only-held-conversation` from the tip of M25-P29 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P26](20261128_03_M25-P26_agy_conversation_paged_view_plan.md) (a card of agy opens on the store's tail without a program; its stage 2b, the program starting only at the first input, becomes the last step here).

## The owner's words (2026-11-28)

"다른 프로세스가 열고 있는 대화는 입력을 막고 상태창에 읽기 전용으로 표시" and, on the TRI-UI-Critique tab: "orca에서는 더 위로 스크롤되는데 lico에서 열린 창은 더 안 올라가는 이유 분석 후 수정".

## What was found (read-only, 2026-11-28, counts only)

1. **The tab is a photograph.** Lico opened the TRI-UI-Critique conversation of agy at 08:53 and read its tail from the store. The store has since grown by three more questions of the person (steps 1388, 1473 and 1656 of 1,761) said in the Orca window, where another `agy` process drives the same conversation. Lico's lines stop at the step of 08:53: nothing said later is in the tab, and a line typed in Lico would be sent to a **second** program on the same conversation, which is exactly what must not happen.
2. **Why Orca scrolls further up** is not a scroll fault. Lico reaches the conversation's first saying (store step 0): 63 sayings (26 of the person, 37 of the program) of 1,761 steps. The other steps are the program's tool calls and their output (1,167), its thoughts and tool arguments (379 of the 416 steps of its own), words that other agents sent in (142) and its summaries of its own context (7). Orca's terminal shows all of them; Lico shows only what was said, as the owner asked in M24-P08 ("Chats show only what was said"). The conversation's first answer also says it continues an earlier session, whose own store (another file) the Orca terminal may still show above it.
3. **Who holds a conversation can be seen from `/proc`.** Measured on the owner's machine: `agy` keeps `conversations/<id>.db` open (one process), Codex keeps its `rollout-*.jsonl` open (two processes); Claude Code keeps no file open between writes, so for Claude the test is a process whose command line names the session id, and else a write to the file in the last few seconds.

## Design

- **A holder test in the host** (`held.rs`): given the agent and the conversation id, returns the pid, the program's name and since when, by reading `/proc/<pid>/fd` of the user's own processes (a link to the conversation's file), `/proc/<pid>/cmdline` for Claude (`--resume <id>` or `--session-id <id>`), and the file's last write; the host's **own** driver process of the session is excluded. Nothing is read from `environ`. A pass over `/proc` is bounded (processes looked at, links per process) and cached for a few seconds.
- **The session says it is read-only.** `snapshot` and `session.list` carry `held_by` (the program's name and pid, or none) and the host answers `input` for such a session with a plain refusal (`read_only`), never sending a byte to the program. A session that Lico itself drives is never marked.
- **The window:** the input area is blocked (no cursor, keys do nothing but scroll) and the status strip at the bottom says `읽기 전용` with the holder's name (the only place that gets a word: the owner named it). The mark goes away by itself when the holder is gone (the next test), and the input opens.
- **Following.** For a held conversation of agy the host reads **new** steps from the store as they appear (the store is the program's own; a live conversation may have a `-wal`, which the reader refuses today: P26's reader learns to read a store **with** its `-wal`, the pages of the log first, then the frames, so a conversation that is being written can be read) and appends their sayings to the session's log with their real times, every few seconds while a window shows it. Claude and Codex are followed the same way from their `jsonl` (appended lines). Nothing is written to the program's files.
- **Stage 2b of P26** (the program starts only at the first input; the disc of a card with no program is the ring of a closed tab, not red) is the last step here: the first input of a card that is **not** held starts the program.

## Steps

1. [ ] The holder test (`held.rs`) with a fake `/proc` tree (a root parameter, as the other readers do), every kind of holder above, the host's own process excluded, a bound on the scan.
2. [ ] `held_by` in `snapshot`/`session.list` and the refusal of `input`, `approval.*` and `session.mode` writes for a held session (the host's own refusal, a test through the socket for each program).
3. [ ] The window: input blocked, the strip says `읽기 전용`, the mark follows the test (an X window test: a held conversation, then the holder gone).
4. [ ] The reader of the store learns the `-wal` (frames in order, the last committed frame wins, a torn or foreign frame refuses by name); a test on a real SQLite file made in WAL mode with the real library.
5. [ ] The follower: new sayings of a held conversation reach the log with their times (agy from the store, Claude and Codex from the appended lines), stop when the window is not showing the session or the holder is gone.
6. [ ] Stage 2b of P26.
7. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (the prefix is approved), `~/bin/lico` rebuilt.

## Personal data and security

- `/proc` is read for the user's own processes only: the link targets of file descriptors and the command line; never `environ`, never a file's content. The holder's name and pid reach only the owner's own window and socket (the socket is the owner's).
- A held conversation is **never written** by Lico: not the program's files, and not through a second program. That is the point of the phase.

## Manual inspection

Open the TRI-UI-Critique card while the Orca window still drives it: the strip says read-only, typing does nothing, and a question asked in the Orca window appears in the Lico tab within seconds with its real time. Close the Orca program and the strip clears and the input opens.

## Not in this phase

- Showing tool calls as one line (the owner may ask for it; today the rule is "only what was said"). The cause of the shorter scroll is explained above; nothing about it is changed unless the owner says so.
- Opening the earlier session that a conversation continues (a link at its top): proposed, not built.
