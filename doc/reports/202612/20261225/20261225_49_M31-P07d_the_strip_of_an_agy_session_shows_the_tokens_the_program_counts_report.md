# M31-P07d Report: The strip of an agy session shows the tokens the program counts

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #81, main at 62bf0bca
- Version: 1.0.1
- Plan: [M31-P07d plan](../../../plans/202612/20261225/20261225_48_M31-P07d_the_strip_of_an_agy_session_shows_the_tokens_the_program_counts_plan.md) (1.0.0)
- Branch: `phase/M31-P07d-the-tokens-of-an-agy-session`
- Verdict: pending (the owner's look at the strip, after Lico is restarted)

## What a person sees

The strip under a session of agy shows `Tok: in:... out:...` with figures once a turn has run, as it does for Claude and Codex. The figures are of the turns that ran in Lico since the session was made; what the conversation used before, in another program, is not in them.

## How

- **`components/agy/src/conn.rs`** (`lico-agy 0.0.3`): `usage_of` reads a usage update that counts the turn (`_meta.antigravity.turnUsage`: the tokens read, with those read from and written to the cache, and the tokens written) and the conversation gives the host the effect `Usage`. The update right after a conversation is opened counts no turn and gives nothing.
- **`components/host-guard/src/tokens.rs`** (`lico-host-guard 0.0.2`): `observe_agy` keeps the count of the turn that runs (the program counts from the start of the turn, so a later count takes the place of the earlier one), `agy_turn_ended` adds it to the total.
- **`src/host/hostd/src/agy/mod.rs`**: the effect is counted, and the end of a turn closes the count.

## Tests

| Test | What it pins |
|---|---|
| `a_usage_update_counts_the_turn_and_one_without_the_count_says_nothing` (`components/agy/src/tests.rs`, new) | the cache is counted as read; an update without the count, another kind of update and an answer give nothing |
| `a_turn_ends_one_input_less_not_busy_when_none_follows_and_what_was_asked_is_over_with_it` (`src/host/hostd/src/agy/tests.rs`, extended) | a later count of a turn replaces the earlier one; the next turn is added to the turns before |

The shape of the update is the one the real program sent in the turn of M31-P07c (five usage updates, four of them with the count of the turn). The gate of this change: 221 tests in 49 files passed, 33.1 s, peak 832.9 MiB (58 files selected, 7 kept their receipts). In the real window on a private display, with the stand-in of agy sending the count of a turn in the shape of the real program (12,000 read, 500 read from the cache, 3,400 written), the strip shows `Tok: in:12.5k out:3.4k` and the host answers the same figures.

## Left

- Not tried with the real program after this change: the first figures in the real strip are the owner's to see.
- `Wk` for agy stays `--`: the program was not seen to report a weekly figure over the protocol.
- How full the context is (the program reports `used` of `size`) is not shown; the strip has no place for it yet.
- The strip names an agy session `agy (default)` while the session has not said which model it runs on.
