# M36-P02 — Claude at rest stays in its program (2026-12-29)

> Status: in_progress
> Approved: the owner's words of 2026-12-29 (`20261229_01_M36_exit_and_continue_keeps_the_work_milestone.md`, cards 57 to 61). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: a pressed Exit and Continue ended the program of Claude, and with it its sub-agents, workflows, monitors and timers, although Claude can empty its main conversation and go on with all of them.

The one path of the milestone (section 3) is built here for a running session of Claude: Read, Empty, Give, Free. The gentle stop of a turn is P03, the goal is P04, the rule for a new version P09.

## What is wrong today

| What | Before |
|---|---|
| a pressed reset with a sub-agent, a workflow, a monitor or a timer at work | all of them end with the program; a command runs on, and nobody hears its end |
| a pressed reset at rest | begins a turn in which the program says in three lines where the work stands, although nothing was cut |
| the way without a press, with work in the background | stays in the program, but `/clear` and the words wait behind a turn that the program began meanwhile, and a turn that came between is seen only as "one more try" |
| the end of a task that had begun such a turn | gone: the old conversation has it, the new one never hears of it |
| `/clear` that is answered late, or never | after 60 s it is taken for failed, the hand-over is thrown away, and a reset that comes later leaves an empty conversation that was told nothing |
| the choice of the model | the way without a press writes the model that ran into the settings of the session, as if the person had chosen it |
| the question in the window | "2 background tasks end with it", whatever the program does |

## Who stays and who starts anew

A session of Claude that runs stays in its program when it holds something: a turn, work in the background, a private display (it ends with the program), or something the host cannot see. The host sees no timer. It knows only that one may be there, so these count as held from then on, as long as the process lives:

- the program was started with an earlier conversation (`--resume`): its timers (`CronCreate`) came back with it;
- `CronCreate` or `ScheduleWakeup` was called;
- a sub-agent or a workflow ran: what it called is not always shown to the host;
- `/goal` was sent;
- the build of the host before did not say (a renewal of the host from an older build).

What holds none of it starts a new process, as today: nothing can be lost by it, and it takes up a new version of Claude and changed start arguments. This is the simple form of rule 3 of section 6; P09 builds the whole rule and says in the window which of the two it is and why. A session that is off, one of Codex or agy, and `Continue in ...` are as before.

A session that was ever resumed therefore stays in its program with each press, also at rest, and takes up a new version of Claude only when it is closed and opened again, or with a second press on an emptying that does not answer. P09 mends that.

## A turn that runs when the person presses

