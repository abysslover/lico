# M33-P50 — the choices of a question on its first page, and one scroll bar everywhere (2026-12-29)

> Status: in_progress
> Approved: the owner's request of 2026-12-29. Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P50-scrollbars`
> Motivation: a long background pushed the choices of a card out of the window. The bars of the file list and of a Markdown page were only pictures, while those of the conversation and of a card could be dragged.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | A card has two areas. The choices take the lines they need, the background gets what is left (at least six lines) and is scrolled there; the title, the note and the buttons stand still. The heights do not change while it is scrolled | `cardscroll_tests.rs`; `a_card_with_a_long_background_is_answered_on_its_first_page` with the whole program |
| S02 | Choices that alone are too many for the window are scrolled in their own area. The wheel moves the area under the pointer; the page keys go through both; the arrows go to the choices at once | `cardscroll_tests.rs` |
| S03 | `scrollbar.rs`: one bar for the conversation, a card, the file list and a file that is read, with one width, place, thumb, colours and rules for press, drag and release | `scrollbar_tests.rs`; `files/scroll_bars.rs` with the whole program |
| S04 | A notch of the wheel is three lines everywhere; small steps of a touch pad add up; the wheel over the left column moves the left column, also while files are open | `scrollbar_tests.rs` |

## Changed on purpose

- What happens if nobody decides, and what was not approved, stand at the end of the background and no longer under the choices, which leaves the choices more room.
- Arrow Down goes to the first choice at once. Before, it went through the background first.

## Left out

- A bar where there was none: the terminal, the short lists that open over the window.

## Manual inspection

Open a question with a long background: all choices and `Send` are there. Take the bar beside the background, and the bar of a long Markdown file, and drag them.
