# M25-P33 Plan: The Time Of A Line Is There When The Line Is: The Window Asks For The Times Of What The Screen Shows, At Once, And The Patch Version Rises With Every Phase

- Status: done, local (2026-11-28; the owner's message of 2026-11-28 after M25-P32: why does the time on the right fill in so slowly when the conversation is already known by scrolling; why does the patch version stay at 1 when it should rise with every phase; "go on to the next work, and raise the patch version"; taken as the approval of the branch prefix `phase/M25-P33-`)
- Version: 1.1.0 (this document's own version; the product becomes `0.9.14` with this phase, see step 0)
- Branch: `phase/M25-P33-times-follow-the-screen` from the tip of M25-P32 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: M24-P11a/b (the window's side of the `stamps` request is `gui/times.rs`, the host's side `core::stamps`) and, for the lines of an agy store (negative numbers), [M25-P26](20261128_03_M25-P26_agy_conversation_paged_view_plan.md).

## Why

The owner scrolls up through a big agy conversation (every saying of it can be reached now, down to the very first) and the **time on the right of each block comes late**: the lines are on the screen and the column of times is empty for a while. "The conversation is already known by scrolling, there is no reason for the time to come later."

**Measured** (a private window, a private host, a store of 800 steps made with the SQLite library, the window's own state dump sampled every 40 ms, no part of the owner's machine looked at):

| what the person does | lines on the screen | times drawn | the requests of the window |
|---|---|---|---|
| one page key at a time (six times) | at once | 0.45 to 0.72 s later | 1 each (the lines of the next screens are read ahead, so a page key hides most of it) |
| the wheel flung through the conversation (150 notches) | after 0.34 s | **0 rows until 1.71 s** | 2 (the first covered 2,000 of 3,264 lines, the second came one tick later) |

The cause is in how the window asks (`gui/times.rs`): the times are a **separate request** (`stamps`), asked **once per tick (1 s)**, **one at a time**, for **at most 2,000 lines**, and always **from the edge of what is already known toward the edge of what the view holds**, not from the lines that are on the screen. A view that holds lines far from the known range (the pages read ahead, a fling of the wheel, a jump to the top) therefore has no times on the screen until the request has walked the whole gap: `ceil(gap / 2000)` ticks plus the wait for the next tick. The longer the conversation, the longer the wait (a conversation of 50,000 lines: up to 25 s of an empty column when the person goes to the top).

## Design

- **The lines on the screen first.** The painting of a frame (`Times::paint`, which already knows the lines on the screen and their sequence numbers) keeps the range of the sequence numbers it showed. `Times::next` asks for that range before anything else, when it is not inside the known range: a screen **near** the known piece extends it toward the screen (at most 2,000 lines); a screen **far** from it (the gap is longer than half a span) starts the piece again around the screen (the one-piece rule of M24-P11a stays, so what is asked and kept stays bounded). When the screen is known the old order goes on (the newest first, then the lines the view holds, 2,000 lines a tick) so that the gutter is ready before a scroll.
- **At once, not at the next tick.** A frame that shows lines outside the known range wakes the window's loop about 30 ms later with one event (`Ev::Fast`: a channel that the painting sends to and a thread that waits on it, so an idle window has no wakeup of its own), and that event asks, with the same rule of one request at a time. The one-second tick stays as it was, for the prefetch and for the retry of an answer that never came.
- **Nothing else changes**: the protocol (`stamps` is as it was), the host, the gutter, the estimates (`~`), the lines below zero of an agy store, the retry after ten ticks.
- **Not done here, said plainly**: sending the times with the page of lines (`history`, the lines of an agy store carry the time of each saying already inside the host) would remove the round trip altogether; it is a change of the protocol and of the window's reading of a page, and the round trip of this phase is one local request (tens of milliseconds). It stays an option if the measurement after this phase still shows a wait.

## Steps

0. [x] **The patch version rises with every phase** (the owner's word of 2026-11-28: the patch should have risen with each phase, "almost in step with the phases", and it stayed at 1). Until now a version was a release that the owner asked for (`0.9.1` was M25-P12), so the twelve phases since it (M25-P13, P14, P18, P19, P23, P24, P25, P26, P29, P30, P31, P32) were collected under "Unreleased, after 0.9.1" and the binary kept saying `0.9.1`. From now on **every phase raises the patch by one in its own last step**, and the twelve are counted now, one patch each in the order they were finished: P13 = `0.9.2`, P14 = `0.9.3`, P18 = `0.9.4`, P19 = `0.9.5`, P23 = `0.9.6`, P24 = `0.9.7`, P25 = `0.9.8`, P26 = `0.9.9`, P29 = `0.9.10`, P30 = `0.9.11`, P31 = `0.9.12`, P32 = `0.9.13`; **this phase is `0.9.14`**. No binary carried the numbers between (they are a count, written in the CHANGELOG), the first one to carry a new number is the build of this phase. The product version in `Cargo.toml`, `Cargo.lock`, the README, the title of the guide, `tests/test_single_executable.py` and `tests/test_control_parity.py`. The patch climbs to 99 before the minor moves, as before; the minor and `1.0.0` are not touched. (The old note "do not cut a release for every phase" is withdrawn: a phase now raises the patch; what stays the owner's word is publication, a push or a merge.)
1. [x] **Tests first**: unit tests of the choice of the next request (a screen far from the known piece is asked for around itself and the piece starts again; a screen near it extends it toward the screen; a screen inside it asks nothing and the old order goes on; a screen partly outside the lines the view holds is cut to them; no screen known asks as before) and of what the painting keeps (the range of the lines shown, whether it is inside the known range); a window test with the real host and the store of the measurement above (a fling of the wheel: one request, made by the fast event, covers the screen, and the times are drawn without the second tick), run red on the old code first.
2. [x] `gui/times.rs`: the range of the screen kept by `paint`, `next` with the order above, the fast event (`Ev::Fast`, a thread and a channel, the counter `fast` in the state dump), `gui/mod.rs`: the event and its arm (the file is within eight lines of its ceiling and gets three).
3. [x] **Measured again** with the same script (the same store, the same fling, the same sampling): the column had its 39 rows at the first sample, 0.33 s after the key, when the screen had stopped (before: 0 rows until 1.71 s); the old order made 2 requests for the fling, the new one 1 for the screen (and the prefetch of the lines the view holds follows, once a second).
4. [x] Mutation checks of the new rules (10 mutants, all caught: 6 unit, 4 window), the guide (the title and a line on the time column), the CHANGELOG (the twelve phases get their patch numbers, this one is `0.9.14`), the plan statuses, the changed-files suite, the commit, `~/bin/lico` rebuilt.

## Personal data and security

Nothing new is read or kept: the window asks the host for the times of lines it already shows, with the request it already had. The request is bounded as before (one at a time, at most 2,000 lines, the host answers at most 2,048 runs). The wake of the loop is one event per frame that shows lines outside the known range, at most one per 30 ms, and none for an idle window.

## Manual inspection

Open a big agy conversation (the one that opened empty and red before), fling the wheel up, press Home or End, drag through it: the column of times on the right is filled in the moment the lines are, not a second or more later; the first screen of a session still has its times.

## Not in this phase

- The times inside the page of lines (see Design); P27 (the sub-agent cards of Codex), P28 (the pinned Bot) and the other proposals stay where they were.
