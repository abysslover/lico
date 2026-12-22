# M29-P22 Report: A picture at the front of every tab

- Status: done
- Version: 1.0.0
- Plan: [20261222_07_M29-P22_tab_pictures_plan.md](../../../plans/202612/20261222/20261222_07_M29-P22_tab_pictures_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P22-tab-pictures`
- Base: `main` (`0c248ce`, `lico 0.9.97`)
- Program version: `0.9.98` (`lico-gui-terminal 0.0.2`)

The owner's chat messages of 2026-12-22: a small picture of the agent at the very front of each tab, the terminal and the browser tabs likewise; a favicon only if it is not heavy, and the browser picture in its place if a favicon can be abused.

## What the person sees

| Tab | Before (`0.9.97`) | Now |
|---|---|---|
| A session of Claude, agy, Codex | `C/name`, `A/name`, `X/name` | the picture of the program, in the colour of its card in Chats, then `name` |
| A Local LLM session | `L/name` | the chip, then `name` |
| A Bot session | `B/name` | the robot, then `name` (the slide switch stays) |
| A terminal | the text of a prompt, then the name; the picture of an agent only while one ran in it | always a picture: the agent's while one runs, else the terminal's |
| A browser tab | a globe written as a character, with a letter for a local tab | the browser picture; orange for a local tab |
| A Call Room | its sign and the two names | the same |

## The favicon

Not built, by the owner's second message. A favicon is a picture the page chooses, and showing it has two ways of abuse: the window or the host would decode a picture file of a stranger (decoders of ICO, PNG and SVG files are a known way in), and a page could show a picture that looks like one of Lico's own in the strip the person takes for Lico's. Its cost was therefore not measured. A browser tab shows the browser picture.

## How

The pictures are the ones the window already draws from rectangles (`lico-gui-primitives`, `icons`); a tab draws its picture in a square of the height of the tab and starts its caption after it. `tab_picture` chooses the picture and its colour where `tab_caption` chose the letter, by the same rule. The terminal component gives a picture for every tab (`paint::tab_picture`, `paint::strip`) and its caption no longer begins with the text of a prompt (`screen::caption`; `screen::without_prompt` is gone). The strip records where it drew each picture, and the state says it (`tabs.items[].picture`, `picture_rect`; `tabs.browser_items[]`; `terminal.tabs[].picture`).

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `cargo test -p lico-gui --lib` | 733 tests | all passed | 5.82 s |
| 7 test files with a real host and a real window on a private display, picture kept (`20261222-172421`) | 44 tests | **44 passed** | 36.9 s, 975.4 MiB |
| `cargo xtask test lico-gui-terminal --record`, `cargo xtask verify`, `cargo check --workspace --all-targets` | 1 component, every receipt, every target | **ok; every receipt matches its inputs; no warning** | under 1 min |
| `20261222-172742` (`suite run --changed --receipts`), first run of the gate | 344 tests, 90 files, 1 file left out by receipt | **343 passed, 1 failed**: the new check of the pictures in `tests/test_tab_place.py` read the strip once, before the window had drawn the browser tab into it (4 pictures of 5) | 92.4 s, 1,079.5 MiB of 1,536 MiB |
| `tests/test_tab_place.py` alone after the repair (the check waits for the frame that holds all five tabs), five runs in a row (`place_1.log` to `place_5.log`) | 5 tests, 5 times | **5 passed, 5 times** | 7.7 s to 8.7 s, 304.4 MiB |
| `20261222-173326` (`suite run --changed --receipts`), the tree of the commit; the files that passed in the first run are left out by their receipts | 19 tests, 5 files, 88 files left out by receipt | **19 passed, no guard raised** | 6.6 s, 291.9 MiB of 1,536 MiB |

The picture `screens/folder_tabs_2_terminal_and_page.png` of that run shows the real window: two tabs with the orange spark of Claude (`a1`, `a2`), the tab `bot` with the robot and its slide switch, the browser tab with the browser picture, and the terminal tab `one` with the green terminal picture.

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `tabs.rs`: `a_tab_says_its_kind_by_the_picture_at_its_front_and_its_caption_is_the_name_alone` (was the test of the letters) | the kind of a session and its picture: the program's, the chip for a Local LLM session, the robot for a Bot session in the Bots place or pinned; one colour per kind; the caption has no letter |
| `tests/test_tab_place.py` (lines added to the test of the strip of a folder) | the real window draws a picture at the front of each of the five tabs (bright pixels in the box the state names, inside the tab), and the state names the right picture for a session, a Bot, a browser tab and a terminal |
| `tests/test_terminal_tab.py` (changed lines) | a plain terminal has the picture `terminal` and no prompt text, the picture `agy` while that program runs, `terminal` again after |
| `view_tests.rs`, `contract.rs` of `lico-gui-terminal` (changed lines) | `strip` gives a picture for every tab, the caption is the name alone, and the state says the picture by its name |
| `browser_view_tests.rs`, `browser_strip_tests.rs` (changed lines) | the caption of a browser tab is its title alone; a local tab is told by the flag the strip colours the picture with |
| `tests/test_agy_tile.py`, `test_icon_toolbar_wizard.py`, `test_session_tabs_and_telemetry.py`, `test_toolbar_icons_and_bottom_rows.py` (one line each) | the tab of an agy session and of a Bot session, read by the name of its picture where the letter was read |

## Limits

- Not tried on the owner's desktop. The window was tried on a private display only.
- The pictures are small: about ten pixels at scale 1, since the tab is one line high. They are told apart by shape and by colour; a person who cannot tell the colours has the shapes.
- A Bot tab shows the robot, not the program that runs the Bot, as the letter `B` did not say it either.
- A local browser tab is told from another only by the colour of its picture and of its bar.
- The check with the real window counts bright pixels in the box of each picture; it does not compare shapes. The shapes are pinned by the unit tests of the pictures.
- `lico-gui-terminal` lost a public name (`screen::without_prompt`) and `paint::strip` gives a picture where it gave an optional one; the version rises by the patch alone, by the owner's rule of versions.
- The owner's host and window that are running are older: the pictures show after he restarts them himself.

## Open

- Nothing waits on the owner.