Until P03 it stays in the program too: that loses least. The host first sends the command that runs in the turn to the background, then empties with priority `now`. The turn ends, its command, its sub-agents and everything in the background go on, and the work is taken up again in the new context by a word of the host. What is lost: a call of an MCP tool that is under way is cut, and an answer that is being written ends in the middle of a sentence. A new process would lose the same and all sub-agents, workflows, monitors and timers with it.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | A pressed reset of a running claude that holds something stays: the same process, the same generation. The hand-over stands on the disk before `/clear` is sent; `/clear` and the words go out in one breath with priority `now`, the words with no turn. Tasks go on, the list in the window stays, their ends come to the new conversation. The way without a press uses the same function | `in_its_program.rs`: `a_pressed_reset_stays_in_the_program_and_what_runs_in_the_background_goes_on` |
| S02 | What may be held and cannot be seen (above) counts as held; what holds nothing starts a new process | `a_timer_counts_as_held_and_a_session_that_holds_nothing_starts_anew` |
| S03 | Nothing was cut: no turn, no line of the host in the conversation; the words are read with the next message. Also where a new process is started for Claude (card 59) | the same two tests |
| S04 | The sure sign is `conversation_reset` with the number of our `/clear`, the new conversation gets its number from `init`. In that very step, before anything else is read from the program: the line `[new context]`, what waited goes to the program in its order, the session is free. An input that waits in the line of the program is taken back before `/clear`, so that it comes behind the words and in its order; one that the program would not give back is not given twice | `what_waits_goes_over_once_and_in_its_order` |
| S05 | An end of a turn with `aborted...` before the sign, after we asked, is the host's own: no `[turn stopped]`, no notice, an answer that was owed stays owed. What that turn had been given goes to the new conversation: inputs again, ends of background tasks as a message of the host. Of a turn that a monitor or a timer began nothing is known, so the message says that and names what runs | `a_turn_that_begins_just_before_the_emptying_loses_nothing_it_was_given` |
| S06 | What the program said after the words were made is told behind them (S22), instead of emptying a second time | `what_is_said_while_the_words_are_made_is_told_too` |
| S07 | A turn that runs is cut as said above, and goes on | `a_turn_that_runs_is_cut_and_goes_on_and_its_command_too` |
| S08 | No sign within 10 s (less than a new build of the host waits for a change) is not taken for failed: the hand-over and the state (`Session::emptying`) stay, the row says that the emptying is not confirmed, inputs go to the program behind it, and a late sign finishes the work as in S04. A session that is closed or whose program ends then begins the new conversation with its next start. A second press starts a new process. When the program says that `/clear` is over and there was no sign, it is refused: the conversation goes on as it was, and a line behind the words that it had read already says that they came to nothing. A start that takes the words up later writes the line `[new context]` like any other | `an_emptying_that_is_answered_late_is_finished_late_and_blocks_nothing`, `an_emptying_that_is_never_answered_ends_with_a_second_press`, `a_program_that_does_not_know_the_command_goes_on_as_it_was` |
| S09 | A program that ends before the sign, while the press waits: a new one is started with the words | `a_program_that_ends_while_it_is_emptied_is_followed_by_a_new_one` |
| S10 | A new build of the host in the middle takes over what was asked, and the sign that comes to it does the same as in S04 | `a_new_build_of_the_host_hears_the_sign_that_the_one_before_waited_for` |
| S11 | The choice of the model and of the effort is what the person made it. In the program both stay as they are | `in_its_program.rs` (S01), `one_conversation.rs` |
| S12 | A `/compact` that waits in the line of the program is taken back (`cancel_async_message`), and the record says so | `what_waits_goes_over_once_and_in_its_order` |
| S13 | The question in the window says what ends and what goes on in each of these cases: Claude that stays (at rest, in a turn), Claude that starts anew, one that is off, one whose emptying is not confirmed, Codex and agy. For Claude that stays, `Exit and Continue` is the recommended one also while something runs (card 60); Compact goes on being offered, but not while the emptying is not confirmed: it would be held back, and not sent when the word comes. The status says which way it is (`renewal`: `stays` or `late`) | `ctxask_tests.rs`: `what_claude_keeps_in_the_program_that_stays_is_said_and_no_more`; `memory_guard.rs`: `exit_and_continue_of_claude_with_work_in_the_background_says_that_it_goes_on_and_the_list_of_the_work_stays` |
| S14 | The words on the disk are the ones for a program that is started later: they say that what ran in the background ended with the program before it. The program that stays gets words of its own (for Codex, which reads them with its next message, they stand beside the others with the number of the process). Whoever starts a program asks for the conversation at one place, `hooks::to_open` | `first_turn.rs`: `a_later_program_is_told_that_what_ran_in_the_background_ended_with_the_one_before_it`, `a_later_program_of_codex_is_told_so_too` |
| S15 | The new conversation is the one the session holds from the moment its first turn **begins** (`hooks::turn_began`), and not from the end of that turn: one that is cut by a close, by the end of the program or by the end of the host is taken up again, with what was said and done in it. Claude, Codex and agy | `first_turn.rs`: `a_first_turn_that_is_cut_by_a_close_is_taken_up_again` and the three behind it; `smooth_tests.rs` |
| S16 | No input is answered before the words are in the new conversation, and one that was taken up just before the emptying stays the first. While the sign is late the program has one input at most, the others wait at the host, and a `/compact` waits until the emptying is decided | `late.rs`: `a_message_that_was_taken_up_just_before_the_emptying_stays_the_first`, `no_message_is_answered_before_the_new_conversation_has_the_hand_over`, `a_compact_that_waits_...`; `input.rs`: `while_the_program_is_emptied_it_has_one_input_at_a_time_and_no_compact` |
| S17 | A program that is changed in the late state (another mode, a close) begins the new conversation below its line, and the words learn what was said since they were made and how the last turn there ended | `late.rs`: `a_program_that_is_changed_while_the_sign_is_late_...`, `a_turn_that_is_cut_by_a_close_...` |
| S18 | Work that was cut between two steps is taken up again when no sign comes. A turn that the person stops is not, and the new conversation is told that it was stopped | `late.rs`: `work_that_was_cut_between_two_steps_...`, `a_turn_that_the_person_stops_is_not_gone_on_with` |
| S19 | A name that is given meanwhile stays | `late.rs`: `a_name_that_is_given_meanwhile_stays` |
| S20 | What went over and was taken up is written to the registry at once (`flags::mark_soon`), and what went over and was not taken up yet is kept for a host that starts again | `late.rs`: `what_was_answered_in_the_new_conversation_is_not_given_to_it_again_when_the_host_ends`; `registry.rs`, `session_rules_tests.rs`, `flags_tests.rs` |
| S21 | The words on the disk decide. While some stand there, no turn of the new conversation has begun, and a program that is started begins it once more, below a line of its own when no line came after the words were made; when none stand there, the session goes on in the conversation it holds. One place asks this for every way to a start: a close, another mode, the death of the program, the end of the host, work that went on in another program | `after_late.rs`: `a_second_new_conversation_stands_below_a_line_of_its_own_also_when_the_first_was_in_its_first_turn`, `a_session_whose_work_goes_on_in_another_program_is_late_no_more_and_begins_with_the_hand_over`; `smooth_tests.rs` |
| S22 | The words begin with the number of the last record they know. What was said after it is added when the words are read and not when the program is lost, so no way of losing it can forget that. A message that goes to the new conversation as an input is left out, and a message of the person is not pushed out by a long answer of the program | `after_late.rs`: `a_message_that_waits_behind_the_turn_that_runs_is_told_whichever_way_the_program_goes`; `smooth_tests.rs`: `what_was_said_after_the_words_is_told_to_a_later_program_unless_it_comes_as_an_input` |
| S23 | A press writes its words beside the ones that stand there, and they take their place in one step, with the session held, only when the program is asked. A sign that comes in the same moment finds either the old words or the new ones, and a press that is refused leaves everything as it was | `after_late.rs`: `a_press_in_the_moment_of_the_late_sign_gives_no_second_hand_over`; `smooth_tests.rs`: `words_that_are_made_beside_the_word_of_the_program_change_nothing_until_they_stand` |
| S24 | A build of the host that gives its place to the next one does not decide a change that still waits: the press ends with `stopping`, nothing is put back, and the next build goes on with it. Codex has the same guard in its own way (`renewed.rs`), by reading and without a test of its own | `after_late.rs`: `a_new_build_goes_on_with_a_change_that_still_waits_for_its_word` |
| S25 | A conversation of Codex counts from whichever comes first: the answer to `turn/start`, or `turn/started` of the main conversation. An answer of an agent that was told with that turn is taken off the disk only after the words of the hand-over are, so a host that ends in between begins the new conversation again with both | `codex/messages.rs`: `the_answer_of_an_agent_and_the_hand_over_are_let_go_of_together_when_the_first_turn_is_taken` |
| S26 | A notice of the host that was given as an input after the words were made (the answer to a decision card, an approval) is told with what was said since, like a message; the words that began a conversation are not | `handoff.rs`: `a_notice_of_the_host_is_told_of_the_time_since_and_the_words_of_a_hand_over_are_not`; `smooth_tests.rs` (S22) |
| S27 | The hand-over is made for an input under the lock in which that input is given, and counts as given when the program took it. An input that is refused, by the host or by Codex in its answer to `turn/start`, leaves it for the next one | `smooth_tests.rs`: `an_input_that_is_refused_leaves_the_hand_over_for_the_next_one`; `codex/messages.rs`: `a_turn_that_is_refused_leaves_the_hand_over_for_the_next_input` |
| S28 | A session that is closed and opened while the registry is written for a turn that has begun: the words are for the program that was started since, and stay | `smooth_tests.rs`: `a_turn_that_began_takes_no_words_from_a_program_that_was_started_since` |
| S29 | A new conversation that a later start begins holds nothing yet: the figure of the one before is forgotten, whichever way it begins | `smooth_tests.rs`: `a_new_conversation_that_a_later_start_begins_holds_nothing_yet` |
| S30 | A message that the new conversation was given and began no turn on is told to the next program, with the words. An input that waits with the words of an earlier press goes to the new conversation without them | `smooth_tests.rs`: `a_message_whose_turn_did_not_begin_is_told_to_the_next_program`, `an_input_that_waits_has_the_words_of_the_last_press_alone` |

