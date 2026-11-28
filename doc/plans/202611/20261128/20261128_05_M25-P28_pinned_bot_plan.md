# M25-P28 Plan: Which Bot Sessions Are Seen, And A Pinned Bot That Always Lives, Talks To The Live Sessions, Can Be Asked At Once, And Sees The Working Folder And The Working Session's Conversation

- Status: proposed (2026-11-28; the owner's words, a plan for later: "향후 계획이긴 한데"; nothing is built; it starts only when the owner says so, and the reading below is to be confirmed by the owner)
- Version: 1.1.0 (this document's own version; the product version rises by one patch when this phase is done, as for every phase)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P18](../20261127/20261127_08_M25-P18_bots_address_plan.md) (the place of a Bot session is `lico://bots`), [M25-P21](../20261127/20261127_10_M25-P21_bots_tree_plan.md) (the Bots place as a tree), [M25-P25](20261128_02_M25-P25_signed_in_key_and_one_bots_place_plan.md) (the place of a Bot session is said once).

## The owner's words (2026-11-28)

"그리고 개념적으로 Bots의 세션은 항상 보이는게 아니고 어떤 세션이 열리면 해당 디렉토리 세션만 우선적으로 보이고 Bots는 숨겨지는 게 맞다고 봄. 다만, 뭔가 향후 계획이긴 한데 고정 Bot으로 표기하면 그것은 정말 말 그대로 항상 살아남아서 살아 있는 세션과 communication도 하고 중간에 궁금한 것도 바로 물어보고, 현재 작업 중인 디렉토리의 파일 및 작업 중인 세션 대화 내용도 볼 수 있는 그런 개념"

## The owner's correction (2026-11-28, the same day, after the first draft)

"Bot 하나가 아니라 Bot은 원래 개념에서 각 tree 구조 아래에 file system에서 구분되어 각 도메인 별로 동작하는 형태로 해당 tree(bot 공간 상 directory)에 이전 세션들이 저장되는 형태임." So there is **no single Bot**: the Bots live in the tree of the Bots place ([M25-P21](../20261127/20261127_10_M25-P21_bots_tree_plan.md): virtual directories with ordinary paths), each directory is a **domain**, a Bot works for its domain, and the **earlier sessions of the domain are stored in that directory**. A pinned Bot is the one of a directory that always lives. This also answers the first question of P21 (the tree of virtual folders is the owner's own concept), so **P21 comes before P28**, after P19 (continuation) and P20 (the readers of the programs' own records), which P28's reading of a session's conversation stands on.

The questions for the owner are **not kept in this plan**: they are cards on the dashboard (the owner's rule of 2026-11-28), OD-173 (one pinned Bot for each directory of the tree, or also one at the root), OD-174 (read only, or write too), OD-175 (which program runs it), OD-176 (where the one-touch place stands). The answers are written here when they come.

## The reading (to be confirmed; read with the correction above)

1. **What is seen.** Bots are not always on the left. When a session is opened, the left shows the sessions of **that session's folder** first and the Bots are hidden; the person brings them back by the Bots switch (the global scope of the sidebar). This is what the window already does after a Bot session is created (the left shows a folder: `path_bar.source == "selection"`, measured in the window test of P25), so the first part is mostly to be **checked and fixed where it differs**, not built: step 1.
2. **A pinned Bot** ("고정 Bot") is a Bot session the person marks as fixed:
   - **it always lives**: the memory guard never closes it for the machine and a restart of the host brings it back (the guard's `closed_by` and `ResumeQueue` already know "closed by the guard" and "closed by the person"; a pinned one has a third way, never closed), and a lost login or a limit does not end it silently (P23's key shows it);
   - **it talks to the live sessions**: Send to, `@name` and the call tools that sessions already have (`mcp__lico__...`, M10/M16) work from and to it as for any session; nothing new in the protocol except that its name is fixed;
   - **it can be asked at once**: a place in the window that is always one touch away (a fixed icon, not a tab among tabs) opens a question to it without leaving the session in front;
   - **it sees the working folder and the working session**: the folder that the session in front works in (the files, read-only, through the viewer the window already has: `fsview`) and that session's conversation (the record read for a hand-over, `continuation.rs` / `history`), given to the Bot as something to read, never as a tool that changes the session.
3. **What stays the same**: a Bot that is not pinned is an ordinary session of the place `lico://bots`; the sign-in, the memory limits and the model picker are the same.

## Questions for the owner

On the dashboard, not here: OD-173, OD-174, OD-175, OD-176 (see the correction above). Nothing of P28 is built before they are answered.

## Steps (a sketch; each is made a plan of its own when the owner says go)

1. [ ] Check, in a window test, that opening a session shows the folder of that session on the left and hides Bots; list the differences.
2. [ ] The pin: a setting of a Bot session kept in the registry; the guard never closes it, the host revives it; the window shows the pin by a picture.
3. [ ] The one-touch place and its question.
4. [ ] The read of the working folder and of the working session for the pinned Bot (read-only), with the sizes bounded and the record cleaned as for a hand-over.
