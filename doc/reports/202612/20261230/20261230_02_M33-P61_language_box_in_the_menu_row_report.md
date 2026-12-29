# M33-P61 Report: The Language Is Chosen At The Right End Of The Menu Row

- Status: built (2026-12-30), not installed and not published
- Version: 1.0.0
- Plan: [M33-P61 plan](../../../plans/202612/20261230/20261230_02_M33-P61_language_box_in_the_menu_row_plan.md)
- Components: `lico-gui-primitives 0.0.39`
- Release: none (0.11.0 is not released yet)

## What there is now

- **The icon is gone**, with its action, its words and its entry in the dump. How the window starts is unchanged; its tests read `layout.maximized`.
- **The box** says `English` or `한국어`, with an arrow. A click opens the list, a click on the other one changes the window at once, and the host keeps it by the same path as the line of the menu.
- **While the list is open** every press is its own: on a title of the menu that menu opens instead, anywhere else the list only closes. Up, Down, Enter, Space and Esc work; other keys write nothing behind it, and Ctrl and Alt chords and F10 close it and do what they do. Text of an input method goes to the input line, so the list closes when a syllable is begun.
- **What closed the list stays its own**: Enter, Space or Esc that is held does not go on to send the draft or to close the panel behind it, and the second press of a double click on a language does not reach the button that lay under it. Only a press at the same place within half a second is such a second one: whoever chooses and goes on to a button there presses the button.
- **With a panel open** it works too: the panel, what is typed in it and its place stay.
- **A narrow row** has `EN` or `한`; where not even that fits there is no box.
- The code is `gui/lang_box.rs`; the list is drawn by the lines that the other small menus use.

## Limits

- With the list of folders open and at the text size of 14 px the box is short below about 690 pixels of width and not there below about 650; the menu has the language then.
- A question of the Dashboard that comes up while the list is open waits until it is closed, as with a menu.
- A syllable that the input method was still composing when the list was opened comes to its end in the input line, and the list stays open; otherwise the syllable would be lost.
- An open menu is as it was: Esc that is held there closes the panel behind it too, and text of an input method is written behind it.
- Open for the release of 0.11.0: the film at the top of the README (`doc/assets/lico-demo.gif`, `lico-demo.mp4`) still shows the icon that is gone. It was made with `M33-P19`, and the repository has no program that makes it again. The other pictures of the README do not show the menu row.
- No test sends a change of the scale while the list is open: only the window library can make that event. A change of size, which goes the same way, is tested.

## Checks

- A test in a real window opens and closes the list on each way, chooses both languages and reads what the host kept, over a panel, in a row that gets narrower, and at scale 2; it holds Enter, Space and Esc down, clicks twice, and composes a syllable with an input method. The pictures of it were looked at, closed and open, dark and light, in both languages.
- Unit tests in Rust: the place at three scales and in eighty widths, the choice with a host and with a silent one, each way to close, no press through, the keys and their repeats, the double click and a quick press that is none, the input method, the wheel, the pointer, the words, and a question of an agent that waits.
