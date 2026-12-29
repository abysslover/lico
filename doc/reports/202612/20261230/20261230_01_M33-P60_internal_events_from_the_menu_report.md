# M33-P60 Report: The Internal Events Are Shown From The Menu Only

- Status: built (2026-12-30), not installed and not published
- Version: 1.0.0
- Plan: [M33-P60 plan](../../../plans/202612/20261230/20261230_01_M33-P60_internal_events_from_the_menu_plan.md)
- Components: `lico-gui-primitives 0.0.38`
- Release: none (0.11.0 is not released yet)

## What there is now

- **No key shows them.** Ctrl+Shift+E does nothing, also with a panel open or in a terminal tab. More, Show, `Internal events` is the only way.
- **The window says it.** While they are shown the speech bubble at the top right is lit and solid, with `[-]` cut out of it, and says `Internal events: shown (click to hide)`. The two pictures of the chat view are outlines.
- **One press ends them**, also with a panel open. The chat view, chat only or detail, is what it was, on the screen and in what the host keeps. A second press within half a second belongs to the first, so a double click does not change the chat view.
- **The note** at turning on begins with what to click, so that a narrow window shows that part. A line that was marked is let go when the events are shown or hidden.

## Limits

- Where the row of buttons is too narrow (the files open at a large text size) the speech bubble gives way, as before.
- Other Ctrl chords that nothing takes still write their letter into the input line of a panel, as before (Ctrl+Shift+J a `J`).
- While the events are shown the menu still has `Chat view`, and a click on it changes the setting with nothing to see until they are hidden, as before.
- When the events, or the tools, are hidden while the conversation is scrolled far up, the screen can end short although newer lines follow, as before; End shows the newest.

## Checks

- A test in a real window presses the key in the conversation, in the box of a new name and over the files, then shows and ends the events in both chat views, once with a double click, dark and light; the pictures of it were looked at.
- Unit tests in Rust: the button in both chat views, with and without a panel, the note and the words in Korean, the picture at four sizes against the two others.
- Two tests that turned the events on with the key do it from the menu.
