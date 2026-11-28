# M25-P31 Plan: The Lines A Resumed Conversation Is Opened With Carry The Real Time Of What Was Said (Year, Month, Day, Hour, Minute), Not The Moment Of Opening

- Status: done, local (2026-11-28; the owner's second word of 2026-11-28 in the six-part message; the branch prefix `phase/M25-P31-` approved by the owner's yes, "셋 다 허가 (Recommended)", 2026-11-28)
- Version: 1.1.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P31-real-times-seeded-lines` from the tip of M25-P30 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P26](20261128_03_M25-P26_agy_conversation_paged_view_plan.md) (stage 2a gave the lines **above** the tail the real times of the store; the tail itself was left as it was: "Not changed: the seeded tail shows the time of opening").

## The owner's words (2026-11-28)

"스크롤하기 전 상태의 일정 경로까지만 대화 년월일시분이 보임." (before scrolling, the year-month-day-hour-minute of the conversation is shown only up to a certain point.)

## What was found (read-only, 2026-11-28)

Asked from the host for the times of the TRI-UI-Critique session (`stamps`, lines -12080 to 145):

- the 163 lines **above** the tail (numbers below zero, read from the store) have 27 distinct real times, from 2026-11-27 23:29 to 2026-11-28 01:07;
- the 145 lines of the tail (0 to 144), which are the last 24 sayings and the ones the window shows first, all carry **one time**, 2026-11-28 08:53, the moment the session was opened, because the seeding writes them to the log as new lines (`seed_resumed_transcript` calls `append`, which stamps "now"). Their real times are between 01:07 and 08:53.

So the first screen shows the opening time on every line, and the real times begin only after the person scrolls above it. The same seeding is used for Claude and Codex, so the same is expected there.

Also found while reading the seeding (to check first, step 1): `read_turns_from_jsonl` reads **the front** of a Claude or Codex record (`.lines().take(2000)` over a reader limited to the first 256 KiB), then keeps the last 24 turns of that. For a record longer than that the tail shown on opening would be a part of the **beginning**, not the end. This is measured on a long conversation before anything is changed.

## Design

- The reader of each program returns, with every saying, **its time in seconds**: agy from the store (`5.1.1`, the same number `stamps` already reads), Claude from the `timestamp` of each line of its record, Codex from the `timestamp` of its events. A saying with no time keeps none (not the time of opening): the line is then stamped as an estimate from the nearest neighbour that has one and marked approximate, as the window already does for estimated times (`approx` in `stamps`).
- The seeding writes the lines **with those times**: an `append_at(line, secs)` beside `append`, which records the run's time in the sidecar the way the live lines' times are recorded. Only the seeding uses it; nothing live changes.
- The tail of a Claude or Codex record is read **from the end** (the last 256 KiB, cut at a line boundary), so what opens is the end of the conversation.
- The gutter shows the full date and time (`YYYY-MM-DD HH:MM`) as it does for older lines; a day boundary shows the date once, as today.

## Steps

1. [x] Measured (counts and times only): the 145 seeded lines of the TRI-UI-Critique agy tab all carried the opening time (see above); and on this machine 2,210 of 2,258 Claude records are longer than the 256 KiB the old seed read (1,866 longer than 2 MiB), so the old reading of the front was the common case, not an edge.
2. [x] The three readers return the time with each saying (`Turn = (is_user, text, Option<u64>)`; Claude and Codex from the `timestamp` of the line via `quota::parse_iso8601_ts`, agy from `Said.at`); unit tests with records made like the real ones, and a saying without a time.
3. [x] `Session::append_at(data, secs)` and `Log::append(.., secs: Option<u64>)`; the run's time is `secs` or the moment of writing, so the live path is the same (`None`); a unit test (`a_record_written_as_of_a_time_is_stamped_with_that_time_and_none_is_now`). The sidecar file is the existing one (P11a), so a restart of the host keeps the times.
4. [x] The tail of a Claude or Codex record is read from the end (`tail_of`: the last 256 KiB, the line the cut falls in is dropped; the 2,000-line cap is gone); unit tests (a record three times the limit; a cut inside a three-byte letter) and a host test with a 700-saying record.
5. [x] A host test per program through `stamps` (`tests/test_seeded_times.py`: Claude, Codex, a long Claude record, the agy store) and an X-window test (`tests/test_seeded_times_window.py`: the gutter of the first screen shows the times said, none shows today).
6. [x] Mutation checks (8 in the host, 1 more in the window: the append that ignores the time), the guide 1.56.0, the CHANGELOG, the changed-files suite, the commit, `~/bin/lico` rebuilt.

## Decisions taken while building

- The line that says the conversation was resumed takes the time of the first saying (not the opening time), so the times go forward from the first line to the last saying and never jump back.
- A saying with no time takes the time of the one before it; leading ones take the next known one; a conversation with no time at all keeps the old behaviour (the moment of opening). No estimate mark is added: the lines of the tail are real sayings with a neighbour's time, and the window already marks estimates for logs that have no time book.
- The 2,000-line cap on the record was dropped: the 256 KiB read from the end bounds the work.

## Personal data and security

Times are numbers; no content is added to any message. The records are read as before (the owner's own files, read-only, no link followed).

## Manual inspection

Open an old Claude card, an old Codex card and an old agy card: every line of the first screen shows the time it was said; scrolling up changes nothing about the lines already seen.

## Not in this phase

- The times of a conversation that has no time in its record at all (estimates stay as they are).
- Relative or friendly dates ("yesterday"): the owner asked for year, month, day, hour and minute.
