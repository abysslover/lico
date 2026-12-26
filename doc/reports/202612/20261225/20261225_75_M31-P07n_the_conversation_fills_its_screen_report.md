# M31-P07n Report: The conversation fills its screen

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07n plan](../../../plans/202612/20261225/20261225_74_M31-P07n_the_conversation_fills_its_screen_plan.md) (1.0.0)
- Branch: `phase/M31-P07n-the-conversation-fills-its-screen`
- Verdict: pending (the owner's try)

## What a person sees

A conversation opens with its last sayings from top to bottom, also when the program has been at work for long. The box to write in stands at the bottom, under a thin line, and does not move. The bar at the right says where the screen is; a press or a drag goes there. In a decision the recommended option is green, and a click anywhere in the box of an option chooses it.

## The change

- `src/host/gui/src/gui/scroll_rows.rs`, `ui.rs`: how far the window reads by itself (4,000 lines, it was 1,200 and one empty page), pages of 200 lines, 5,000 lines held.
- `src/host/gui/src/gui/ui_compose.rs`: blank rows above the box.
- `src/host/gui/src/gui/chatbar.rs`: the bar and the line above the box.
- `components/board/src/tools_decision/mod.rs`: what a question with options has to say.
- `src/host/gui/src/gui/board_cards.rs`, `dashboard_ui.rs`, `question.rs`: the boxes of the options.
- `src/host/gui/src/gui/ui_compose.rs`: what lies behind a question is dimmed once. In 0.10.50 each new frame dimmed it again.

## Test

Unit tests: `chatbar_tests.rs` (5), `scroll_rows_tests.rs`, `question_tests.rs`, `tools_decision/tests.rs`. In a real window: `tests/test_agy_scroll_rows_window.py` (a session with about 1,800 lines of tools after its last saying), `tests/test_dashboard_window.py`.

The first full gate ran 931 tests in 207.8 s (peak 1,303.1 MiB) and refused four things, all of this phase:

- The blank rows above the box were counted anew in each frame, so nine lines were shaped again for a screen that had not changed (`tests/test_frame_cost.py`). The number that fitted is now kept from the frame before, and the blank rows are one line used many times.
- The words of the tool `decision` were 34 bytes over their allowance. They are shorter; the allowance stays.
- `tests/test_agent_tools.py` failed for the same reason.
- `tests/test_scroll_after_return_window.py` expected that the wheel is needed to see the earlier sayings. They are now there without it, and the test says so.

The second gate ran what these changes touch: 603 passed, 61 skipped by their receipts, 175.8 s, peak 1,280.1 MiB; every receipt matches its inputs.

## Left

- Not tried on the owner's own conversations in the window: his next start is the first use.
- A session that already runs reads the older words about `decision` until it is started again; a card without a recommendation is refused at once all the same.
