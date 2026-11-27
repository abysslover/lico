# M25-P27 Plan: The Sub-Agent Conversations Of Codex Are Not Cards Of Chats (A Click On One Led Nowhere); The Parent's Card Says How Many Sub-Agents It Had, As A Small Number Before Its Time; The Titles Of Codex Cards

- Status: draft (2026-11-28; the owner's question of 2026-11-28, "5page에 codex (01a1c54c) 2w, 폴더 inhouse_data 이런 세션이 있는데 아예 안 열리는 이유는 뭐지?"; the branch prefix `phase/M25-P27-` was approved by the owner's yes, "둘 다 허가 (Recommended)", 2026-11-28; the owner first chose that a click opens the parent, then, the same day, changed it: sub-agents are not shown as cards at all, see the design)
- Version: 1.1.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P27-codex-subagent-cards` from the tip of M25-P26 when that is done (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)

## Why the card does not open (found 2026-11-28, reproduced on a copy)

The conversation `01a1c54c-6ef7-7ac3-b746-49354c19b001` (2026-11-10, folder `inhouse_data`, 4 turns, 6.9 MB) is **a sub-agent thread**, not a conversation a person started: its first line says `source.subagent.thread_spawn` with the parent thread `01a16668-8246-7f22-ba09-b3231e0f9ca7` (2026-10-23), the agent path `/root/eclipse_history` and the nickname `Avicenna`. Lico resumes a Codex card with `thread/resume`; the program answers (checked with `codex app-server` 0.172.0 on a **copy** of the file in a private `CODEX_HOME`, nothing of the owner's home was touched):

`error -32600: cannot resume an unloaded multi-agent v2 sub-agent through its parent; resume the parent first, or use thread/read to inspect it`

So it is the program's refusal, and Lico does not know that such a card cannot be resumed: it lists it like any other, so the click leads nowhere. (The owner's reading: sub-agents are not for picking; they are not cards, the parent's card counts them.) Of the 62 Codex records on this machine, 15 are sub-agent threads. (`thread/read` with turns answered with metadata only and no turns on the copy: not a way to read the record; the file itself is plain JSON lines, which `chats/seed.rs` already reads.)

## Also found

- 54 of the 58 Codex cards have the fallback title `codex (xxxxxxxx)` (the provider and the first 8 characters of the id), 15 of them sub-agents, so **39 ordinary conversations too**. All 47 ordinary records have `response_item` messages of role `user` and no `event_msg` `user_message`; the first lines of a record are large (the session header 22 KB, the tool list 42 KB). The cause is not found yet (step 1).

## Design (the owner's second word of 2026-11-28 replaces the first)

The owner, after the first choice ("a click opens the parent"): "하위 에이전트가 있다는 것을 까먹었는데.. 만약 그렇다면 하위 에이전트는 chats에서 직접 고를 수 있게 표현 안하고, Chats 열에서 1h 등 시간 앞 쪽에 조금 뗀 공간에 숫자로 subagents가 몇 개 있었다 이렇게 표현하면 될듯."

- **A sub-agent record is not a card.** The reader marks a record whose first line has `source.subagent` (the nickname, the path, the parent id) and the list leaves it out, so there is nothing to click that cannot open. (Claude's sub-agent records are already left out: they live deeper, under `<id>/subagents/`.)
- **The parent's card carries a number**, a few columns before the age (`1h`, `2w`), in a little space set apart: how many sub-agents the conversation had, drawn in the card's quiet colour, no word. A conversation with none shows nothing there. The hint row of the card under the pointer says it in words (`3 sub-agents`), as it already says the state and the memory.
- **What is counted:** every descendant of the conversation (a sub-agent of a sub-agent counts for the conversation it came from, through `parent_thread_id`); the parent id of a record whose parent is not in the list is not counted anywhere (see the question).
- **Question for the owner:** a sub-agent whose parent's record is gone (a record that was cleaned away) has no card to carry its number: left out and counted nowhere (recommended), or shown as a card of its own?
- **Claude:** a conversation's sub-agents are the files under `<id>/subagents/`; the same number can stand on its card (step 2), the owner has not asked for it yet.

## Steps

1. [ ] Find why 39 ordinary cards have the fallback title (which line of the record the reader stops at, the byte limit against the large first lines); no code.
2. [ ] The reader: the marks of a sub-agent record, its parent id; the count for each conversation; (Claude: the files under `subagents/`); host tests on synthetic records (a parent with two sub-agents, a sub-agent of a sub-agent, an orphan).
3. [ ] The list leaves the sub-agent records out; `chat.list` says `subagents` (a number) on the parent's item; the card draws the number before the age and the hint row says it; window tests; a picture looked at.
4. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit, `~/bin/lico` rebuilt.
