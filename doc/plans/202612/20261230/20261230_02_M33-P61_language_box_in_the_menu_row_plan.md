# M33-P61 — the language of the window is chosen from a box at the right end of the menu row (2026-12-30)

> Status: in_progress
> Approved: the owner's words of 2026-12-30: the icon that makes the window smaller is redundant, the window's own icons are right above it; a box to choose the language is better in that place. Not approved with it: another start of the window (maximized, `--windowed`, `_NET_WM_STATE` stay), a move to `main`, a push to GitHub, a release.
> Motivation: two things that do the same one above the other, while the language could be reached only through More, Settings.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | The icon goes with all that was only for it: `Action::WindowMax`, its words, `window_btn` in the dump. The start of the window stays, and `layout.maximized` | `window/shell/maximized.rs` |
| S02 | In its place a box with the language that is on, by its own name, and an arrow; as wide as the widest name, so that it stays where it is. Short names where the row is narrow, nothing where not even they fit; never over a title | `lang_box_tests.rs`, `window/bars/language_box.rs` |
| S03 | A click opens the list of `Lang::ALL` under it, inside the window, with a mark at the one that is on. Another one is chosen as by the line of the menu: at once, kept by the host, `not kept` when it is silent. The one that is on only closes | the same |
| S04 | A click elsewhere, Esc, a menu, a panel and another size close the list; Up, Down and Enter choose. No press goes through the list, neither a key that is held nor the second press of a double click, and what it covers shows no pointer and no words | the same |
| S05 | The pointer on it: another colour and its words, in both languages. It works with a panel open, which stays with its draft and its place | the same, `hovertip_tests.rs` |

## Left out

- The line in More, Settings stays: it is found by the keys, and in a row that is too narrow for the box.
- Another language needs its table and its line in `Lang`; the box and its list take it as it is.

## Manual inspection

Click the box at the right end of the menu row and take 한국어: the window speaks Korean at once. Close and open the window: it still does.
