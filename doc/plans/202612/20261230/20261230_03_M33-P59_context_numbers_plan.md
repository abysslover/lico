# M33-P59 — The contexts of a session have a number (2026-12-30)

> Status: done
> Approved: the owner's words of 2026-12-30, card 62 = A: the name of the tab stays; the number and the agent stand in the light green line, in the box of a session and of a chat card, and in the results of the search. Not approved with it: a change of the real name of a session, a change or a deletion of old records and logs, a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: a session goes on in an empty context many times and keeps its name. Nothing tells which agent, in which of these contexts, gave an answer that is read again later.

## What is wrong today

| What | Before |
|---|---|
| the light green line `[new context]` | the same words each time: the third and the twentieth look alike |
| the box of a tab and of a card | the program, with no word on how often the session began anew and who answered before |
| a hit of the word search | the name of the session, not the context the words were said in |
| `Session::earlier`, the only list of earlier conversations | has gaps, is bounded and has no times; its length is not the number of contexts |
| another account, a `/clear` typed in Claude | an empty conversation begins with no line; the one before a change of the account is not even remembered |

## What is kept

For each context: its number, the program, the account, the conversation (none while the program has not named it), when it began and ended, and the models that answered in it. The registry holds the newest 200 of a session (`contexts`); the numbers go on when the oldest is let go. The first context is 0. It is written `#23`: `-23` would look like the name of another session.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | The number is stored and raised by one, by one method (`Session::begins_context`), at the moment the new context is certain and together with its line. Pressed, by itself, in the program, in a new process, after a late sign, at the next start, with another number of the program | `numbers.rs`: `each_way_raises_the_number_by_one`, `in_its_program_the_number_rises_with_the_sign_and_never_without_it_or_twice` |
| S02 | A change that fails raises nothing, and the context that goes on keeps its conversation | `what_goes_on_in_another_program_goes_on_counting_and_a_change_that_fails_raises_nothing`; `contexts_tests.rs`: `while_the_program_is_changed_...` |
| S03 | `Continue in ...` goes on counting in the new session, which has the contexts before too | the same test of `numbers.rs`; `another_program_goes_on_counting` |
| S04 | Another account and every new conversation that Claude says it began and Lico did not ask for (`conversation_reset`: `/clear`, a plan that is carried out in an empty conversation; whatever its `trigger` says) begin a context, with a line that says that nothing was handed over. The conversation before a change of the account is remembered with its account, and a host that ends just then does not go back to it, also when the account is the one it had. Compact begins none | `a_clear_that_the_person_types_and_another_account_begin_a_context_and_a_shortening_does_not`, `an_emptying_that_is_no_command_of_the_person_begins_a_context_too`; `contexts_tests.rs`: `a_restart_keeps_the_number_...` |
| S05 | A restart and a new build of the host keep the number. A line that was written just before the host ended is right: the registry follows it | `a_new_build_of_the_host_keeps_the_number_and_counts_on`; `a_restart_keeps_the_number_and_a_line_that_was_written_before_the_registry_was_is_right` |
| S06 | Two contexts can have one conversation. A hit in it says `#3-#4`. A way that goes on in the same conversation, as agy will with M36-P08, calls `begins_context` and then `holds` with the same number | `two_contexts_can_be_in_one_conversation`; `two_contexts_in_one_conversation_are_said_as_from_and_to` |
| S07 | Only a model that the program reported for an answer, or that its record names, is written down; one of a sub-agent is not | `contexts_tests.rs`; `went_on.rs`: `a_record_says_when_it_began_...` |
| S08 | A registry of a build before has no `contexts`. The session is counted once, by a look back that only reads: its log gives the order and the times, the records of the programs give the conversation and the models. A conversation belongs to a context when its first words are a hand-over that began with that context, or when only one can be meant. The words of a hand-over that stand just before the line of the next context are of neither. The account of now is the one of a context only when neither the account nor the program changed since. What is not sure stays unknown | `a_session_of_a_build_before_gets_its_numbers_from_its_record_once`; `contexts_before_tests.rs` |
| S09 | A log that does not reach back to the beginning gives no number until a line names one. So does the copy of a record that a session has from before it went on in another program, when it can lack its beginning: it is as large as what a copy holds, it is empty, or the host lets old lines go. Old lines without a number stay valid for every reader, and none is rewritten | `a_line_with_a_number_is_right_and_the_ones_after_it_go_on_from_it`; `the_line_is_told_from_any_other_and_an_old_one_has_no_number`; `a_copy_of_another_record_that_can_lack_its_beginning_gives_no_number`, `a_session_whose_record_does_not_say_where_it_came_from_is_not_counted` |
| S10 | The line: `[new context] #24 / Claude / The conversation goes on from here ...` | `numbers_window.rs` |
| S11 | The box of a tab and of a card: `Context #24, Claude, Main, claude-opus-5-6, since 02:08`, and under it at most four contexts before, the newest first | `numbers_window.rs`; `contextlines_tests.rs`, `hovertip_tests.rs` |
| S12 | A hit of the search says the number and the models, also of an earlier conversation of a session; one of a sub-agent says which context it worked for; one that is in no known context says nothing. `lico find` says the same | `numbers_window.rs`; `find_contexts_tests.rs`, `find_words_tests.rs`, `find_words_there_tests.rs`, `words_ui_sorts_tests.rs` |
| S13 | The look back reads no file while a session is held: the record is read on without it, and with it only the lines that are in memory | `what_was_said_meanwhile_is_taken_from_the_memory_and_no_file_is_read_with_the_session_held` |
| S14 | A hit of a conversation from before a change of the program names the session that goes on, not the one that ended | `went_on.rs`: `a_conversation_of_before_is_of_the_session_that_goes_on_...` |