Each of S01 to S12 and S14 to S30, and of S13 that Compact is not offered, was seen red without its code (the code of the rule changed in place, the tests run, the code put back).

The owner's rule of one session (`goes_on/one_conversation.rs`) gets the new ways: pressed with work in the background, pressed in a turn, a turn just before the reset, a late sign, a first turn that is cut by a close (Claude and Codex), a close before the first words, and another mode while the sign is late. The first runs of these showed a gap in the list of chats: it looked at the conversation of a session and at the ones the session went on from at two moments, and in between the number may change, so that for that one list the session had no card. Both are read at once now (`chats::WentOn`).

## What the review found

Two reviewers named thirteen faults of the first version of this plan (S01 to S13). All were real and are mended: the later program that was told of work that goes on (S14), the first turn that was forgotten (S15), the order of the inputs and the words that came late (S16), the change of the mode in the late state (S17), the work that stood still and the work that went on after a stop (S18), the name (S19), the inputs given twice after a kill of the host (S20), the `/compact` that was run all the same (S16), and the comment on the time (S08). Found on the way and mended with them: the words of a refused emptying that were taken back left their mark, and the session never again went on by itself between two steps; an input that was taken back was counted as answered; and an input that waited was forgotten with a change of the mode.

The last look found five more, all in or around the state in which the sign is late: a message that was told in a turn that the program did not bring to its end was lost (S22); a second new conversation had no line of its own when the first was in its first turn (S21); a session whose work went on in another program stayed late for ever (S21); a press in the moment of the late sign gave the hand-over twice, or left the words of a conversation that had gone on (S23); and a host that was replaced while a press waited put the old state back under the next build (S24). They had one cause: each way out of the late state decided for itself what became of the words, of the marks beside them and of the line. What becomes of each now:

