# M25-P27 Plan: A Chats Card Of A Codex Sub-Agent Conversation Is Known For What It Is And Opens (Its Parent Or Its Record) Instead Of Being A Dead Click; The Titles Of Codex Cards

- Status: draft (2026-11-28; the owner's question of 2026-11-28, "5page에 codex (01a1c54c) 2w, 폴더 inhouse_data 이런 세션이 있는데 아예 안 열리는 이유는 뭐지?"; the branch prefix `phase/M25-P27-` was approved by the owner's yes, "둘 다 허가 (Recommended)", 2026-11-28; the owner chose what a click does: A, the parent)
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P27-codex-subagent-cards` from the tip of M25-P26 when that is done (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)

## Why the card does not open (found 2026-11-28, reproduced on a copy)

The conversation `01a1c54c-6ef7-7ac3-b746-49354c19b001` (2026-11-10, folder `inhouse_data`, 4 turns, 6.9 MB) is **a sub-agent thread**, not a conversation a person started: its first line says `source.subagent.thread_spawn` with the parent thread `01a16668-8246-7f22-ba09-b3231e0f9ca7` (2026-10-23), the agent path `/root/eclipse_history` and the nickname `Avicenna`. Lico resumes a Codex card with `thread/resume`; the program answers (checked with `codex app-server` 0.172.0 on a **copy** of the file in a private `CODEX_HOME`, nothing of the owner's home was touched):

`error -32600: cannot resume an unloaded multi-agent v2 sub-agent through its parent; resume the parent first, or use thread/read to inspect it`

So it is the program's refusal, and Lico does not know that such a card cannot be resumed: it lists it like any other, so the click leads nowhere. Of the 62 Codex records on this machine, 15 are sub-agent threads. (`thread/read` with turns answered with metadata only and no turns on the copy: not a way to read the record; the file itself is plain JSON lines, which `chats/seed.rs` already reads.)

## Also found

- 54 of the 58 Codex cards have the fallback title `codex (xxxxxxxx)` (the provider and the first 8 characters of the id), 15 of them sub-agents, so **39 ordinary conversations too**. All 47 ordinary records have `response_item` messages of role `user` and no `event_msg` `user_message`; the first lines of a record are large (the session header 22 KB, the tool list 42 KB). The cause is not found yet (step 1).

## Design (the owner chose A for the click, 2026-11-28: "부모 대화를 연다")

- The reader marks a record whose first line has `source.subagent` (the nickname, the path, the parent id). The card shows it with a small picture of its own and the nickname for a title (not `codex (id)`); no new sentence.
- **A click on it (A, the owner's choice):** opens the parent conversation, which the program itself says is the way (`resume the parent first`); the sub-agent's own lines are read from its record, as the lines of any resumed Codex card are seeded; or (B) opens its record only to read, with no process and no input; or (C) does nothing but say why in one existing-kind host line. The owner chooses.
- If the parent's record is gone, the card says so by being plain (B).

## Steps

1. [ ] Find why 39 ordinary cards have the fallback title (which line of the record the reader stops at, the byte limit against the large first lines); no code.
2. [ ] The reader: the marks of a sub-agent record and its title; host tests on synthetic records.
3. [ ] The card: the picture and the title; the click of the owner's choice; window tests; a picture looked at.
4. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (after the owner's yes on the prefix), `~/bin/lico` rebuilt.
