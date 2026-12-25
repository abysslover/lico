# M31-P07a Report: An agy account runs with the sign-in of the person

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #77, main at 52102fbd
- Version: 1.0.1
- Plan: [M31-P07a plan](../../../plans/202612/20261225/20261225_40_M31-P07a_an_agy_account_runs_with_the_sign_in_of_the_person_plan.md) (1.0.0)
- Branch: `phase/M31-P07a-agy-account-uses-your-sign-in`
- Approved: OD-246, A (2026-12-25)
- Verdict: pending (the owner's look at the line, after Lico is restarted)

## What a person sees

The screen of a new account, with **agy** chosen, has the line `Sign-in:  yours, of this desktop. The account keeps its own settings and chats.` where Claude and Codex have the line of their host. Nothing else of the window changed, and how agy is started is as it was.

## What was corrected

The owner's guide (1.68.10) no longer says that an agy account keeps a sign-in of its own: every agy account of Lico runs signed in as the person, and two agy accounts cannot be two Google accounts.

## Tests

| Test | What it pins |
|---|---|
| `the_screen_of_a_new_agy_account_says_that_the_sign_in_is_the_persons_and_what_the_account_keeps` (`account_cards.rs`) | the line is there for agy, at the place of the host, and not for Claude |

The gate of this change: 274 tests in 80 files passed, 82.2 s, peak 1,277.0 MiB (the screen is a part of a module that many screens use). In the real window on a private display the line is shown whole under the three pictures.

## Left

- The owner's look at the line in the real window.
- Two different Google accounts in two agy accounts of Lico are not possible; that is the choice of the card, not a fault to repair.
