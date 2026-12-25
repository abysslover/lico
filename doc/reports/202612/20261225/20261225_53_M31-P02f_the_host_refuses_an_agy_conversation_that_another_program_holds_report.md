# M31-P02f Report: The host refuses an agy conversation that another program holds

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #83, main at a6541a65
- Version: 1.0.1
- Plan: [M31-P02f plan](../../../plans/202612/20261225/20261225_52_M31-P02f_the_host_refuses_an_agy_conversation_that_another_program_holds_plan.md) (1.0.0)
- Branch: `phase/M31-P02f-the-host-refuses-an-agy-conversation-held-elsewhere`
- Verdict: pending (the owner's try, after Lico is restarted)

## What a person sees

A conversation of agy that a terminal of another program holds is refused by every way of opening it, the command line included: `that chat is being written by a program running elsewhere`. Nothing is started. Once the terminal ended it opens.

## What was wrong

The host asked the rule "is another program writing this chat" for Claude and Codex and skipped it for agy. Since M31-P02d the window refused such a conversation from the mark on its card; a creation from the command line or from the start command was not refused. The report of M31-P02d did not say so. The helper session pointed at it.

## The change

- `components/chats/src/chats/mod.rs`: `chats::agy_live_reason_of(cwd, session)`, the rule for one conversation of agy: judged as its card in the list is, and one the list does not hold by the processes alone. `lico-chats 0.0.9`.
- `src/host/hostd/src/new_session.rs`: a creation that names a conversation of agy no session of this host holds asks it and answers `chat_running_elsewhere`.

## Test

| Test | What it pins |
|---|---|
| `test_a_conversation_named_by_its_id_opens_a_session_in_its_folder_and_one_session_holds_it_at_a_time` (one case added) | with a real host: while a made-up terminal `agy --conversation ID` runs, the creation of that conversation is refused and no session appears; once it ended the creation is taken |

The same case against the build before the change: the conversation was created (`ok: 1`), so the test is red without it.

The gate of this change: 496 tests in 109 files passed, 88.7 s, peak 929.6 MiB (2 kept their receipts). The selection is wide because a file of the host and a helper that other tests import changed.

## Left

- A terminal of agy that names no conversation holds, for Lico, every conversation of its folder written since it started (M31-P02d); the same holds here.
- Not tried with the real program: the terminal of the test is a made-up process of that name.