| A late session ... | The state | The words | What waits | The line |
|---|---|---|---|---|
| hears the sign | over | go to the first that waits, or to the next message | goes to the program, in its order | written in that step |
| hears that the command was refused | over | taken back | goes to the program | none |
| is pressed again, at rest or in a turn | over when the new program is asked | new ones take the place of the old | goes to the new program | written with the new program |
| is closed, gets another mode or loses its program or its host | over with the program | stay, and know what was said since | stays with the session | written by the next start, once |
| goes on in another program | over with the program | stay with the session it left; the other session gets its own | goes to the other session | written by the next start, once |
| gets a new build of the host | goes on | stay | stays | written when the sign comes |
| is deleted | over | removed, with everything beside them | gone with the session | none |

Two more checkers looked at the whole of it once more and found nothing that stands in the way of an install, and nine smaller faults. Seven are mended: the notice that nobody told again (S26), the words that went with a refused input (S27), Compact in the late state (S13), the words that were taken from a program started just then (S28), the figure of the old conversation (S29), and the message without a turn and the second hand-over behind the first (S30). The other two are one thing, a late answer of Codex; it stands under "Left out".

## Expectations of earlier tests that change on purpose

Each of these said how a program that begins anew behaves. Claude that holds something no longer begins anew, and no turn is spent where nothing was cut. Codex and agy are expected to do what they did.

