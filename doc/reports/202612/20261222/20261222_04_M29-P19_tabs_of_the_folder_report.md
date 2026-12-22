# M29-P19 Report: The strip shows the tabs of the folder

- Status: done
- Version: 1.0.0
- Plan: [20261222_04_M29-P19_tabs_of_the_folder_plan.md](../../../plans/202612/20261222/20261222_04_M29-P19_tabs_of_the_folder_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P19-tabs-of-the-folder`
- Base: `main` (`432c692`, `lico 0.9.94`)
- Program version: `0.9.95` (no component changed)

The owner's words of 2026-12-22: the biggest problem now is that the tabs of other work places are all shown together; once the folder is decided, the sessions that belong to it are to be shown, the browser tabs and the terminals among them, where a terminal opened there may stand in another folder inside.

## What the person gets

| What the person does | What happens |
|---|---|
| Works in a folder (the left side lists it) | the strip holds the conversations, the terminals and the browser pages of that folder, and none of another folder |
| Walks into a sub-folder of a project (a folder under a git repository) | the same tabs: the project is one place |
| Goes to another folder on the left | the strip changes to that folder's tabs at once; the tab in front stays until another tab is pressed |
| Opens a terminal or a browser page | it belongs to the folder the left side listed at that moment, wherever its shell goes afterwards |
| Opens a conversation from Chats or Bots, or presses the box | the conversation comes to the front and the left side goes to its folder, so its neighbours are shown with it |
| Has a conversation of no folder (Bots place, Local LLM) | its tab is in every folder; its slide switch pins it into the folder on the left as before (card OD-237 asks whether this should change) |
| Has conversations in other folders that wait (an approval, an unread answer) | a small box at the right end of the strip says how many, approvals first; a press goes to the first |
| Lists a folder of another computer (ssh) | the tabs of that computer are shown, whatever folder of it is listed |
| Runs the window against an older host | every tab, as before |

No session is closed or stopped by any of this; a tab that is not shown is still open and is in the Chats tab.

## How

The window reads no disk for its tabs. The host says, in one word (`workspace`), the folder a tab belongs to: nothing for a session in no folder; for a folder of this machine the root of its project (the nearest folder at or above its real path that holds `.git`, else the folder itself); `HOST:` for any folder of another machine. The word is on every line of `status` (of the repository a worktree was made from, else of the session's folder), in the answer of `folder.list` (one function for the socket, `POST /v1` and `GET /v1/files`), and on every line of a terminal and of a browser tab. A folder is looked at once and remembered, and again each time the person lists it, so a repository made since is seen when the person goes there.

A terminal and a browser tab have no folder of their own to tell them by, so the one that opens the tab says where it stood: `terminal.open`, `browser.open` and `browser.reopen` take `workspace`, and a decorator in the host (`workspace::Tagged`) keeps `tab -> workspace` beside the operations of the two components, which are not changed. A tab an agent opens with its tool `pane` gets the word of that agent's session from the host.

The window compares two words: a tab is drawn when it is in front, when it is of no folder, when its word is the word of the folder the left side lists, or when either word is not known (`folder_tabs.rs`, 5 lines of rule). The conversations elsewhere that wait are counted from the same rows and drawn as one box that is a tab press on the first of them.

Two defects were found by the test with the real window and repaired:

- The box was counted but not drawn: a conversation that began to wait had no line in the strip, so the strip was "unchanged" and no frame was owed. What the box says is now part of what makes the strip change. A unit test holds it (red without the repair).
- A Bot let go by its switch while in front kept the address of its old folder until its tab was pressed again (older than this phase; with the strip of a folder the person meets it at once). The left side and the address now follow the conversation in front when the host moves it.

One defect was found by the tests of parity: `GET /v1/files` answered without the word, because HTTP had its own copy of the listing; socket and HTTP now share one function.

## What was tried and given up

- Tabs of no folder only in a place of their own: 67 of 898 tests failed, among them every test of the slide switch; the left side has no line for that place. Given up for the rule above; the question is the card OD-237.
- `HOST:FOLDER` for a folder of another machine: a session is given its folder there as it was written (`~/projects/x`) and the left side lists the folder as that machine resolved it, so the two never agreed. The machine alone is the word.
- A test file of its own (`tests/test_folder_tabs.py`): it raised six fan-out ratchets of `tests/test_selection.py` by one. The ratchets were not raised: the host test went to `tests/test_folders.py`, the window test to `tests/test_tab_place.py`.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `20261222-153743` (`suite run --changed --receipts`), the design given up | 898 tests, 194 files | 67 failed, 831 passed | 303.3 s, 1,276.2 MiB of 1,536 MiB |
| `20261222-155215` (`suite run --changed --receipts`), the rule as built, before the window tests stood in their folder | 895 tests, 193 files, 1 file left out by receipt | 14 failed, 881 passed (12 window tests that started outside the folder of their sessions, one fan-out ratchet, the box not drawn) | 208.1 s, 1,143.4 MiB of 1,536 MiB |
| `20261222-161123` (`suite run` of the 12 files changed or moved) | 38 tests, 12 files | **38 passed** | 18.1 s, 1,020.1 MiB of 1,536 MiB |
| `pytest` of the guards (`test_selection.py`, `test_no_hidden_characters.py`, `test_size_ratchet.py`, `test_tab_press_rule.py`) | 62 tests | **62 passed, no ratchet raised** | 20.5 s |
| `cargo test -p lico-gui --lib` | 733 tests | **733 passed** | 5.8 s |
| `cargo test -p lico-host --lib` | 418 tests, 12 of them marked to be left out | **406 passed** | 19.1 s |
| The regression test of the box without its repair (`the_window_is_drawn_again_when_what_waits_elsewhere_changes`) | 1 test | 1 failed, as it must | under 1 s |
| `cargo xtask stale`, `cargo xtask verify` and `cargo check --workspace --all-targets` | every receipt of a component | **0 stale, every receipt matches its inputs; no warning** | - |
| `20261222-161237` (`suite run --changed --receipts`), before the documents and the version | 573 tests, 143 files, 51 files left out by receipt | **573 passed** | 151.2 s, 1,220.7 MiB of 1,536 MiB; its build 29.6 s |
| `20261222-161727` (`suite run --changed --receipts`), the tree of the commit | 897 tests, 193 files, 1 file left out by receipt | **897 passed, no guard raised** | 188.4 s, 1,087.4 MiB of 1,536 MiB; its build 30.2 s |

The last run took 188.4 s because a change of the host's request rules, of the version and of the window selects 193 of the test files. The limit of 180 s is for a cold run of the whole suite on a quiet machine and was not judged by this run; the limit of the commit hook is 300 s.

Five pictures of the real window are kept beside the logs in the scratch folder of this phase (`screens/folder_tabs_1..5_*.png`): the first project (two conversations and the tab of no folder), the same with a terminal and a browser page opened there, the second project (its conversation, the tab of no folder, its terminal), the box `1` at the right end when a conversation of the first project has an unread answer, and the first project again after the press on the box.

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `workspace_tests.rs`: four unit tests | the word of a folder (root of the project, plain folder, missing folder, another machine, no folder); a repository made since is seen when the folder is listed again; the status line says the word; the host keeps the word of a terminal or browser tab beside it, says it on every line, forgets it after the close and refuses a bad one |
| `folder_tabs_tests.rs`: six unit tests | which tab is drawn for which folder (front, no folder, unknown words); the strip of a folder; an older host and a window without a strip show every session; the count of conversations elsewhere, approvals first; the window is drawn again when that count changes; an open says the folder of the left side |
| `tests/test_folders.py`: one test with a real host | status, `folder.list` and the lines of terminals say the same word; the protocol's schema takes them; a bad word is refused with `bad_request`; a listing takes no word |
| `tests/test_tab_place.py`: one test with a real window | two projects with conversations, a terminal and a browser page: the strip of each, the tab in front that stays, the tab of no folder in both, the box and the press on it |
| `tests/test_local_ssh_window.py` | a conversation of another computer is no tab among the folders of this one, and is one once the person picks that computer on the left, whatever folder of it is listed |
| `tests/test_bot_switch_window.py` | a slide pins into the folder the left side went to; a Bot let go while in front gets the address of the Bots place without a second press |
| `tests/test_left_directory_sidebar.py` | the tab in front keeps its place when the left side goes to another folder and goes with its folder once another tab is in front |
| 9 other window tests (dashboard, peer reply, session comms, bots tab, tab drag, collapsible cards) | unchanged in what they check; their window now starts in the folder of their sessions (`last_in` of `tests/gui_helpers.py`), as the window of a person who works there |

## Personal data and security

`workspace` is derived from what the caller can already read (`cwd` of a session, `cwd` of a listing). The word sent with an open is kept and said back and nothing is done with it on the disk; it is refused when longer than a path with the name of a machine or when it holds a control character. The host looks for `.git` only at and above a folder it was already asked about. No new operation; an agent's tool gets the word from the host, never from the agent.

## Limits

- Not tried on the owner's desktop: his host was started before this build and says no `workspace`, so his window shows every tab until the host is started again (the owner's own step; no live process was touched).
- A folder under no repository is its own place: a conversation started there is not shown when the left side walks into one of its sub-folders, unless it is in front. Drawing it "at or below" would put a conversation started in the home folder into every project.
- A linked git worktree walked into on the left is its own root; a session Lico made in a worktree belongs to the repository it was made from.
- Another computer is one place; its folders are not told apart.
- `lico browser open` on the command line says no folder, so that page is shown in every folder.
- A session made by someone else (the command line, an agent's tool, the socket) in another folder is no tab until the left side goes there or it asks for the person.
- The roots are remembered until the host stops, except for the folders listed again.
- The tabs of a Call Room are shown in every folder.
- The box says a number and a mark; it does not name the folders.

## Open

- OD-237: tabs of conversations in no folder in every folder (as built) or in a place of their own.
- OD-235: where a tab that is opened again stands. OD-236: the middle dot in 63 places of older code.
