# M28-P05e Plan: What A Saying Is Becomes A Component (`lico-sayings`)

- Status: in_progress (the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.0
- Branch: `phase/M28-P05e-sayings-component`, on `phase/M28-P05d-claude-record-component` (`d295440`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05d (`lico-claude-record 0.0.1`, `lico-util 0.0.3`)
- Version of the program: raised by one patch (0.9.52) in the last step; the component starts at `lico-sayings 0.0.1`; `lico-util` goes to 0.0.4 (the time parser)

## What this phase is for

Three adapters read three kinds of record (Claude's JSONL, Codex's rollouts, agy's SQLite store), and the host asks one question of all of them: what was said, by whom, and when. For Claude and Codex the answer is decided in one place that is spread over three files of the host: `injected.rs` (text a person did not type: slash-command markup, a background task's notice, Orca's wake-up sentence), `chats/mod.rs` (`claude_msg_text`, `codex_msg_text`, `is_codex_system_text`) and `chats/seed.rs` (`Sayings`, `Turn`, `read_turns`, the line-by-line collector with its byte bound). The Chats list, the opening of a tab, the follower, the hand-over and the adapters of `records` all call it, so it is the one rule that must not drift between them (`chats::Sayings` says so in its own comment).

Nothing in it needs the host. It reads one parsed JSON line and answers; it holds no file, session, account or socket. The one thing it takes from the host is the time parser (`quota::parse_iso8601_ts`), which is a pure function that has nothing to do with quota: it goes down to `lico-util`, where `quota` and the new component both take it.

## SEEN IN CODE (2026-12-11)

- `injected.rs` (104 lines, 3 tests): `orchestration_wakeup`, `person_text`, `not_a_title_line` and two private helpers; it names no other module ("it reads no file and knows no other module").
- `chats/mod.rs` `is_codex_system_text` (`pub(super)`), `claude_msg_text`, `codex_msg_text` (`pub(crate)`): they call `injected` and `serde_json` only. Users: `chats/{index,seed,turns}`, and through `Sayings` the adapters of `records`.
- `chats/seed.rs` `Turn` (a tuple), `Sayings` (`new`, `feed`, `finish`, `dropped`) and `read_turns`: `std` (`VecDeque`, `Read`, `BufReader`), `serde_json`, the three rules above and `quota::parse_iso8601_ts`. Users: `chats/{seed,follow}`, `records/{claude,codex}`.
- `quota::parse_iso8601_ts` and `days_from_civil` (about 60 lines): `std` only. Used by `quota::reset_ts` and by `Sayings::feed`.
- `folders.rs` takes `injected::not_a_title_line` (the title of a card), `chats/mod.rs` takes `injected` through the three functions.
- Tests that touch the rules: `injected` 3; `chats/mod.rs` 3 (a Claude message, a wake-up sentence as a Codex system text and as a title, the Codex stem and the system text filter); `chats/seed.rs` 3 (the transcript of a resumed Claude chat, of a resumed Codex chat, the time of each saying); `quota` 1 (three direct asserts of the time parser, the rest of the test is quota's own).

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Decide, for a record of Claude Code or Codex, what a saying is: whose it is, what it says, when; leave out what a program wrote for the person (command markup and output, task notices, teammate relays, Orca's wake-up sentence, the system prompts Codex records); collect the sayings of a stream of lines with a byte bound and say how many were dropped. It reads no file and owns no session, account or policy. |
| Public API (names SEEN) | `lico_sayings::injected::{orchestration_wakeup, person_text, not_a_title_line}`; `lico_sayings::{claude_msg_text, codex_msg_text, is_codex_system_text, Turn, Sayings, read_turns}`; `Sayings::{new, feed, finish, dropped}`. Everything else is private. |
| Invariants and errors | Only what stands for the person is judged: an agent's answer is kept whole, a person's text is kept as typed (not trimmed). A command with words is the words with its slash; a command without words, markup, and the wake-up sentence are nothing. A sidechain or meta line of Claude is nothing. A record with no message of its own is read from its events when the reader asks for the fallback, and only then (a message and its event are two lines, and a thing said would be shown twice). The oldest sayings go first when the bound is passed and are counted in `dropped`; nothing is lost without a count. A line with no readable time says `None`. Nothing panics on any JSON value. |
| Dependencies | `lico-util` (the time parser), `serde_json`. Nothing of the host. |
| Versioning | A change of what counts as a saying, or of what `Turn` holds, is a new version; the host pins `=0.0.1`. `lico-util 0.0.4` adds `time::parse_iso8601_ts`; nothing existing changes. |
| Contract tests | one for each of: a Claude saying (markup, a command with words, a block of markup next to a block of words, an agent's answer, a sidechain), a Codex message and the system text it leaves out, the wake-up sentence by shape and not by wording, the line that cannot title a chat, the transcript of a resumed Claude chat and of a resumed Codex chat, the time of each saying (and a line without or with a bad time), the fallback to events and not otherwise, the bound and the count of the dropped. |
| Pattern | A move. There is no edge to cut: the function that reads a time is the one thing taken from a neighbour, and it goes down one layer, not copied. |

`lico-util 0.0.4`: `time::parse_iso8601_ts(&str) -> Option<u64>` (seconds since the epoch; `Z`, an offset with or without a colon, an optional fraction; a time not after 1970 is `None`), with its three asserts and the refusals (a short string, a wrong separator, month 13, hour 24, an offset over 23:59).

## Steps

1. [ ] S1 `lico-util 0.0.4`: `time` (the parser and `days_from_civil` moved from `quota.rs`, the three asserts of the host test moved with the refusals added to the contract test); `quota` and `seed` take it from `lico_util::time`.
2. [ ] S2 `components/sayings/` (manifest, `SPEC.md`, `injected.rs` moved with `git mv`, `claude_msg_text`/`codex_msg_text`/`is_codex_system_text` and `Sayings`/`Turn`/`read_turns` moved verbatim into modules of the component, their unit tests, `tests/contract.rs`); the tests that mix a rule with a title (`derive_auto_title`, `clean_title`) or with `tail_of` stay in the host, cut at the line where they stop testing the component.
3. [ ] S3 The host: callers by prefix (`crate::injected::` and the three functions of `chats` to `lico_sayings::`), `chats::Sayings` becomes `lico_sayings::Sayings`, `lib.rs` loses `pub mod injected`, `spec/bot-index.md` and the comments that name `chats::Sayings` follow.
4. [ ] S4 Testmap (`injected` leaves the module list, the new component is declared first and an `[[inert]]` is not needed because no fixture file moves), `tests/test_selection.py` (the set for a `Cargo.lock` change gains the component; the temporary `[[inert]]` of P05d, `tests/fixtures/claude_record/*`, goes in this phase's code commit).
5. [ ] S5 Receipts (`lico-util`, `lico-sayings` and every dependent of `lico-util`), `check`, `graph`, `verify`; measure.
6. [ ] S6 Patch 0.9.52, CHANGELOG with the measure, the report, the milestone row.

## Acceptance

The component builds and tests alone; every moved test is still there (counts before and after in the report); the host tests are green; the cold host test build is not larger than the 1,229 MiB of P05d (sampling resolution is 1 MiB); the release program links at 0.9.52; the temporary inert entry of P05d is gone; `drift check` is run before publication.

## Personal data and security

The rules read what the owner said to an agent, only to decide whether it is a saying. They return text; they write nothing and open nothing. No fixture holds a real conversation: the test lines are written in the tests.

## Manual inspection

No screen changes. The check is the real run of the Python tests that read what was said through the host (`test_chats_only_what_was_said`, `test_chats_pagination_and_resume`, `test_follow_held`, `test_continue_records`).

## Risks, said to the owner

- The mixed tests (a rule and a title in one test) are cut in two: the report counts the before and after, and no assert is dropped, only moved to the side that owns it.
- `Sayings` is `pub(crate)` in the host and becomes `pub` in the component, with the same fields private; its `dropped` stays readable.
- The release size may move again without a cause that the plan can name, as in P05c and P05d; the report says so if it does.
