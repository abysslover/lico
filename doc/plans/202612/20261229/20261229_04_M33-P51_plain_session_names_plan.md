# M33-P51 — a session has the name it was given, and a name means one session (2026-12-29)

> Status: in_progress
> Approved: the owner's request of 2026-12-29. Not approved with it: a move to `main`, a push to GitHub, a release, a change of the sessions that have the longer names already.
> Branch: `phase/M33-P51-plain-names`
> Decided on the Dashboard (cards 50 and 51, 2026-12-29): no second session of the same name; the work goes on in the earlier session in a new context, with the earlier conversation above exactly one line, and at once. The sessions that had the longer names lose the ending. Not approved: to delete a conversation, to change a file or a commit of another project.
> Motivation: work for a session that was off was given to a new one called `<name> - made by <caller>`, which knew nothing of the earlier conversation. The owner had not asked for it.

## Cause

1. An agent asked for the session by its name with `resume`. That was refused for agy, with words about the model and the effort, which were not the reason.
2. It asked again without `resume`. Lico looked for a session of that name only when the project's file names it, and only among those that run.
3. `- made by <caller>` was put behind every name an agent gave.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | The name is what the agent said, or none. Who made the session stays in the registry (`made_by`), where the limits read it | `create/names.rs`; `tools/create.rs` with the whole program |
| S02 | A session of that name in that folder is meant, also under its older, longer name: one that runs is told with its id, one that is off goes on in an empty context below its earlier conversation: one line `[new context]`, and the last turns and the work of the call are one message, so that it begins at once. With `resume`, or without work, it is opened with its whole conversation. `created` is false | `a_session_that_is_off_is_opened_again_by_its_name_and_no_second_one_is_made`; for agy, as it was reported, `a_session_of_agy_that_is_off_is_found_by_its_name_also_with_resume_…` |
| S03 | Refused, with what to do: the caller's own name, the name of a running session of another folder, a session that is off and of another program | `create/names.rs` |
| S04 | `resume` for agy without such a session is refused with the true reason | `create/names.rs` |
| S05 | Such a session stays one conversation: one card in Chats, found by a search, also after Lico was started again. The conversation before is remembered before the program starts, also for `Reset session` and for going on by itself: the number of the new one could reach the registry first, and a restart then showed two cards | `one_conversation.rs`, for Claude, Codex and agy |

## Left out

- A search does not find the earlier conversations of agy in an account: Chats reads the history of agy in the home of the person only (since M23-P04b).
- `@Name` goes on finding the longer names.

## Manual inspection

Close a session, then ask an agent of the same folder to open a session with that name: the closed one goes on below its earlier conversation and one line `[new context]`, and the list has no new row.
