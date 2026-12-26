# M31-P07i Report: A named session is in the list at once

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07i plan](../../../plans/202612/20261225/20261225_64_M31-P07i_a_named_session_is_in_the_list_at_once_plan.md) (1.0.0)
- Branch: `phase/M31-P07i-a-named-session-is-in-the-list-at-once`
- Verdict: pending (the owner's try)

## What a person sees

A session made or renamed by a command, an agent or the window is in the open Chats list within about a second, under its name.

## The change

- `components/chats/src/chats/mod.rs`: the name of the session before the first words that agy keeps.
- `src/host/gui/src/gui/sidebar_chats.rs`: `chats_follow`; `ui.rs`: called when the host's list of sessions says something else than before.

## Test

One new test in `tests/test_agy_chats.py` (made with a name and a conversation to resume, then renamed, with the list open), failing with the program of before the change.

The gate of this change: 937 tests in 196 files passed, 195.6 s, peak 1,272.6 MiB.

## Left

- Whether an agy session is told the socket of the host: the owner's decision.
