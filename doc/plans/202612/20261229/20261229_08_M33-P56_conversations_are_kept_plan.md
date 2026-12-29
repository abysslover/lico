# M33-P56 — conversations are kept (2026-12-29)

> Status: in_progress
> Approved: the owner's request of 2026-12-29 (nothing that was said may be lost after 30 days). Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P42-all-rust`
> Motivation: two holes were found while the store of what was said (M33-P52) was designed.

## What was wrong

- The copy of all conversations (`lico archive`, M25-P29) is made every half hour by a child process of the host. After an install the host still runs from the replaced file, which Linux names `... (deleted)`; the child could not be started and nobody was told. On 2026-12-29 no copy was made from 02:01 to 12:31, and there were such gaps on the two days before.
- Claude Code deletes, when it starts, every record that nobody wrote for 30 days, unless `cleanupPeriodDays` says otherwise. The person had set 3650 in their own home; the home of an account has no such setting. Measured with 2.1.358 in an empty home with a record of 40 days ago: without the setting it was deleted at the start, with it in `--settings` it stayed.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | The schedule starts the program that is in the place of the old one. A pass that was not made is said in the log of the host, once, and tried again after five minutes | `a_program_that_was_replaced_while_the_host_ran_is_the_one_in_its_place` |
| S02 | A session of an account is started with the person's own `cleanupPeriodDays`, unless the home of the account says it itself | `an_account_keeps_its_conversations_…`; `accounts/lifecycle.rs`, `far/work.rs` with the whole host |

## Manual inspection

Install a new build and leave the window open: `lico archive --status` shows a last pass that is at most about half an hour old.
