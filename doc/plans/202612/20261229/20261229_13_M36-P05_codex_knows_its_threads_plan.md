# M36-P05 — Codex knows its threads (2026-12-29)

> Status: in_progress
> Approved: the owner's words of 2026-12-29: Exit and Continue empties the main context and loses no work that runs (`20261229_01_M36_exit_and_continue_keeps_the_work_milestone.md`). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P52-live-search`
> Motivation: a sub-agent of Codex is a thread of its own in the same program, and every message of the program names its thread. The host does not look at that name. So whatever a sub-agent does counts as done by the main conversation.

A repair of today, useful alone. The threads that are left behind by a renewal ("holders") keep what they have today and get a place of their own here; closing them, their goals and the gentle stop are P06.

## What is wrong today

| What a sub-agent does | What the host makes of it |
|---|---|
| its turn ends | the main turn is over: the session is idle, the answer owed to another session is sent half done, the person is told "finished" |
| its turn begins | the next words are steered into a turn of the main thread that has another number, and are refused |
| it says something, runs a command | it stands in the conversation as said and done by the main agent, and goes into the answer for another session |
| it says how full it is | the main conversation has that size: it is renewed too early, or too late |
| a goal or an error of it | is the goal and the error of the main conversation |
| it works on after the main turn | nothing is counted: the session looks finished |
| it ends after the main turn | Codex puts the answer in the mailbox of the main thread and does not wake it **[M]**; nobody hears of it, and with the program it is gone |

## Measured (with codex 0.180.0, for the milestone; not measured again)

- An agent is named by its parent: the item `subAgentActivity` with `agentThreadId` and `agentPath` (`/root/one`). A message of the agent's own thread may come before it. There is no `thread/started` for it.
- Its turn ends with `turn/completed` of its own thread, after its last `agentMessage`. The parent then says `subAgentActivity` of the kind `completed`, before or after it.
- The parent reads an answer that lies in its mailbox from the second request to the model on, never in the first one of a turn. An interrupt of the parent does not end the agent.
- An agent's question for permission carries the agent's thread, and a request number of the whole program.
- A request to the model is counted (`thread/tokenUsage/updated`) after the tools that its answer called have ended, `wait_agent` too, as the recorded conversations show. So an agent the parent waits for ends before that count, and the closing words of the parent are the second one: such an answer is read, and is not told again.
- A turn that is stopped still counts what it had asked, just before its end.
- The turn that makes a conversation shorter counts three times, all between the beginning and the end of its item `contextCompaction`, and does not read the mailbox.
- Words that are put into a turn that runs (`turn/steer`) and stopped shortly after are gone, though the program had said yes to them. They are in the conversation when the program says them as an item `userMessage`.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | Each message is sorted by its `threadId` (`codex/threads.rs`): the main thread; a holder (a conversation this session went on from); an agent; unknown. One without a `threadId`, and all before the main thread has a number, mean what they mean today. A message that names the turn the host itself began belongs to the main thread, whatever thread it names | `each_message_belongs_to_its_thread` (unit) |
| S02 | Only the main thread begins and ends the turn of the session. The end of an agent's turn leaves the session at work, closes no answer owed to another session and tells the person nothing | `the_end_of_an_agents_turn_is_not_the_end_of_the_turn_and_answers_no_other_session` |
| S03 | What an agent says and runs does not stand in the conversation. Two lines say that it began and how it ended (`[background] ...`). Its errors and goals are its own | the same test |
| S04 | An agent at work is counted as running work with its name (`BG: 1`, kind `agent`), also while the main turn runs, until its turn ends in whichever way | the same test, `an_agent_that_is_followed_is_counted_until_its_turn_ends` (unit) |
| S05 | The last words of an agent are written to disk the moment its turn ends (`agent_answers/<session>` in the state folder, for the owner alone), before anything else is done with them. They are removed when the main thread, or the agent that started it, has them | `an_answer_of_an_agent_is_told_once_and_is_on_the_disk_until_then` |
| S06 | The main thread is told an answer it cannot have read: when its turn is over and the program asked the model less than twice since the answer came, or at once when no turn runs. Only two requests of one turn count as reading: a turn begins the count anew, and so does a conversation that was made shorter, whose own requests are not counted. An answer it has read is told no more. An agent that failed is told as failed; one that was interrupted is not told | the same test, `what_the_main_thread_has_read_is_not_told`, `what_is_counted_in_two_turns_is_no_reading`, `a_conversation_that_is_made_shorter_reads_nothing` (unit), `a_turn_that_was_stopped_and_a_shortening_do_not_count_as_reading_an_answer` |
| S07 | After a stop by the person, or a turn that failed, an answer wakes nobody. It waits for the next turn. Over the person's limit it waits too, for the next turn or the next conversation, and the record says so | `an_answer_waits_when_the_person_stopped_the_turn_and_over_a_lost_program`, the last part of the second test of S08 |
| S08 | An answer that no mailbox holds for the main thread is told in the next turn, whatever that turn reads: the program was lost or started again, or the conversation went on in another thread. An answer counts as told only when the model has the words: a turn began with them, or the program said them as an item of the turn they were put into, or that turn came to its own end. Those that a stop threw away are told again after the next turn; what waits in Lico at that moment is not told a second time. A program that was started for the person waits for a word of the person; one that was started to go on with the work in an empty context is told at once, after the hand-over | the same test, `an_agent_and_a_command_of_the_conversation_before_tell_the_new_one_what_came_of_them_also_in_the_middle_of_its_turn`, `what_the_program_threw_away_with_a_stopped_turn_is_told_again`, `an_input_that_was_lost_is_told_again_after_the_next_turn` (unit) |
| S09 | A question for permission reaches the person from every thread, with who asks (`agent one: run: ...`), and the answer goes to that request. Requests this client does not support are refused as for the main thread, so no thread waits for ever | `an_agent_asks_the_person_and_an_unknown_thread_holds_nothing_up` |
| S10 | An unknown thread changes nothing: it is not counted, not shown, and the session does not wait for it. A little of it is remembered (its turn, its last words, 64 threads at most), so that it is an agent with all it did as soon as a parent names it | the same test, `an_agent_that_speaks_before_it_is_named_loses_nothing` (unit) |
| S11 | Tokens are counted for each thread and added up. How full the conversation is, is said by the main thread alone; and only its requests count as "the model was asked again" | `each_thread_counts_for_itself_and_the_main_one_says_how_full_it_is` (unit), the first stage test |
| S12 | A command of a holder is told to the new conversation as today. New: it is told also when it ends in the middle of a long turn of the new conversation, which never heard of it, and a stop of a later turn no longer silences it: words that were lost with that turn are told again at once. What it had printed without a line end stands above the line of the new conversation | `a_command_of_the_conversation_before_is_told_by_the_host_alone`, `words_that_a_program_took_are_the_models_when_they_stand_in_the_conversation` (unit), the tests of S08, `a_line_without_an_end_stands_above_the_new_conversation` |
| S13 | A new build of the host goes on with all of it. A build of before said nothing of agents: they are named by the next sign of their parent, and nothing is counted that is not known | `a_link_said_in_words_is_the_same_link_again` (unit) |
| S14 | A deleted session leaves no answers. `Continue in ...` gives them to the session that goes on, whole, in as many inputs as they need. One that it does not take stays with the session before, and the record says so | `removed` in the second stage test; `an_answer_goes_along_into_another_program`, `answers_that_are_too_long_for_one_input_go_along_in_several`, `an_answer_the_new_session_does_not_take_stays_with_the_one_before` (unit) |