| Test | Before | Now |
|---|---|---|
| `here.rs`: `a_session_that_is_reset_is_the_same_session...` | the words began a turn, with a line of the host | Claude: no turn, no `[host notice]`, the words are read with the next message |
| `here.rs`: `what_was_on_goes_on_...` | the background work of Claude ended and was named as lost | it goes on, and the next message tells of it |
| `here.rs`: `a_reset_whose_program_does_not_start...`; `not_there.rs`: `a_program_that_ends_as_soon_as_it_begins...`, `where_no_new_conversation_begins...` | the new program did not start | the same result from another cause: the running program ends when it is emptied, and no new one starts |
| `not_there.rs`: `a_session_that_was_closed_is_reset...` | the hand-over began a turn | the hand-over stands before the next message |
| `in_the_middle.rs`: `a_host_that_ends_in_the_middle_of_a_reset_finds_the_session_with_what_waited` (was `..._finds_the_session_in_its_earlier_conversation_with_what_waited`) | the earlier conversation goes on after the host came back | Claude: the words stand on the disk already, so its next start begins the new conversation with them and with what waited |
| `talks/common.rs`: `nothing_of_it_is_lost` | the first message that waited begins a turn of its own | it may stand right behind the hand-over in the same turn |
| `one_conversation.rs`: `a_session_that_the_person_resets_stays_one_conversation` | the new conversation has an answer at once | it is spoken to first, for no turn is spent; what is asked of the one conversation is the same |
| `shown/activity.rs` | the running command was not counted | a command that was moved to the background is one task more |
| `memory_guard.rs`: the test of Exit and Continue | filled again at once | one ordinary message comes before the second fill |

## Left out

- The gentle stop: a last word of the program before a turn is cut, and no cut call of an MCP tool (P03).
- The goal of Claude (`/goal`): it ends with the conversation, as before; the question says so (P04).
- The whole rule for a new version and changed start arguments, with its words in the window (P09).
- What the program said in the last moment (S06) is behind messages that it would not give back.
- A host that is killed in the few milliseconds between the program taking an input up and the write of the registry gives that input once more. To close that gap the program would have to say which inputs it has when it is started.
- Codex that answers `thread/start` only after the host has given up waiting for it (60 s), or answers it to the next build of the host. By then the host has taken the hand-over back, as for a change that failed, and the late answer all the same makes the session hold the new, empty thread. Its next message goes there with no hand-over, and with a new build there is no line `[new context]` either. Nothing is deleted: the earlier conversation is in the record and in the files of Codex. It was so before this phase, and it is very rare: the answer was measured at about 10 ms (P06).
- An input whose turn began in the very moment of a second press, before the program was asked, keeps the older hand-over in front of it. What was said between the words of the first press and that input (S22) stays in front of it too. Nothing is lost by it.
- Three rare courses the last check found; no words are lost in any (P06 looks at the first two). Codex refuses the first of two messages that were sent at once: the second is answered without the hand-over, and the third brings it. Codex that is closed before its first turn is known takes its thread up again and is given the hand-over a second time. A second press that was not confirmed, followed by the end of the program, can leave the older hand-over behind the new one in an input that waited.
- Codex and agy (P05 to P08).

## Manual inspection

In a session of Claude: `run sleep 600 in the background`, and when it answered, **Reset session...**. The question says that everything goes on; `E`. The light green line comes, no answer is written, `BG: 1` stays. Then `what runs in the background?`: the answer names the command.
