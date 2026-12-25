# M31-P02d Report: An agy conversation that another program holds is not continued

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #80, main at f0578c96
- Version: 1.0.1
- Plan: [M31-P02d plan](../../../plans/202612/20261225/20261225_46_M31-P02d_an_agy_conversation_that_another_program_holds_is_not_continued_plan.md) (1.0.0)
- Branch: `phase/M31-P02d-an-agy-conversation-another-program-holds`
- Verdict: pending (the owner's try, after Lico is restarted)

## What a person sees

A conversation of agy that a terminal of another program holds is marked `[elsewhere]` in `[ Chats ]` and is not continued from Lico, however long that terminal has been quiet. A conversation of agy ended a moment ago opens at once (before, it was refused for 180 seconds whoever had written it).

## What happened

The owner opened in Lico a conversation that a terminal of agy in another program still held, quiet for more than three minutes, and a turn ran in it. The terminal knew nothing of that turn. He ended the terminal after it; nothing was written from it in between.

## What was read of the real processes

Fifteen `agy` processes of the person ran that evening (read only: the name, the folder, the start, the names of the flags). Seven were started with `--conversation` and the id of their conversation, six with no conversation named, one was the shared server of the program (`agy ... serve`, started by the desktop session, in the home folder), and one was a session of Lico itself (`agy acp`, a child of the host). One of the fifteen had the store of its conversation open at that moment, so open files do not tell which conversation a process holds.

## The rule now

| An agy process of yours that Lico did not start | The chat is |
|---|---|
| names the conversation on its command line (`--conversation ID`, `--conversation=ID`, `--resume ID`, `-r ID`) | refused: `process_has_session` |
| runs in the chat's folder, names no conversation, and started no later than the chat's last write | refused: `process_in_folder` |
| runs in the chat's folder and was started on another conversation | free |
| is the shared server (`agy ... serve`) | not looked at |

## Tests

| Test | What it pins |
|---|---|
| `an_agy_process_holds_the_conversation_it_was_started_on_or_any_of_its_folder_when_it_names_none` (`live.rs`, new) | the four rows above, a chat ended a moment ago, and that the shared server is no terminal |
| `a_chat_written_a_moment_ago_is_free_at_once_when_no_program_can_be_its_writer_and_refused_while_one_can` (changed) | "a program whose processes are not looked at" is no longer agy but a made-up program |

The gate of this change: 30 test files selected. The first run passed 85 of 86 tests in 28 files (18.2 s, peak 802.7 MiB); the one that failed said that the record of the solid file of the component was to be measured again (9 of 9 changes noticed, 11 s), after which it and the three files beside it passed (23 tests, 0.8 s) and the 26 others kept their receipts. The unit tests of the component: 79 passed in 1.0 s.

## Left

- A terminal of agy that names no conversation holds, for Lico, every conversation of its folder written since it started; the program keeps no record that would tell which one. The other conversations of that folder open after the terminal is ended.
- A terminal that was started on one conversation and moved to another inside the program is told by the one it was started on.
- Not measured: what agy does when two of its processes write one conversation.
