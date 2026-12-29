# M33-P55 — an answered card keeps the form of the question (2026-12-29)

> Status: in_progress
> Approved: the owner's request of 2026-12-29 (an answered card did not look like what was asked, and the choices were not plain to see). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P54-tab-names`
> Motivation: a card that was answered showed the answer first and the other options under `Not chosen`, as text to read. It has to look as it did when it was asked, with the answer marked.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | An answered card has every option in the order it was asked, with what speaks for and against each, and the person's own words last. The answer is the marked one; its note stands under it | `an_answered_card_has_the_form_of_the_question_…`, `an_answer_in_the_persons_own_words_…` |
| S02 | The background is scrolled in its own area, as while the question was open (`M33-P50`), so the options are on the first page | `a_card_with_a_long_background_is_answered_on_its_first_page` with the whole program |
| S03 | A press on another option begins the change with that option chosen; nothing is changed or sent before `Save change`. A press on the answer does nothing. `Change answer` stays | `a_press_on_another_option_of_an_answered_card_…` and the function of S02 |

## Manual inspection

Open an answered card with a long background: all options are in sight without scrolling, one of them marked. Press another one: the note and `Save change` come. Press Esc: nothing was changed.
