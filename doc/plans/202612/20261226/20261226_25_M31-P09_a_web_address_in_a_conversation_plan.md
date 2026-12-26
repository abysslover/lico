# M31-P09 Plan: A Web Address in a Conversation

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P09-web-addresses`
- Approved: the owner's words of 2026-12-26: `[title] (http://localhost:8888/xxx)` cannot be clicked, and Lico's own browser is better than an outside one, because the sessions can reach it
- Updated: 2026-12-26

## Why

The reader of names skipped everything with `://`, so no web address in a conversation was a link. What did open (a file `.html`) opened outside of Lico, where no session can read it. Some common ways to write a file's name were not known either.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Addresses are found in the text, without the marks and the Korean particles around them; a title and what is behind it are one link | `weblink_tests.rs` |
| S02 | A click opens a tab of Lico: one for the services of this machine for `localhost`, else an ordinary one. A tab that shows the address already is used again. What the browser's guard refuses goes to the person's own browser | `weblink_tests.rs`, `tests/test_file_link_window.py` |
| S03 | A right click on a link has a menu | the same |
| S04 | `#L42`, `:10-20`, `file://`, `%20`, a title before a path, a name with a space between quotes | `weblink_tests.rs` |

## Personal data & security

An address is data an agent wrote: nothing loads before the person clicks. The rules of the browser do not change: a tab for this machine reaches nothing else, an ordinary tab reaches public addresses only, `file://` is not loaded. An address with a user name in it is no link, because it hides where it goes. In a session on another computer `localhost` is no link.

## Not in this phase

A `.html` file still opens in the person's own browser, because Lico's does not load files.
