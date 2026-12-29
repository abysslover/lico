# M33-P57 — a new context is told little, and a model by its full name takes its efforts (2026-12-29)

> Status: in_progress
> Approved: the owner's words of 2026-12-29 in the conversation: early versions handed over next to nothing and the work went on as well; as long as the folder stays the same, beginning with only the tools is hardly different from going on after a compaction. (They came after the answer A on card 55, and hold instead of it.) Not approved with it: to delete or shorten the file with the whole record, a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: a conversation that goes on by itself began with 69,000 to 107,000 tokens. About 34,000 of them are the tools, the skills and the rules; most of the rest was the end of the earlier conversation.

## What was wrong

- `handoff::recent` was to give about 20,000 tokens. It counts Korean at about half of what the programs count, so about twice as much was given. Measured over 175 sessions that went on in a new context: about 80 KB each, 87,000 tokens at the first request on average.
- The window `Model and effort` found the model of a session only by the very name in the list of the program. A session on `claude-opus-5-6`, where Claude lists `opus`, had no model marked and refused every effort, though the host takes them (reported by another session).

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | A conversation that goes on by itself is told the newest sayings up to about 4,000 tokens by that count, none longer than 1,500; the documents of the folder, the tools used last and the path of the whole record are named as before | `a_conversation_that_goes_on_by_itself_is_told_the_newest_sayings_that_fit` |
| S02 | The last words of the person are always among them, also when other sessions wrote more than that since: they are in no file | `the_last_words_of_the_person_are_told_however_much_other_sessions_wrote_since` |
| S03 | A model that runs by a name the program does not list has a card of its own, marked, and takes the efforts the host takes | `a_model_that_runs_by_a_name_the_program_does_not_list_has_a_card_and_takes_the_efforts_the_host_takes` |

## Manual inspection

1. Let a long conversation go on in a new context: the number of the context in its first answer is about 40,000 to 50,000, and it goes on with the work.
2. In a session on `claude-opus-5-6` open `Model and effort`: that name is marked, and `xhigh` can be chosen.
