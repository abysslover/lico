# M25-P18 Plan — The Place Of A Bot Session Is Called Bots, `lico://bots`

- Status: done and committed locally as `be78e9a` on 2026-11-27 (the owner approved the branch prefixes `phase/M25-P18-` and `phase/M25-P19-` in the chat the same day; they are in the guard's list); not pushed; the address as a setting and the tree under it are the next phase, [M25-P21](20261127_10_M25-P21_bots_tree_plan.md)
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P18-bots-address` from the tip of `phase/M25-P14-model-picker` (`3b96b3a`, M25-P14c)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md), the line after `0.9.1`
- The owner's words (2026-11-27): the display of a conversation in "lico bots" says `lico://home`, and `lico://bots` seems right; then, shown the exact words, "확인을 부탁 드릴 글자 맞음" (the words below are the ones confirmed).

## What changes (the confirmed words)

| Where | Before | After |
|---|---|---|
| Address of the place | `lico://home` | `lico://bots` |
| Pill above the path row of `Directories`, header line of an open Bot session | `Home  lico://home` | `Bots  lico://bots` |
| Header line on an ssh host | `Home [ssh:HOST]` | `Bots [ssh:HOST]` |
| One-letter mark at the start of a Bot session's tab | `H` | `B` |
| Second line of a Bot card in `Chats`, the path bar at the bottom, the line of an ssh host's list | `lico://home` | `lico://bots` |

Two lines were **not** in the confirmed list and use the same word for the same place (so that one thing has one name): the name a mark gets when the Bots place is saved (`Home` becomes `Bots`) and the reason `+ New chat` gives while Bots is shown (`Home has no folder: open a directory first` becomes `Bots has no folder: open a directory first`). The owner can say if they should go back.

## What does not change

The host, the protocol, the stored sessions, the keys of the dump (`home_label`, `source: "home"` stay: they are internal names, not words on the screen) and the settings: no stored value names the place by its address (a saved view and a mark keep `global: true`), so an old settings file opens it as before. The one stored word is the label of a mark saved under the old name: `Home` on a mark of the Bots place is read as `Bots` (the next save writes it); a folder the person called `Home` and a label the person chose are not touched.

## Steps

1. [x] The constants (`BOTS_PATH`, `BOTS_LABEL`) and every use: the card, the path bar, the ssh list line, the telemetry bar (`bots_place`), the tab mark, the new-chat reason, the mark label (`make_bookmark_label`, and `DirBookmarkEntry::from_json` reading the old name).
2. [x] Unit tests: the card (`chatcard`), the path bar, the tab mark, the new-chat reason, the telemetry text (here and on an ssh host), the line of an ssh host's list (`ssh_place`), the mark label and the old name (new file `sidebar_nav_tests.rs`).
3. [x] The window tests that pinned the old words (five files: `test_two_tabs_home_chats.py`, `test_toolbar_icons_and_bottom_rows.py`, `test_session_tabs_and_telemetry.py`, `test_icon_toolbar_wizard.py`, `test_path_status_bar.py`) now pin the new ones and that `Home` is gone from the pill and the bar.
4. [x] The guide (a short section and the places that named Home), the CHANGELOG (Unreleased), the milestone row and the index row.
5. [x] The by-hand run, the commit `be78e9a` (after the owner's yes to the prefix), the rebuild of `~/bin/lico` (release, 2026-11-27).

## Results (2026-11-27, local)

| Check | Result |
|---|---|
| Unit tests (filters `sidebar_nav::`, `tabs::tests`, `pathbar::tests`, `chatcard::tests`, `newchat::tests::the_button`, `sidebar_chats::tests`, `telemetry`) | `30` passed |
| Window tests (the five files above) | `13` passed |
| Mutation checks | `15` mutants (the address, the pill, the ssh form, the tab mark, the new-chat reason, the mark label and its three guards, the ssh list line, the card's two lines, the path bar's fallback): `12` killed at first and `3` left only because two of the test filters named a module that does not exist (`chatcard_tests`, `newchat::tests::gate`); with the right filters all `15` are killed, so no test had to be added |
| `cargo clippy` | no finding on a line of this phase (the findings that exist in the touched files are older) |
| Changed-files run by hand (`lico_measure.suite run --changed --receipts`) | `297` passed in `92` files in `159.1 s` (inside the limit of `180 s`), peak `921.7 MiB` |

Gaps told: the drawing of the pill (`Bots  lico://bots` on the left) and of the ssh list line are not pinned by a picture test (the unit tests pin the words they are made from and the dump pins `home_label`); a Bots session on an ssh host is pinned by the unit test of its text, not by a window test with a real ssh double.
