# M25-P31 Plan: The Lines A Resumed Conversation Is Opened With Carry The Real Time Of What Was Said (Year, Month, Day, Hour, Minute), Not The Moment Of Opening

- Status: draft (2026-11-28; the owner's second word of 2026-11-28 in the six-part message; the branch prefix `phase/M25-P31-` approved by the owner's yes, "셋 다 허가 (Recommended)", 2026-11-28)
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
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

1. [ ] Measure the two things on the owner's machine (counts and times only): the span of times of a resumed Claude and Codex conversation's seeded lines, and which part of a long record the seed reads today.
2. [ ] The three readers return the time with each saying (unit tests per program with records made like the real ones; a saying without a time).
3. [ ] `append_at` and the sidecar run for the seeded lines (unit tests: the runs, the order, the line numbers, a restart of the host keeps them).
4. [ ] The tail of a Claude or Codex record is read from the end (a test with a record longer than the old limit: the last turns open, not the first).
5. [ ] A host test per program through `stamps` (a resumed conversation: the times of the first lines are the real ones, not the opening time) and an X-window test (the gutter of the first screen shows the real times).
6. [ ] Mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (the prefix is approved), `~/bin/lico` rebuilt.

## Personal data and security

Times are numbers; no content is added to any message. The records are read as before (the owner's own files, read-only, no link followed).

## Manual inspection

Open an old Claude card, an old Codex card and an old agy card: every line of the first screen shows the time it was said; scrolling up changes nothing about the lines already seen.

## Not in this phase

- The times of a conversation that has no time in its record at all (estimates stay as they are).
- Relative or friendly dates ("yesterday"): the owner asked for year, month, day, hour and minute.
