# M35 - One Conversation, In Whichever Program

- Status: proposal
- Version: 1.1.0
- Project: Lico
- Updated: 2026-12-28
- Follows: M34
- Asked for: the owner's words of 2026-12-28. They moved a conversation from Claude to agy with `Reset session...`. The new one said in green that it came from another session, and nothing of the earlier conversation could be seen. They expected to read on upwards: Lico knows that the conversation was Claude's until then.
- Next gate: G1 (the owner's yes to the phases)

## Goal

A conversation that goes on in another program is still one conversation: the person scrolls up and reads what was said in the program before, and a line says where the program changed.

## What is so today (read in the code and in the owner's own case, 2026-12-28)

- `Reset session...` into another program makes a new session (`src/host/hostd/src/ipc/renewed.rs`, `elsewhere`). The program is told the last sayings; the window shows them as a notice of the host with most lines not shown.
- The earlier session is closed and not deleted. Lico's own record of it stays whole, so nothing has to be read from the program's files.
- **Nothing keeps which session the new one came from.** The registry has no such field; only a line in the log of the host says it. This is why the window cannot show the earlier part.
- `session.continue` has the same gap: its links are in memory only and end with the host.

## The owner's answer (2026-12-28)

`Reset session` in Claude is to behave as it did in the version before: no new window and no second session. In the same session, at once, the earlier conversation is seen, with only the green line that says it moved; the program starts with an empty context and is left a pointer to the earlier conversation. "Not approved": to delete or to move records of conversations.

## What M33-P34 already does of it

- A session keeps the conversations it went on from (`earlier` in the registry), also over a restart; they are no cards of their own, and a search or an opening of one leads to the session that went on (parts of P01 and P03).
- A move to another program copies the whole record of the earlier session, with its times, above the green line of the new one, and the new one takes over the list (P02, for moves made from now on). It is still a new session with a new id; the earlier one is closed and kept.
- Moves made before are looked for once: from the words of the hand-over and from the lines of a start that resumed. The first conversation of a session with neither is not found.

Still open: 5 and 6 of the list below for a very long record, `history` over the chain, and one id over a change of program.

## Done when

1. After a move from Claude to agy, scrolling up over the beginning of the new conversation shows the earlier one, in order, to its first line.
2. A line stands where the program changed, with both names and the time.
3. It holds over several moves (Claude, agy, Codex) and after a restart of the host and of the window.
4. Search finds words of the earlier part and opens them in their place.
5. When the earlier session was deleted, the line says so. Nothing is left out in silence.
6. Opening a long conversation takes no longer than now: the earlier part is read when the person scrolls to it.

## Phases

| Phase | What | Status |
|---|---|---|
| M35-P01 | Each session keeps where it came from: the earlier session, its program and the last line of it. Both ways of moving write it. For the moves made before, it is looked up in the log of the host where it is still there | proposed |
| M35-P02 | The window reads on upwards into the earlier session, with the line between them; several moves in a row | proposed |
| M35-P03 | Search, and the reading of a conversation by other sessions (`history`), follow the same chain | proposed |
| M35-P04 | The new program can look up the earlier part when it needs it, and is told how; it does not get all of it at the start, so its context stays small | proposed |

## Out of scope

- Joining two conversations that were never moved from one to the other.
- Turning Claude's own files into files of agy: each program keeps its own record.

## Personal data & security

The chain names sessions of the same person on the same computer. A session that may not read another one by the rules of today may not read it through the chain either.
