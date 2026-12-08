# M27-P04 Plan: The Project Window (Dashboard Icon, One Bot For Each Directory, A Simpler Left Side)

- Status: draft (2026-12-09; the owner answered the card OD-216 with the chat words "권장대로 진행", which is option A: the plan first, every text of the window written word for word below for the owner to read, the build after the owner's word for the branch prefix `phase/M27-P04-`)
- Version: 1.0.0
- Branch: `phase/M27-P04-project-window` (not made yet; this plan is on `doc/M27-P04-plan`, which starts from the P02 line `0f95c37`)
- Follows: [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) 2.2.1 (R1, F12; the row P04 is **replaced** by this plan: not a fixed first tab but an icon), [P02](../20261208/20261208_04_M27-P02_decision_cards_reach_agents_plan.md) (the cards this window shows), the pinned Bots of M25-P28a/P37 (`bots.rs`, `ipc/bots_ops.rs`)
- Version of the program: `0.9.38` (the patch rises by one; P03, the bridge to the present dashboard, becomes `0.9.39` when it is built, because the owner chose to see the window first)
- Waits on: the owner's word for the prefix; and the owner's reading of the texts and of the three questions at the end

## The owner's words (2026-12-09, in the chat; the plan is built from these and from nothing else)

1. The Dashboard is opened from an **icon of the toolbar** and belongs to the **current work directory**. There is no "create a project": each work directory is a project. The git manager (latest log, tags, diff) is the **next milestone**.
2. **One Bot for each work directory** (an assistant that does not collide with the conversation sessions). The tab shows the plain name **Bot**, the hash is internal, the person may rename it, and the pin switch keeps the name. Rename is a line in the **right-click menu that has Model and Effort**.
3. `lico://bots` is no longer a place to work in: the left side has **Directories, Chats, Bots**. The Bots tab is the **index of the open Bots**, the most recently connected on top (like Chats); a click goes to that workspace; the Bot is the librarian one asks about the project. A Bot's address **is its path**: `lico://bots/<absolute path of the project>`. So one project, one git root, one Bot, one Dashboard. `lico://bots/` itself (the root) is the place of the **global Bots**: any number, tied to no project.
4. The toolbar: `Account` , `Bot session` `New Session` , `Search words` `Open Browser` , `Dashboard` ,,,, `Theme` (a comma is a gap of about half an icon; Theme at the right edge).
5. **Remove** the folder shown in the session's own status line under the chat (the second line from the bottom of the window, the path bar, is the one source); **no** "activate a Bot" or "activate a directory"; the Directories list needs **no** path header and no `lico://bots` path; **no** `+ New chat` row (the icons make sessions and Bots).

## What this phase is for

After P02 an agent can ask a card and the answer reaches it, but the person has nowhere in Lico to see the cards, and the Bots are still a place with unlimited sessions and a hash for a name. P04 gives the person one simple picture: the **directory** is the project; it has one **Bot** and one **Dashboard**; the left side shows only what a person needs to start; and the toolbar is in three groups the person can learn (account, session, find) with the Dashboard after them.

## What is already there (found in the code, so that nothing is built twice)

- **A Bot for each directory exists**: `bots.rs` keeps `bots.json`, one record for each work directory (`of_dir`), at most 64, an address `lico://bot/<12 hex>` made once and never changed, a Bot that always lives (`keep_alive` resumes it), `bot.pin`, `bot.unpin`, `bot.list`, `move`, and the pin switch of a session that is there already (P37). Its name is made from the folder's name today. So **P04 does not make a new kind of session**; it changes how the person reaches the Bot and what the address and the name are.
- **The toolbar** is `toolbar.rs` `toolbar_entries`: Accounts, New Bot session (a session with no folder), New session, Open browser, Theme, Search words; the spacing is `toolbar_spacing`. The icons are drawn from rectangles in `icons.rs`.
- **The left side has two tabs** (`sidebar.rs`: `[ Directories ]` `[ Chats ]`, "M22-P03: no third tab"): the owner's new words bring a third tab back, on purpose. Directories shows a row `+ New chat` (`newchat.rs`, `newchat_draw.rs`, the modal) and a place `Bots  lico://bots`.
- **The path bar** (`pathbar.rs`) is the second line from the bottom and is never empty. **The session strip** (`telemetry.rs`) is the line under the chat and carries the session's folder and, for a Bot, the place.
- **The right-click menu of the chat** (`chatmenu.rs`, M25-P14c) has two lines, `Model: ...` and `Effort: ...`, for Claude, Codex and agy sessions. **Rename** exists as F2 (`confirm.rs`, `Act::Rename`, the host op `session.rename`).
- **The board and the cards** are in the host (P01, P02): `board.show`, `decision.list`, `decision.get`, `decision.answer`, all socket-only; the window reaches the socket through the driver port as the other windows do.
- **A model for a window of its own**: the `Search words` window (`words_ui.rs`, M25-P28e) is opened by an icon and is a tab-like screen with a list and a state; the Dashboard follows its way of being built.

## Decisions (the lead's reading; the owner may change any)

- **D1 The toolbar order and gaps** are exactly as in the owner's words. The gap before each of the groups `Bot session`, `Search words`, `Dashboard` is half an icon's width; inside a group the spacing stays as it is today; **Theme** sits at the right edge and never joins the others, and if the window is too narrow the groups close up from the left, Theme staying at the right. The Files panel's own buttons still follow the icons.
- **D2 The Dashboard of a directory.** The icon opens the Dashboard of the **directory of the active session**, else the directory the Directories tab shows; with neither, it shows the line in the texts. One Dashboard for each project: pressing the icon again goes to the one that is open. It is a tab of the window like the Search words window, closed with the tab's close button, not fixed. The project is the host's finding from the folder (`project.show`), never typed.
- **D3 What the Dashboard shows (a first slice that is useful).** The project's path; four counts (open, waiting for a session, answered and told, stalled) drawn as one bar of four colours with the numbers; the cards in pages of 50, **open cards first**, then the answered ones; for each card its title, who asked and how long ago, its body in a fold, the options with their pros and cons and the recommendation marked; the state of the telling of an answered card (told, seen, stalled) and the time from answer to ack. Not in this phase: the other charts of the milestone row (tasks by state, a history of times), `Pause`, the tree of sessions of the old row; they come with the phases that have the data (P07 and later) and are said so in the report.
- **D4 The person answers in two steps, never one click.** A click on an option selects it; the person may type a note; the button `Send answer` writes it (`decision.answer`). An answer cannot be taken back (an answer is append-only), so one stray click must not write it; `Other` lets the person write their own words. The window is the one place besides the terminal command where the person's answer is written (P01, P02).
- **D5 The Bot button (the robot) is "go to this directory's Bot, or make it".** With a directory (the active session's folder, else the one the Directories tab shows): if it has a Bot, the button **goes to it** (its tab opens or is focused; a Bot that was closed by the person is resumed as `keep_alive` does); if it has none, the button opens the one picture of the new-session wizard that chooses the program, with the folder fixed, and makes the Bot with `bot.pin`. It never makes a second Bot for the same folder: the host refuses (`of_dir`) and the window does not offer it. With **no** directory (a session of the global place) the button makes a **global Bot** as today.
- **D6 The name and the address.** A Bot made from now on is named **Bot**; the person renames it (D7) and a rename is kept, also by the pin switch. Its **address is `lico://bots/<absolute path>`** (a global Bot: `lico://bots/` and its number among the global Bots in the tab only); the 12-hex id stays in `bots.json` and in the Bot's memory address and **is never shown** in the window. A Bot that exists today keeps its name and is not renamed, moved or closed by this phase.
- **D7 Rename** is a third line **`Rename`** in the right-click menu of the chat, below `Model` and `Effort`; it opens a small window with one field (the same path as F2, op `session.rename`). An empty name goes back to `Bot` for a Bot (to the program's name for another session). The menu stays for Claude, Codex and agy sessions only; a terminal, a browser tab and a local model are renamed with F2 as now.
- **D8 The Bots tab.** The third tab of the left side. It lists the **open Bots**, the most recently connected on top, one line each: the name, the end of the path, and a small mark that says running, resting or blocked. A click goes to that workspace: the Directories tab shows the project's directory and the Bot's tab is focused. The global Bots are listed after the project Bots under the line `Global`. The list is read from `bot.list` (one call when the tab opens and when a Bot is made or closed; never by a timer that draws).
- **D9 What leaves the window.** (a) the folder in the session strip (the path bar keeps it; the strip keeps the state and the place word only for a Bot on another machine, as now); (b) the row `+ New chat` and its modal, and the sentence that points to it (the file `newchat*.rs` is deleted if nothing else uses it; the host's resume is not touched); (c) the place `Bots  lico://bots` and the path header of the Directories list; the path bar still says the full path; (d) the old "Bot session" wizard title in the menu stays for the global Bot. Nothing of the host is removed: only the window changes, so every control that exists for a script stays.
- **D10 No new host operation** unless the first build shows one is needed: `bot.list` and `board`/`decision` operations are enough. The one host change is the **address** (`lico://bots/<path>`) in `bots.rs` (a leaf; the old `lico://bot/<hex>` is still read and is the memory address), and the default name `Bot`.
- **D11 The version**: `0.9.38`; the tests of the toolbar and of the geometry are in Rust (`ui_dump` has the exact boxes); the chat menu, the Bots tab and the Dashboard are checked by the picture the window draws (a private run, a screenshot for each), not only by code.

## Steps

- **S0** this plan; the owner reads the texts and answers the three questions; the owner's word for the prefix.
- **S1 the address and the name** (`bots.rs`, `ipc/bots_ops.rs`): `lico://bots/<path>` formed and read, the old form still read, the default name `Bot`, a rename kept; unit tests; the leaf stays a leaf and the cycle guard stays 56.
- **S2 the toolbar**: the order, the gaps, Theme at the right, the Dashboard icon drawn from rectangles (a page with four bars); `toolbar_spacing` taught the groups; the geometry test pins the order and that no two groups touch.
- **S3 the Bot button and the one-per-directory rule** (D5) in the window; the refusal words of the host shown when it refuses.
- **S4 the Bots tab** (D8): the third tab, the list, the order, the click, the empty line; the earlier "no third tab" test of M22-P03 is changed on purpose and says so.
- **S5 the removals** (D9) and the right-click `Rename` (D7).
- **S6 the Dashboard tab** (D2, D3, D4), pages of 50, the answer in two steps; opens from the host's `decision.list` and `board.show` only.
- **S7 checks**: the window on a private host with the doubles (never the running host): a picture for each screen (toolbar, Bots tab, the menu with Rename, the Dashboard with open, answered and stalled cards, the empty Dashboard, a window too narrow); hand mutation of the rules (one Bot for a folder, the order of the Bots tab, the answer needs the second step, a stale card is refused, the strip no longer shows the folder); the first paint of the Dashboard with 5,000 cards measured against the target (**under 0.5 s**, the first page only); the suite in receipted chunks; no limit raised.
- **S8 the patch**: `lico 0.9.38`, CHANGELOG, README line, the report of this plan, PLAN and the milestone row, the binary rebuilt (`~/bin/lico`).

## The texts of the window (word for word; the owner reads them before anything is built)

**Toolbar** (the word shown beside the buttons when the pointer is over one; the order is the order of the buttons):

| Button | Word |
|---|---|
| person | `Accounts` (when there is none: `Accounts: none yet, add one to use Claude or Codex`, as today) |
| robot | `Bot` (when the directory has a Bot: `Go to this folder's Bot`; when it has none: `Make a Bot for this folder`; with no folder: `New global Bot`) |
| plus | `New session` |
| magnifier | `Search words` |
| browser | `Open browser` |
| page with four bars | `Dashboard` (with no folder: `Dashboard: open a session in a folder first`) |
| theme, at the right | `Theme: <name>` (as today) |

**The Bots tab**: the tab's word `Bots`; the group line for the global ones `Global`; each line: `Bot` (or the name the person chose), then the end of the path, then the mark (`running`, `resting`, `blocked`). Empty: `No Bots yet. Press the robot to make one for this folder.` A Bot whose folder is gone: `folder missing` instead of the path's end.

**The right-click menu of the chat**: `Model: <the one that runs>`, `Effort: <the one that runs>`, `Rename`. The window of the rename: title `Rename`, the field holds the present name, the hint line `Enter saves, Esc cancels. Empty goes back to Bot.`; for a session that is not a Bot the last sentence reads `Empty goes back to the program's name.`

**The Dashboard**:

- The head: `Dashboard  <full path of the project>`.
- The counts: `Open 3   Waiting 1   Answered 5   Stalled 0` (each number in the colour of its part of the bar).
- When there is nothing: `No decisions are waiting for you.` When the board has no card at all: `No cards yet. An agent in this folder asks here with the tool decision.`
- A card: the title; the line `Asked by <session name>, <time> ago`; a fold `Details` for the body; the options as lines `A  <text>` with `For: <pro>` and `Against: <con>` when they have them, the recommended one marked `recommended`; the lines `If nobody decides: <text>` and `Not approved: <text>` when they have them; the last option `Other (your own words)`.
- Answering: `Choose an option, add a note if you like, then press Send answer.`; the note field's hint `Note (optional)`; the button `Send answer`; after it `Answered: <option>. The session is told.`; a card that changed meanwhile: `This card changed. Look again.`
- The state of an answered card: `Told to <session name>`, `Seen by <session name> after <time>`, `Waiting for a session of this project` (no live session), `Stalled: no confirmation after 10 minutes`.
- No folder: `Open a session in a folder, then press Dashboard.`

## Acceptance

| Acceptance | Checked by |
|---|---|
| the buttons are in the owner's order, a gap of about half an icon before `Bot`, `Search words` and `Dashboard`, none inside a group, Theme at the right edge also in a narrow window | the geometry test (`ui_dump`); a picture of the wide and of the narrow window |
| a directory has at most one Bot; the robot goes to it; a second one is never made | host test (`of_dir`), window test, mutation |
| a Bot made now is named `Bot`, shows no hash anywhere in the window, keeps a rename and the pin | unit tests; a picture; a search of the window's text for the 12 hex of the Bot |
| `Rename` is the third line of the chat menu and renames the session | window test; a picture of the menu and of the field |
| the Bots tab lists the open Bots, the most recently connected first, a click goes to the project's directory and the Bot's tab | window test with three Bots; a picture |
| the strip no longer shows the session's folder; the path bar does; `+ New chat`, `Bots  lico://bots` and the path header are gone | window tests; a picture; a text search of the old words in the window |
| the Dashboard of a project shows its cards with the options, pros and cons, the recommendation, the counts and the telling state; open cards first | the doubles' cards on a private host; a picture |
| an answer needs the second step and is told to the asker; a stale card is refused with the words above | window test; the host's answer row; mutation |
| first paint of the Dashboard with 5,000 cards under 0.5 s (the first page only) | measured on a private host, written with the range |
| the suite is green; no file over 800 lines; no limit raised; the cycle of the module graph stays 56 | the suite in chunks; `xtask graph` |

## Personal data and security

S1 the Dashboard shows a card's text through the existing redaction and nothing else of the board; S3 the project is the host's finding from the folder, never typed; the answer is a socket operation written by the window after the second step, and a script that owns the socket can still send it (the trust of the socket is P10's, said again in the report); the address with a path puts a path into the Bots tab, which is the person's own screen and goes nowhere else; the screenshots of the private run contain no real project, no account and no conversation.

## Manual inspection (the owner)

What: the window on a private run with the doubles. Looks right when: the toolbar is in the order above with Theme alone on the right; the Bots tab lists a Bot named `Bot` for a folder and the robot goes to it instead of making another; the right-click menu has `Rename`; the session strip has no folder and the line above it has the full path; the Dashboard shows an open card and one answer reaches the asking session. Generating command: written in the plan's report when it is built.

## Risks, said to the owner

- The third tab is the old third tab back: M22-P03 removed a third tab on purpose to keep the left side simple; the owner now asks for it, so the test that said "no third tab" is changed on purpose.
- Removing the folder from the strip means a session whose path bar is on something else (the pointer is over a file) does not show its own folder for a moment; the path bar returns to it when the pointer leaves, as it does today.
- A Bot that exists today keeps its hash-made name and its old address in `bots.json`; only new Bots are named `Bot`. If the owner wants the old ones renamed, that is one line of the report's list and a command, not a hidden change.
- The Dashboard of the first slice has no charts but the four counts; the other charts need data that later phases produce.
- The answer written by the window has no undo (an answer is append-only); P05 brings "reopen with one click".

## Questions for the owner (each has the lead's default above; the card of each is posted when the owner wants to change it)

1. **A global Bot when the person is in a folder.** The robot goes to the folder's Bot. Where does the person make a **global** Bot (tied to no folder, as many as wanted)? The default: the robot makes a global Bot only when no folder is current; and the Bots tab has a last line `New global Bot`. Say if the person should make it another way.
2. **Does the Bots tab line need a right-click `Rename` too**, or is the chat menu's `Rename` enough? The default: the chat menu only, and a click on a Bots line goes to the Bot, where the menu is.
3. **Answering is two steps** (choose, then `Send answer`) because an answer cannot be taken back. Say if the owner wants one click as on the present dashboard.
