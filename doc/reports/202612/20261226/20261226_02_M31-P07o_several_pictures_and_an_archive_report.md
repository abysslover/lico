# M31-P07o Report: Several pictures, and an archive

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07o plan](../../../plans/202612/20261226/20261226_01_M31-P07o_several_pictures_and_an_archive_plan.md) (1.0.0)
- Branch: `phase/M31-P07o-several-pictures-and-an-archive`
- Verdict: pending (the owner's try)

## What a person sees

A second picture stands beside the first: `[2 pictures: ... | ...] - Esc removes the last`. Up to four go with one message.

The right button on a card of Chats has a second line. `Archive (read only)` puts the conversation away; for one whose program runs the line says `Archive (ends its program)`. An archived card is dim, says `Archived` and keeps its time. A click shows what was said; the box says that it is read-only. `Take out of the archive` is in the same menu.

## The change

- `src/host/gui/src/gui/picture.rs`, `reconnect.rs`: the pictures of a session as a list, and one place asked of the host for each.
- `components/calls/src/input.rs`, `components/core/src/program.rs`, `src/host/hostd/src/claude.rs`: several pictures with one message.
- `components/chats/src/chats/archived.rs`, `src/host/hostd/src/put_away.rs`: what is archived, and what the host does with its own sessions.
- `src/host/hostd/src/new_session.rs`: an archived conversation is opened without its program, as those of agy are.
- `src/host/gui/src/gui/chatmenu.rs`, `chatcard.rs`, `sidebar_chats.rs`: the menu, the card and the click.

## Refused

A conversation at work is not archived (`busy`), so nothing is cut. A pinned Bot is not either (`bot_pinned`). `session.resume` and `session.create` answer `archived`.

## Found on the way

The first version of the archive still made a card `now` when it was looked at, because the session that shows it is new. The window test found it; an archived conversation now has the time of its record.

## Test

The full gate: 935 passed, 19 skipped by their receipts, 205.0 s, peak 1,352.1 MiB; every receipt matches its inputs.

## Left

- Several pictures were tried with the double of Claude Code, not with a real turn.
