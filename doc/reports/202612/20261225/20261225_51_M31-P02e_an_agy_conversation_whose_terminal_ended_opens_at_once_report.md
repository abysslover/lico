# M31-P02e Report: An agy conversation whose terminal ended opens at once

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #82, main at 20685cdd
- Version: 1.0.1
- Plan: [M31-P02e plan](../../../plans/202612/20261225/20261225_50_M31-P02e_an_agy_conversation_whose_terminal_ended_opens_at_once_plan.md) (1.0.0)
- Branch: `phase/M31-P02e-an-agy-conversation-whose-terminal-ended-opens-at-once`
- Verdict: pending (the owner's try, after Lico is restarted)

## What a person sees

A conversation of agy whose terminal was ended a moment ago opens in Lico at once. Before, it was refused for 180 seconds after its last line, the `/exit` of the terminal included, with the words that it runs in another terminal.

## What was wrong, and what the report of M31-P02d said

The report of M31-P02d said that a conversation of agy ended a moment ago opens at once. That was not true in the product. Its test asked the rule with "nothing is unknown" set by hand; in the product a chat written a moment ago is free only when its transcript is known to be kept on a disk of this machine, and a conversation of agy carries no transcript in the list, so it was never known. The helper session traced it on the owner's machine: no process of agy in the folder, none naming the conversation, and the chat refused for the three minutes after the `/exit` line.

## The change

`components/chats/src/chats/live.rs`: where a chat is kept is asked of its transcript, and for a conversation of agy of the file of the person's home that lists it. `lico-chats 0.0.8`.

## Test

| Test | What it pins |
|---|---|
| `test_the_agy_conversations_join_the_list_of_this_machine_when_the_window_asks_and_in_no_other_list` (one case added) | with a real host in a private home: a conversation whose last line, a `/exit`, was written this second, in a folder where no agy runs, is not marked as running elsewhere |

The gate of this change: 124 tests in 39 files passed, 25.2 s, peak 882.1 MiB (43 files selected, 2 kept their receipts); the test of the agy list, 2 tests, 7.7 s.

## Left

- The host does not ask the rule when a session of agy is created with a conversation named (`lico session new`, the start command): only the window refuses, from the mark on the card. A conversation a terminal of agy holds can so still be continued from the command line. Next phase.
- Not tried with the real program: the test writes the line of the list itself.
