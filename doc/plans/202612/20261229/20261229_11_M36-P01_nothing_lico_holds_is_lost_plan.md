# M36-P01 — Nothing that Lico holds is lost when a session is reset (2026-12-29)

> Status: in_progress
> Approved: the owner's words of 2026-12-29: Exit and Continue empties the main context and loses no work that runs (`20261229_01_M36_exit_and_continue_keeps_the_work_milestone.md`). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: a reset that the person pressed ended the program, and with it went what Lico itself held for the session: messages that waited, answers it owed, replies that were held back.

The way of the reset does not change here: a pressed one still ends the program and starts another. That is P02 and the phases after it.

## Measured (the stage tests of this plan on the code before it)

| What | Before |
|---|---|
| a message that waits, an owed answer, a held-back reply | gone, without a word |
| a message, a call or the answer of a card while the new program starts | refused as `stale_generation`; the session is shown as `disconnected` |
| `Continue in ...` | what waited stays with the closed session, and the one that called it waits for ever |
| agy | goes on with the effort of its settings (`high`), not with the chosen one (`medium`) |
| a start that fails | the session is closed and its goal is gone |
| the hand-over | "start it again now" also of a command of Claude or agy that still runs |
| a new build of the host in the middle | it does not wait, and the change is cut |

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | What waits goes to the new program after the hand-over, in its order. A waiting `/compact` is dropped, with a line in the record. What the session owes and the replies held back for it go over | `what_waits_an_answer_that_is_owed_and_a_reply_that_was_held_back_go_over_a_reset` |
| S02 | While a change is under way the session stands (`Session::stands`): messages, calls, texts, answers of cards and notices of the host wait. A picture is refused as `busy`: it is kept nowhere, and the sender still has it | `what_comes_while_a_reset_runs_waits_for_the_new_program_and_a_picture_is_refused_with_the_truth` |
| S03 | `Continue in ...` gives all of it to the new session, with the calls of the earlier one (`call_room::goes_on_in`), what waits there for the person's yes and what the person allowed | `what_lico_holds_for_a_session_goes_with_it_into_another_program_and_its_calls_are_those_of_the_new_one`, `what_the_agent_asked_the_person_for_is_answered_in_the_session_that_goes_on_with_the_work` |
| S04 | agy gets the model and the effort again before a word is said to it | `a_session_of_agy_that_is_reset_keeps_the_model_and_the_effort_it_ran_on` |
| S05 | When no new program starts, the session goes on in its earlier conversation, with its goal and all that waits. When that one does not start either, it is closed and holds everything for its next start | `a_reset_whose_program_does_not_start_loses_nothing_and_the_session_goes_on_where_it_was` |
| S06 | The hand-over says of Claude and agy that a command may still run and must be looked at first; of Codex that it has ended | `what_was_on_goes_on_without_the_person_the_goal_the_swarm_and_the_background_work` |
| S08 | A new program is there when it said so (`Session::opened`: the first answer of Claude, the open conversation of agy), within 25 s, and 10 s more for the earlier conversation. Before that nothing is given to it, and `Continue in ...` ends nothing of the earlier session | `goes_on/not_there.rs`, `a_program_that_does_not_come_up_leaves_the_session_as_it_was_and_no_second_one_beside_it` |
| S07 | A new build of the host waits up to 12 s for a change under way. Past that it takes over how far the change had come (`Session::change`): the session is in its earlier conversation and its next start says what waits, with the answers it owes. What waits is marked in the registry (`keeps_waiting`). The new build settles each session without holding the list (`renew::settle`), and from the moment the old build writes the sessions down none takes the place of another (`renew::OVER`). Words an older build did not write have their usual value | `goes_on/new_build.rs`, `renew_tests.rs` |
| S09 | A session that the person closes during the change is closed at once and stays closed (`Session::closes`), and one that is deleted stays deleted. One that was closed before and is reset does not say what waited when it was closed | `goes_on/not_there.rs`, `a_session_that_is_closed_or_deleted_meanwhile_stays_so_and_nothing_goes_on_elsewhere` |
| S10 | One change at a time, whichever way it is asked for: `Session::renewing` stands from the press to the end of the change, also while `Continue in ...` opens the other program and the earlier one is still at work. A second press, a start and a removal of the worktree are refused as `busy` | `asked_for_twice_it_goes_on_once_and_the_session_stays_one`, `lifecycle.rs` |
| S11 | The session that `Continue in ...` makes is told to nobody before it goes on (`Session::made_for_it`, `core::keep_aside`): not in the list, not found by its name, no input. In one step it stands where the earlier one stood, with all that was held behind the hand-over (`takes_its_place`). When it comes to nothing, it was never there | `the_new_session_is_offered_to_nobody_before_it_is_the_one_that_goes_on`, `renewed/elsewhere.rs` |
| S12 | A host that ends in the middle of a change and starts again finds the session in its earlier conversation, with what waited. The registry names no new conversation before its hand-over was given (`Session::kept_conversation`), and a session without a number goes back to the one before (`Session::leads_back`, the same as after a new build) | `a_host_that_ends_in_the_middle_of_a_reset_finds_the_session_in_its_earlier_conversation_with_what_waited`, `registry.rs` |
| S13 | What the person chooses during a change is in force after it, or is refused: the mode is refused as `busy` (the new program runs with the mode of the press), a new name goes along (`takes_its_place`). A session without a number goes back only to a conversation of the account it is bound to | `the_mode_is_not_changed_while_the_program_of_the_session_is_changed`, `it_stands_where_the_other_stood_and_a_host_that_ends_just_then_has_the_hand_over_before_what_waited`, `a_session_without_a_conversation_is_led_back_to_the_one_before_it_of_its_own_program` |

## Left out

- The way of the reset (P02 and later), and the end of commands that outlive their program (P09).
- A new session of Claude that `Continue in ...` made has no number of its conversation until the first answer of Claude, as every new session of Claude. A host that is killed in that moment cannot take that conversation up again.
- The planner and the executor of agy: they stand in the settings of the home of the session, which the new program reads by itself.

## Manual inspection

A session of Codex is told something long, and then `one more thing`, which waits. **Reset session...**, `E`: the light green line comes, then the hand-over, then the answer to `one more thing`.
