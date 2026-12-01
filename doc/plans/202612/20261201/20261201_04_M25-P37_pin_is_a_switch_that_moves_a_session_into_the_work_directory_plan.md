# M25-P37 Plan: Pin Is A Switch That Any Bot Session Can Be Put Into, And It Moves The Session Into The Work Directory And To The First Tab

- Status: done (2026-12-01: P37a 0.9.21, P37b 0.9.22 and step S2 0.9.23, published as PR #17, `main` `9d63833`; it was in_progress, approved: approved by the owner's order in the chat of 2026-12-01 that the next work goes in a new phase after the earlier work is pushed; the branch prefix `phase/M25-P37-` is taken from those words)
- Version: 1.0.0 (this document's own version; the product version rises by one patch at the end of each sub-phase: P37a 0.9.21, P37b 0.9.22, S2 0.9.23; the librarian P28c and the moving of a Bot with its folder P28d follow with 0.9.24 and 0.9.25)
- Branch: `phase/M25-P37-pin-switch` from `b2694c4` (the tip of M25-P28a and its step 0; the branch `phase/M25-P28-pinned-bot` is pushed, main is not merged)
- Approved: the chat order of 2026-12-01 (below, kept whole)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P28](../../202611/20261128/20261128_05_M25-P28_pinned_bot_plan.md) (the pinned Bot: its host part P28a is done; **this phase replaces its window part P28b**, whose menu lines "Pin a Bot here" and "Unpin" give way to the switch the owner describes here; P28c and P28d stay as they are and follow this phase)

## The owner's words (2026-12-01, the whole of them, kept)

"일단 내가 기대하는 답. 네 저는 봇 공간에 있어요. 고정하시겠습니까? 라는 메시지와 각 봇들이 pin/unpin에 접근 가능하고, 내가 핀을 수동으로 토글할 수 있고, 그것은 토글이 가능한 형태로 토글버튼 말고 수평 슬라이드바로 enable disable 되는 형태로 표시할 수 있으면 좋겠음. 그래서 오른쪽으로 가면 pin이 활성화되면서 탭 어디에 있었던지 가장 첫탭이 되고, unpin을 하더라도 원래 있던 자리로 가는 것은 아님. 그리고 pin을 하면 현재 디렉토리로 들어가는게 핵심이므로 만약 이전 bots 공간에 있었더라도 핀을 하는 순간 작업 디렉토리 url로 가고 unpin하면 원래 bot 공간으로 나오는 식의 동작이 필요함. 일단 이전 작업등은 커밋 머지 등이 되었으면 push를 하고 다음 작업은 새로운 phase에서 진행"

What came before it: the owner made a Claude session from the Bot icon and asked it "너의 lico내 공간은 어디지?" and then "너는 Bot 공간에 있나?". The record holds the answers; the second said "no sign that this session is in a Bot place" (right from what the program could see: it is told nothing of the Bots place), and its answer was folded away by a defect of the view (fixed in M25-P28b step 0, `b2694c4`).

## What the owner will be able to do

1. Ask a Claude session in the Bots place "are you in the Bot place?" and be answered **yes, and be asked whether to pin it**. The program is told, when it starts, where it is (the Bots place or a pinned Bot with its folder) and that it may offer to pin.
2. Every Bot session can look at its place and **pin or unpin itself** through a tool (`bot`: `status`, `pin`, `unpin`); it acts on its own session only, never on another.
3. Turn the pin **by hand with a horizontal slide switch** (right = pinned, left = not), not a toggle button, on every Bot session.
4. **Pinning moves the session into the work directory**: a session that was in the Bots place goes, the moment it is pinned, to the folder the person is in (the folder the left side shows), with the same conversation; the address bar shows that folder. **Unpinning brings it back where it came from** (a session that came from the Bots place goes back to the Bots place, `lico://bots`).
5. A pinned Bot's tab is **the very first tab, wherever it was**. Unpinning does **not** send it back to its old place: it stays where it is, an ordinary tab.

## Decisions made from the owner's words (open to the owner's correction)

- **D1 One switch, one meaning**: the switch is the pin. Its on state is the record `bots.json` of P28a (a Bot with its address `lico://bot/<id>`, always alive, the memory guard never closes it, kept by the host).
- **D2 The current directory** is the folder the window's left side shows (the person's place, as for a new session: "the left side decides where things start"). The host keeps the latest folders in its settings (`dir_history`); the window sends the folder it shows with the pin, the tool and the command line take it as an argument, and a call without one uses the latest folder of the person. The reply names the folder.
- **D3 Where it came from** is kept with the Bot (`origin`: the Bots place, or the folder it was in). Unpin goes to it. A session that was already in the folder it is pinned in is not moved at all.
- **D4 Moving** a session is: the program must be idle (a turn running is `busy`, nothing is done), its process is ended as `session.close` does, the folder of the session is changed in the record, and the same conversation is resumed there (a new generation). Measured 2026-12-01 for Claude Code 2.1.333: `--resume <id>` from **another folder** continues the same conversation with the **same session id** and writes it under the new folder's project; no copy is needed. Codex and agy were measured in step S2 (2026-12-01, with the real programs, below): both go on in another folder with the same thread or conversation, so no continuation in a new session was needed; a program that cannot would still be refused as `option_unavailable`. Nothing is written in the folders themselves.
- **D5 Tab order**: pinned Bots first, the one pinned last first of all ("the very first tab"); the rest as they are. Unpinning keeps no memory of the old place.
- **D6 The address bar** of a pinned Bot shows its work directory (the owner's words: "작업 디렉토리 url"); the Bot's own address `lico://bot/<id>` is its name (shown with the switch, accepted in the bar, used by `lico bot` and the tool). An unpinned Bot-place session shows `lico://bots` as before.
- **D7 The words and the place of the switch** are shown to the owner word for word before they are written (dashboard card), as for every text of the window.

## Steps

**P37a - the host (0.9.21)**
- S1 `bot.pin` takes an existing session (`{session, dir?}`; the P28a form `{dir, kind}` stays and makes a new session as before): checks, moves (D4), records `origin` and `pinned_at`; `bot.unpin` moves back to `origin` and removes the record. Errors: the P28a codes, `busy` for a running turn, `bad_request` for a session that is not a session of a program the host can resume.
- S2 (done, 0.9.23, report below) The measure of Codex and agy resuming in another folder (the doubles first, then the real programs for one turn each where an account is signed in), and the fallback of D4 where one cannot.
- S3 The `bot` tool of the tool connection (`mcp.rs`, `tools.rs`): `status` (place, folder, address, pinned), `pin` (folder optional, D2), `unpin`; the caller's own session only; the tool says in its description that the person's yes comes first.
- S4 What the program is told at its start (Claude: the note appended to its system prompt, only for a session in the Bots place and for a pinned Bot): where it is, what pinning does, to offer it when asked about its place. Nothing is appended to a session in an ordinary folder.
- S5 The command line (`lico bot pin --session ID [--dir DIR]`, `lico bot unpin ADDRESS`), the protocol notes, the Python mirror, the parity test, the guide, the changelog, the version 0.9.21.

**P37b - the window (0.9.22)**
- S6 The words and the picture of the switch, shown to the owner first (card).
- S7 The switch on the session strip of every Bot session (and of a pinned Bot), drawn by the window's own toolkit in both themes and at both scales.
- S8 The tab order of D5, no close cross on a pinned Bot, the program's picture and the fixed Bot icon, the address bar of D6.
- S9 The real window test with the screens looked at (private host, never the owner's), the version 0.9.22, `~/bin/lico` rebuilt.

## Acceptance

| What | Checked by |
|---|---|
| A session in the Bots place pinned with a folder runs in that folder with the same conversation, keeps its id, and is kept alive | a Python test through the real host with the doubles of the programs, and one real Claude turn |
| Unpin brings it back to the Bots place; the Bot is gone, the session stays | the same test |
| A running turn refuses the move with `busy`, nothing changed | the same test |
| The tool acts on the caller's own session only | a test with two sessions |
| The note is appended only for a session in the Bots place and for a pinned Bot | a Rust test of the argument list |
| The switch, the first tab, the address bar in both themes | the real window test (P37b) |

## Not in this phase

- A Bot that knows more than one directory, the librarian role and its first input (P28c), the moving of a pinned Bot when its folder moves or is gone (P28d).
- The Codex and agy sessions' own tool connection: the tool is for the Claude connection of the host; Codex and agy get the switch and the command line (said plainly where it is not so).
- Any write of the Bot to a file or a session of its own accord (the owner's answer OD-174: read only).

## Risks

- A tool that lets a session pin itself could be called by a prompt that the program read from a page or a file: it moves only that session, to an existing folder the host user can reach, at most 64 Bots, and the person sees the switch turn; the tool's text says the person's yes comes first.
- A move ends and restarts a program: a turn in progress is never cut (`busy`), and a failed resume leaves the session disconnected with the program's own words, as any failed resume does (measured in S2: a move that did not come back is refused as `busy` and the session stays in the folder it had; agy is started without waiting for it, so one that dies at once leaves the session in the new folder, disconnected; the report of S2 says it).

## Report

### P37a - the host (0.9.21), 2026-12-01

Built as planned, with these differences, said plainly:

- **D2, the default folder.** The plan said the host keeps the latest folders in `dir_history`; the program has no such file. The default is `folders::newest_recent_folder`, the newest entry of `recent_folders.json` that is still a folder. The window part (P37b) sends the folder the left side shows with the pin, as the plan says.
- **S2, Codex and agy.** Not measured with the real programs: a move of either is refused as `option_unavailable` (they can be pinned from the folder they are in). The measure needs the owner's accounts for four short turns and leaves two throwaway conversations, so it is a card: OD-183. Claude was measured by hand on 2026-12-01 and by the double in the tests.
- **The tool list.** The tool `bot` is offered only to a session in the Bots place and to a pinned Bot; for every other session it is an unknown tool and the list stays within its 5,840 bytes. The two that are offered may have 380 bytes more (`BOT_TOOL_ALLOWANCE`, the entry itself pinned by a test so the allowance cannot be spent on anything else).
- **What the program is told.** The notes say only what exists in 0.9.21: the first tab and the switch in the window are P37b's and are added to the notes there.

| Acceptance | Checked by | Result |
|---|---|---|
| A Bots-place session pinned with a folder runs there with the same conversation, keeps its id, is kept alive | `tests/test_pin_session.py` (the doubles through the real host) | green; one real Claude turn is the owner's G3 |
| Unpin brings it back, the Bot is gone, the session stays | the same | green |
| A running turn refuses the move with `busy`, nothing changed | the same | green |
| The tool acts on the caller's own session only | the same (two sessions) and `mcp::` | green |
| The note only for a Bots-place session and a pinned Bot | `bots::` and the start line of the double | green |
| Switch, first tab, address bar | P37b | not built |

Tests: 6 Python + 5 Rust new; 71 Rust (`bots`, `mcp::`, `bot_cli`, `tools::`) and 29 Python (the new file, `test_pinned_bot.py`, `test_agent_tools.py`) green. Mutation checks: 15 changes, 14 caught (a busy check, the generation, the folder, a program that must not move, the place left, an unpin that cannot move, the way back, the deferred move, the answer for a session that is a Bot's already, the default folder, the scratch workspace at a delete, the offer of the tool, the note, the request shape); one survives (the keep-alive's wait while a session is moved). The cycle of the hubs stays at 56.

### P37b - the window (0.9.22), 2026-12-01

Built from the owner's words of 2026-12-01 and the dashboard answer OD-182 ("not hidden, but a slide bar that is always seen, right of the tab's title and before the tab's close"), with these differences from the plan above, said plainly:

- **S6 words and picture.** The owner's own words (OD-182) fixed the place and the shape; the only texts are the one-line refusals (`Pin: wait until the answer is done`, `Pin: this folder has a Bot already`, `Pin: open a folder on the left first`, `Pin: only a Claude session on this machine can move; it is not moved yet`, `Unpin: ...`), shown in the header like every other one-line refusal of the window.
- **S7 where the switch is.** On the **tab**, not on the session strip (OD-182): between the title and the close cross, always seen, 26 px wide at scale 1, a box of a click as high as the tab. Grey with the knob left = not pinned, green with the knob right = pinned. Drawn by the window's own boxes (`ui::rect`), so both themes and every scale follow; no new image.
- **S8 what was not built.** (a) The close cross **stays** on a pinned Bot's tab (the owner's words put the switch before the cross; a pinned Bot closes as any session, the host keeps the Bot record and opens it again). (b) No separate Bot picture: the caption letter is `B` for a Bot and for a Bots-place session, and the switch says the rest. (c) The address bar is a display that copies on a click, so it takes no `lico://bot/ADDRESS`; it shows the Bot's folder, as D6 says, and `lico://bots` for a session in the Bots place. (d) A session in a folder that is no Bot's has no switch (the command line and the tool pin it).
- **D2 in the window.** The folder sent with the pin is the folder the Directories list shows, also while the Bots entry above it is lit; with none shown (or an ssh host) the window sends none and the host takes the folder used last.
- **D5 in the window.** The pinned Bots stand first, the newest pin first (the same second: by the session id); `Alt+1..9`, `Ctrl+Tab` and the digits of the list follow the tabs. The tab row, the numbers and the dump all take the order from one function (`bot_switch::pinned_first`).

| Acceptance | Checked by | Result |
|---|---|---|
| The switch is on each tab of the Bots place and of a pinned Bot, between the title and the cross, not on a folder session | `tests/test_bot_switch_window.py` (the real window, a private host, the doubles) and `gui::bot_switch::` | green |
| A slide pins in the folder on the left, the program restarts there with the same conversation and the note, the tab is the first | the same | green |
| A second Bot in one folder is refused in one line, nothing stopped | the same | green |
| Two pins: the newest first; a slide back lets one go to the Bots place, the address bar reads `lico://bots` | the same | green |
| Both themes, the places do not change | the same (light theme step) and the screens below | green; the screens are for the owner's look |
| A Codex session is refused in one line, nothing recorded | the same | green |

Screens (private, not committed): `switch_1_off`, `switch_2_pinned`, `switch_3_two_pinned`, `switch_4_let_go`, `switch_5_refused`, `switch_6_light` (made with `LICO_M25_SCREENS`).

Tests: 7 Rust (`gui::bot_switch` 6, `gui::ui::attn` 1, and the tab caption assertion) and 3 Python new; the suites of the changed files green. Mutation checks: 11 changes, all 11 caught (7 Rust changes and 4 through the real window: the place of the switch, the order of two pins, a pinned Bot pinned again, the side of the knob, the first place in the numbers, the caption, the busy word, the click target, the folder on the left, the presence, the request of an unpin).

### S2 - Codex and agy move too (0.9.23), 2026-12-01

Built from the owner's dashboard answer OD-183 = A ("run the measure with one tiny real Codex turn and one tiny real agy turn in NEW throwaway conversations, resume each from a second folder, keep the records, open the move only for programs that resume with the conversation intact, refuse the rest as now"; not approved: a turn in a conversation of the owner's, a write in a folder of the owner's, a move opened for a program that was not measured).

**The measure** (`python -m lico_measure move-measure --accept-billing --provider codex|agy --out DIR`, a private host, two folders in a private run directory, every approval answered "deny" and counted; two real turns each, the third start of the program after the unpin has no turn):

| Program | First turn | After the pin (program ended, started again in folder B) | Unpin (started again in the Bots place) | Same conversation all through | Second reply |
|---|---|---|---|---|---|
| Codex 0.172.0 | `OK-9811`, completed | `thread/resume` of the same thread `01a23105-...`, running in folder B | running | yes | `OK-9811`, completed |
| agy 1.5.20 | `OK-7a0f`, completed | `session/load` of the same conversation `42e88893-...`, running in folder B | running | yes | `OK-7a0f`, completed |

No approval was asked by either (none denied). The records are in `private/scratch/202612/20261201/00033_od183_codex_agy_move_measure/` (owner only). One Codex thread and one agy conversation were left in the programs' own lists, each with two lines, as the card said.

**What was built.** `lifecycle::end_program` (the steps of `session.close`, now shared by the move), `bots_ops::movable` (Claude, Codex, agy), `bring_back` (agy and the other driver kinds by `core::start_driver`, Claude by `claude::restart_after_change`, Codex by `codex::start_with_resume` with the session's thread), a note `[moved to ...]` for each, and the words of the host and of the window (`a session in a git worktree or on another machine cannot move; it is not moved`). The tool `move-measure` stays in `lico_measure` for a new program or a new version of one of these.

**Differences, said plainly.**
- A **Codex** program that ends at once, or will not take the thread up again, makes the pin `busy`; nothing is recorded and the session is `disconnected` with its thread (the thread is passed to the start, which keeps it from becoming `exited`), and the person's resume brings the same thread back. An **agy** program is started without waiting for it (as at any start), so one that ends at once leaves the pin done and the session `disconnected` in the new folder, to be resumed as after any crash of that program.
- Codex and agy are not told they are a Bot (the note is Claude's `--append-system-prompt`); they have the switch and the command line.
- The Codex double learned `<received>.refuse_resume`.
- The measure first read the transcript after the purge and found it empty; it now reads the records before the purge (the first Codex run's turn records were kept in the result file).

| Acceptance | Checked by | Result |
|---|---|---|
| The real Codex and agy resume with their conversation from another folder | `move-measure` (two real turns each) | measured, both intact |
| A Codex session moves with its thread and back | `tests/test_pin_codex_agy.py` (the double, the request log shows `thread/resume` and no `thread/start`) | green |
| An agy session moves with its conversation and back | the same (`session/load`, no `session/new`, the folder of the process) | green |
| A turn that runs is `busy`, nothing stopped; a worktree session is refused, nothing written | the same | green |
| A program that does not come back leaves the session kept | the same | green |
| The window slides a Codex session in like a Claude one, a running turn is refused in one line | `tests/test_bot_switch_window.py` | green |

Mutation checks: 9 changes (a program that is not movable, twice; the Codex thread dropped; a turn that runs not `busy`; agy brought back by the Claude restart; the program not ended; the note lost; the agy link not stopped; `movable` accepting everything). 8 caught. **One equivalent**: leaving out `link.stop()` of the agy link changes nothing that can be seen, because dropping the link closes the channel and the watching thread ends on that as it does on `Stop`. One mutant (the Codex thread dropped) survived the first tests and was caught after the test of a Codex program that will not take the thread up again was added.