The limits of the account (`account/rateLimits/updated`) name no thread and are the account's, as before. Plans (`turn/plan/updated`) are not shown for any thread today; an agent's now cannot be taken for the main one's when they are.

**An agent of an agent** is counted as work, and its answer is kept like the others. While the turn of the agent that started it runs, that agent reads it, and its own requests are counted for that. When its turn ends before it asked twice, or was over already, nobody else reads the answer: the main thread is told it (`the_answer_of_an_agents_agent_is_told_when_the_agent_is_over`, and the unit test of the two ways).

**A long answer** is told up to 40 KiB, and an answer of very many short lines up to what one input holds. The notice then says so and names the thread whose record holds all of it (`one_answer_is_never_longer_than_an_input`).

**The mailbox and the notice.** When the host tells an answer in a turn it starts, the program may show the same answer again with the second request of that turn. The notice says so in a few words. The other order, to wait and see, would lose the answer in every turn of one request.

## Left out

- Holders over a renewal: closing them, the goal with the budget that is left, the gentle stop, agents named in the hand-over (P06). `Whose::Holder` is their place.
- Reading or stopping an agent (P07).
- A command that an agent leaves running when its turn is over: it is the agent's, and is not counted.
- The questions of Codex itself (`item/tool/requestUserInput`): Lico supports them for no thread.
- What an agent had done when the program is lost in the middle of its turn. The program keeps it in its own record of that thread.
- Words of the person, or of another session, that a stop threw away in the way measured above. They were lost before this phase too; what the host tells by itself is told again here, and theirs belongs to the gentle stop (P06).
- Found in the last look, for P06: the end of a command of an earlier conversation, put into the running turn and not read yet, is lost when the conversation goes on in an empty context or the program is lost at that moment (an answer of an agent is told again from the disk). It was so before this phase.
- Also for P06: such an end that a stop threw away begins a turn at once (S12), and an answer that waited begins the next one. It should wait for the next turn, as an answer does (S07).
- Over the limit, with a card that is open, the line "write to it to go on" comes again after each turn of one request. The answer stays on the disk.

## Manual inspection

Ask a session of Codex to start a sub-agent that needs a few minutes and to end its turn without waiting. The row says `BG: 1`, the list behind it names the agent. When the agent ends, the session begins a turn by itself with its answer. Ask again, and let another session wait for the answer of the main one: the answer that arrives is the main agent's, and comes once.
