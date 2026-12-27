# lico-usage 0.0.1: the specification

**Purpose.** Count the tokens each program used on each day from the records Claude Code and Codex keep themselves, read each record once and later only what was added to it, and keep the sums in one small file. For programs that keep no such record (Agy, a model of the person's own) the host tells what each turn used as it ends. It asks no provider, opens no conversation for a person and owns no session or account.

## Public API

| Name | Meaning |
|---|---|
| `Used { fresh, again, out }`, `add`, `work` | The tokens of an answer or a day: read for the first time (with what was put into the provider's cache), read again from the cache, written. `work` is `fresh + out`. |
| `day_of`, `day_text`, `day_from` | The day of a moment in the time of this machine (days since 1970), and its text `2026-12-27`. |
| `claude_line`, `codex_line` -> `Said { at, used, mark }` | What one line of a record says was used. A Claude record repeats an answer on several lines with the same `mark`; a Codex record says the sum of the conversation, so the sum before is given and the new one comes back. |
| `Record { program, path, size, written }`, `records(homes, since)` | The records under the homes of the programs that were written since a moment, the newest first. |
| `Book { days, seen }`, `load`, `save`, `add`, `between` | The sums of the days for each program, and for each record how far it was read. |
| `count(book, records, go_on)` | Reads what is new in the records and adds it to the book; `go_on` is told the bytes read and may end the count, which then goes on from there the next time. |
| `turn_used(state, program, used)`, `turns(state)` | Adds what a turn that just ended used to the sums of today in `usage_turns.json` of the folder `state`, and what was added so far by day and program. |

## Invariants

- **I1** A record is only read. Nothing of what was said in it is kept: the file of the book holds days, sums, paths and offsets.
- **I2** A line is counted once: an answer on several lines by its mark, a record that grew from the byte after its last whole line. A record that became shorter is begun at its new end: what it held was counted.
- **I3** A line over `MAX_LINE` (4 MiB) is passed over; the memory does not grow with a record.
- **I4** The book is written to a file of its owner alone and put in place by a rename; one that cannot be read is an empty book.
- **I5** Turns that end at the same time are added one after the other; a turn that used nothing writes nothing.

## Errors

A home, a record or a line that cannot be read is left out. `Book::save` gives the error of the file system. `turn_used` says a failure on the standard error and goes on: a turn is never held up by its count.

## Dependencies

`lico-util`, `memchr`, `serde_json` and `std`.

## Versioning

`0.0.1` (`M33-P21`): the first.

## Tests

Seven unit tests (the lines of both programs, the days, the book, turns that end together, a record that grows) and the public surface in `tests/contract.rs`.

## Known limits

- Agy and local models write no token counts into a record: they are counted from the first turn under this version on, and only inside Lico.
- An answer that a program copied into a second record (a conversation that was forked) is counted twice; 61 of 51,850 answers in the measured week.
- The day is the one of this machine's clock now: a day spent in another time zone is not told apart.

## Changes

- 0.0.1: the component.
