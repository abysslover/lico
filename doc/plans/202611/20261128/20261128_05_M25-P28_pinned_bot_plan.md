# M25-P28 Plan: A Pinned Bot For A Work Directory, With A Fixed Address, That Always Lives, Sits First In The Tab Row, And Answers Like A Librarian From The Records

- Status: in_progress (2026-12-01; approved by the owner's four answers on the dashboard of 2026-11-28, OD-173 to OD-176, which together are an actionable directive, and by the owner's order of 2026-12-01 in the chat, "그래서 계속 작업해줘": go on; the branch prefix `phase/M25-P28-` is taken from those words)
- Version: 2.0.0 (this document's own version; the product version rises by one patch at the end of each sub-phase P28a, P28b, P28c, P28d, as for every phase)
- Branch: `phase/M25-P28-pinned-bot` from `e343812` (the tip of M25-P35/P36; local, nothing is pushed or merged without the owner's word)
- Approved: OD-173, OD-174, OD-175, OD-176 (answered 2026-11-28 19:18 to 19:31), and the chat order of 2026-12-01
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P18](../20261127/20261127_08_M25-P18_bots_address_plan.md) (the place of a Bot session is `lico://bots`), [M25-P25](20261128_02_M25-P25_signed_in_key_and_one_bots_place_plan.md) (said once), [M25-P19](../20261127/20261127_07_M25-P19_continue_in_another_agent_plan.md) (the record of a session as one text), [M25-P20](20261128_11_M25-P20_records_of_the_programs_own_files_plan.md) (the readers of the programs' own records).
- Reading of [M25-P21](../20261127/20261127_10_M25-P21_bots_tree_plan.md) (the Bots place as a tree of virtual folders): **not a prerequisite any more**. The owner's answer to OD-176 binds a pinned Bot to a **physical work directory**, not to a virtual folder of the Bots place. P21 stays a draft of its own and is not touched here.

## The owner's words (the whole of them, kept)

2026-11-28, the first words: "그리고 개념적으로 Bots의 세션은 항상 보이는게 아니고 어떤 세션이 열리면 해당 디렉토리 세션만 우선적으로 보이고 Bots는 숨겨지는 게 맞다고 봄. 다만, 뭔가 향후 계획이긴 한데 고정 Bot으로 표기하면 그것은 정말 말 그대로 항상 살아남아서 살아 있는 세션과 communication도 하고 중간에 궁금한 것도 바로 물어보고, 현재 작업 중인 디렉토리의 파일 및 작업 중인 세션 대화 내용도 볼 수 있는 그런 개념"

The answers on the dashboard (2026-11-28):

- OD-173 (own words): "내가 전체를 아는 봇을 둔적이있는데.. 그게 Neuro임.. 그래서 지금의 CBOT이 있는 것임.. 다만 그런 구조를 lico에 바로 심을 수는 없고 향후 lico가 성숙하면 도입할 것임.. 지금 상태에서는 안 섞이는 권장 A 방식만 그래서 고려하는 것임." So: **no all-knowing Bot; only the Bots that do not mix: one for each directory.**
- OD-174, A: **read only.** It reads the files of the folder the session in front works in (through the viewer the window has) and that session's conversation (the record text of P19), and it asks a session through Send to, as a person would. It changes no file and no session by itself.
- OD-175, A: **the person chooses the program when pinning the Bot, and the choice is kept with the Bot.**
- OD-176 (own words, the answer to where the one-touch place stands): "고정 봇은 물리 작업 디렉토리가있을 때, 거기에서 봇을 생성하면 lico 공간에 unique한 고정 URL이 생기고, 그 URL로 refer할 수 있음. 그래서 물리 디렉토리와 직접적으로 엮임. 다만 문제는 해당 물리 디렉토리가 사라졌을 때 문제인데, 일단 생성 시점의 URL은 계속 유지하며, 물리 디렉토리 이전에 smooth 하게 함께 이전할 수 있음. 정적 html 이 이동 되는 것과 비슷. 기본적으로 사서와 비슷하고 장기 메모리 관리 향후 CBOT에 있는 KB 개념과 비슷하게 프로젝트 내부 진행 상황이라거나 장기 메모리 역할, 그래서 속도가 빠르고 근거 기반의 스크립트로 보조되어서 정답을 응답하거나 기존 기록을 빠르게 찾아서 응답해주는 역할 이게 없으면 agent 들이 계속 뭔가를 찾으면서 실수를 하게 되기 때문에 존재함. 아무튼 그런 목적이고, 봇은 한 work directory에 하나가 기본값이고 더 늘릴 필요는 없다고 보고, 대화세션 형태 모양의 탭이지만 가장 앞에 항상 존재하고 어떤 agent인지 탭에 표시가 되고 그 다음에 고정된 아이콘이 표시되는 형태임. 다만, api provider는 같을 수 있음. 가령 (an example path follows and the answer ends there on the dashboard)" (the example path is left out of this file).

## What the owner will be able to do

1. In a work directory, **pin a Bot** (by the window, and by `lico bot pin DIR --program claude|codex|agy`). The Bot gets an address that is its own for ever, `lico://bot/<id>`, and that anyone (a person, a session, a script) can name to refer to it.
2. The Bot **always lives**: the memory guard never closes it, the host brings it back after a restart of the host or an exit of its program, and a lost sign-in is shown by the key of P23, not hidden.
3. The Bot is the **first tab** of the tab row, always there, a conversation tab that shows **which program** it runs and then **a fixed icon** (the program may be the same for many Bots, so the address and the directory tell them apart).
4. The Bot works like a **librarian**: it answers the questions about its directory (what was done, what was decided, where it is written) **fast and from evidence**, helped by scripts that search the directory's plans, reports, commits and earlier conversations and return places (file and line, commit, conversation and time), and it says so when there is no evidence. It only reads (OD-174).
5. **Move the directory with its Bot**: `lico bot move <address> NEWDIR` keeps the address and the Bot's memory (like a static page that is moved); a directory that is gone leaves the Bot and its address in place and says "directory missing".

## Design (the lead's defaults from the answers; the owner may change any)

- **D1 One for each work directory.** A second pin of the same canonical directory is refused (`bad_request`, the reply names the first Bot). No Bot above or across directories (OD-173).
- **D2 The address.** `lico://bot/<id>`, `id` = 12 lowercase hexadecimal digits from the system's random source, made once, never reused, never changed by a move, a rename or an unpin of another Bot. It is shown in the address bar when the Bot's tab is in front and is what a session names to ask the Bot.
- **D3 The record of a Bot** is a sidecar file of the state folder, `bots.json` (owner-only, replaced atomically, like the registry; a file that cannot be read stops nothing but is said): `{"bots": [{"bot": id, "dir": canonical path, "session": session id, "program": "claude|codex|agy", "created_at": ms}]}`. The session is an ordinary session started in `dir` through the usual creation, so everything a session has (sign-in, memory limits, model picker, record) is the Bot's too. The host's reply of `session.list` names the Bot of a session (`bot`: the id, and `bot_dir_missing: true` when the folder is gone), so the window needs no second call.
- **D4 The program is chosen at pinning** and kept in the record (OD-175); the same program and account may serve many Bots.
- **D5 Always alive.** (a) The guard's close plan skips a pinned session as if its id were in `auto_close_off`. (b) The host's keep-alive step (the step that runs the guard) finds a pinned session that is not running and was not closed by the person, and resumes it through the guard's own paced queue (one at a time, the same gap). A session the person closed (`session.close` by the person, `Unpin`) is not resumed. A Bot whose directory is missing is not resumed (its program would run in nothing).
- **D6 Read only (OD-174).** The Bot's session starts in the mode that asks before it writes (`default`), the role text (D8) says it only reads, and an approval request that arrives is for the person to see, never answered by the host. Whether the programs offer a stronger refusal of writes is measured in P28c and reported; nothing is claimed before.
- **D7 The tab.** In the window the pinned Bot's tab is the first of the tab row whatever the order of the others, has no close cross (the way to stop it is Unpin), shows the program's picture and then one fixed Bot icon. The wording of any new menu line is shown to the owner word for word before the window phase is built (the owner's rule of 2026-11-18).
- **D8 The librarian.** At pinning the host sends the new session one first input, as the person's own, that says what the Bot is for and how to answer: only read, answer from evidence with the place named, say "no evidence" when there is none, search with `lico bot find`, and read a session's conversation with `lico bot session`. The scripts are commands of the same executable, bounded and read-only: `lico bot find ADDRESS TEXT` searches the Bot's directory (names and lines of text files under a size bound, `git log` messages), the plans and reports found by name, and the earlier conversations of that folder known to the Chats index, and prints places, never contents beyond a few lines; `lico bot session ADDRESS SESSION` prints the cleaned record of one session of that folder (the text of P19, newest part under a bound).
- **D9 Moving.** `lico bot move ADDRESS NEWDIR` checks that `NEWDIR` is an existing directory that holds no other Bot, writes the new directory in the record, and makes the Bot's program run in the new folder. Whether the same conversation can go on there depends on the program (Claude keeps a conversation under the folder it was held in): P28d **measures** this and, where it cannot, goes on in a new session from Lico's own record (the continuation of P19) under the **same address**. The address never changes.

## Steps

**P28a - the host (product 0.9.20)**: `bots.rs` (the record, the address, pin/unpin/list, the keep-alive), the three operations `bot.pin`, `bot.unpin`, `bot.list` (protocol tables, parity, the Python mirror, the guide), `lico bot pin|unpin|list`, the guard's exemption and the keep-alive resume, `bot` in the entries of `session.list`.
**P28b - the window (0.9.21)**: the first tab with the program's picture and the Bot icon, no close cross, the address in the address bar, `Pin a Bot here` and `Unpin` in the right-click menu of the Directories, the address typed in the bar opens the Bot's tab.
**P28c - the librarian (0.9.22)**: the first input at pinning, `lico bot find`, `lico bot session`, and the measure of what each program can be told to refuse (writes).
**P28d - moving (0.9.23)**: `lico bot move`, the missing-directory state, the measure of a conversation across folders per program and the continuation where it cannot go on.

Each sub-phase is one commit on the branch with its tests, its mutation checks on the new lines, the changed-files suite, the changelog, the manual and a report in this document's "Report", and the patch rise.

## Acceptance

| Acceptance | Checked by |
|---|---|
| A pin makes one Bot, with an address of the form `lico://bot/<12 hex>`, a session in the directory, and a second pin of the same directory is refused naming the first | Python test over the real host with the double of the program (P28a) |
| The record survives a restart of the host; the session is resumed by the host without anyone asking; a session the person closed is not | the same test, restarting the host (P28a) |
| The guard's auto-close, switched on and with a red memory reading, closes an ordinary session and not the pinned one | Rust unit test of the plan, and the test through the host (P28a) |
| `session.list` names the Bot of a session and flags a missing folder; a stray field or a bad address is refused | the parity test and the schema checks (P28a) |
| The window shows the pinned Bot first, without a cross, with the program's picture and the icon, in both themes | the real window test with the screens looked at (P28b) |
| `lico bot find` returns places with evidence, nothing outside the Bot's directory, bounded in time and size | tests with a fixture directory and the Chats index (P28c) |
| A moved directory keeps the address and the Bot answers from the new folder | the measure and the test per program (P28d) |

## Personal data and security

- Rules S1 to S12 of `05_security.md` as they apply to a local socket host: the new operations are on the same owner-only socket and the same HTTP door as every other, take the same strict field checks (unknown fields refused), and return no secret.
- The `dir` of a Bot is a canonical path the person gave; the host reads it with the same bounds as the folder viewer (no link followed out of the directory, no read above a size bound) and **writes nothing in it**: the record is in the state folder, not in the project.
- `lico bot find` and `lico bot session` print places and bounded text from files the person already has; they never print a secret file (the names the folder viewer already refuses are refused) and never send anything out of the machine.
- A Bot's address names a Bot, not a path: a session that names an address that does not exist gets `not_found`, never a guess.
- Personal data in a record is not copied: the Bot reads the files and the records where they are.

## Manual inspection

The owner's own: pin a Bot in a real work directory, see it first in the row with the program and the icon, close the window and open it again (the Bot is back), ask it where something was decided and check the place it names (G3, with a real account).

## Questions (dashboard, not here)

None block P28a. The questions that would come later are cards when they arise: the words of the window's menu lines (shown word for word first, P28b), and what to do with a Bot whose program cannot refuse writes (P28c, after the measure).

## Not in this phase

- A Bot that knows more than one directory (OD-173: later, when Lico has matured).
- Writing, by the Bot, of any file or any session (OD-174).
- The Bots tree of virtual folders (P21, a draft of its own).

## Report

(not started; P28a is being built)
