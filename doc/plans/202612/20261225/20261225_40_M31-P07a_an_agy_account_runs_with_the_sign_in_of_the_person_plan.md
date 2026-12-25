# M31-P07a Plan: An Agy Account Runs With The Sign-in Of The Person

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07a-agy-account-uses-your-sign-in`
- Approved: OD-246, A (2026-12-25): nothing changes in how agy is started; the documents and the account screen say the truth
- Updated: 2026-12-25

## Why

Lico starts an agy session of an account in the private home of that account. The guide said since M25 that the program keeps its own sign-in there and that two agy accounts never share one. Measured on 2026-12-25 with no turn, in an empty private home: the program answers signed in as the person, and with the name of the session bus pointed at an empty folder the same start answers `Authentication required`. So the sign-in is the person's, found over the session bus of the desktop session, and an account keeps only its own settings and conversations.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The screen of a new agy account has one line that says so, where the other providers have their host | one unit test of the screen |
| S02 | The guide's sentence corrected; `lico 0.10.35` | the gate of what changed |

## Not done, by the owner's choice

How agy is started does not change. Cutting the session bus for an account (option B of the card) was not chosen.

## Personal data & security

No sign-in is read, copied or shown by this change; the line is a fixed text.

## Manual inspection

The line on the screen of a new agy account, after Lico is restarted (`Ctrl+A`, the plus, the agy picture).