The words that are handed over to the agents are what they were.

Seen red without their code: S01 (a step of two), S02 in the program (a refused emptying that raises), S03, S04 with each of its parts, S05, S08 with its rules for words, accounts and models, S09 for the copy, S13, S14 and the hit of S12. The others were not run without their code.

## Expectations of earlier tests that change on purpose

| Test | Before | Now |
|---|---|---|
| `tab_names.rs` | the box of a tab has a line that begins with `Claude` | that line begins with `Context #0, Claude, Main` |
| `marktip_tests.rs` | a fill that is not known is said as `Context not known yet` | `Context fill not known yet`: the context itself has a number now |

## Left out

- An old line in the window is not shown with a number. The box and the search have the numbers of the past.
- A session of a build before that cannot be counted gets no number later either: its log is not kept in a file (another computer), lost its beginning, or came from another program with a copy that can lack its beginning (S09). Its new lines are written without a number, as before, until a line names one. A session that is new since this phase is always counted.
- The look back does not see a `/clear` that was typed in the past, and gives a conversation of agy only where the log names it.
- The look back asks only for the conversations that the session remembers. One it forgot before this phase has no number, and a hit in it says none; its context is there, without a conversation. On a copy of the log of a session with 25 contexts these are two (0 and 3).
- The look back gives the model that agy said before the copied lines to no context: the first context after a change to agy can have no model.
- A host that is killed in the second after a program was emptied in place, before the registry is written: the line and the number are there, and the next start opens the conversation of before, so two contexts name one conversation. No words are lost. This looks older than this phase; the build before was not run for it.
- A hit of an earlier conversation has its own title and its number, and not the name of the session it belongs to in the text of the line.
- The way of agy that goes on in the same conversation (M36-P08).

## Manual inspection

In a session of Claude: **Reset session...**, `E`. The light green line says `#` and a number one higher than before. Rest the pointer on the tab: the box says the same number, the account and the model, and the contexts before it. Search for a word of the conversation before (`Search words` in the toolbar): the hit has the number of that context.
