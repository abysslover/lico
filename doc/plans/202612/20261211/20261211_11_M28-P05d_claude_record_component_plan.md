# M28-P05d Plan: The Reader Of Claude's Record Becomes A Component (`lico-claude-record`)

- Status: in_progress (the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.0
- Branch: `phase/M28-P05d-claude-record-component`, on `phase/M28-P05c-agy-store-component` (`6f9a2e9`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05c (`lico-agy-store 0.0.1`, `lico-util 0.0.2`)
- Version of the program: raised by one patch (0.9.51) in the last step; the component starts at `lico-claude-record 0.0.1`; `lico-util` goes to 0.0.3 (two constants added)

## What this phase is for

The three programs each have their own reader in the host, and each is a part that does one thing: `provider_record` reads the whole conversation of a Claude Code session from the program's own record, `records/codex.rs` reads Codex's rollouts, `lico-agy-store` (P05c) reads agy's SQLite store. This phase makes the first of them a component, the way P05c did for agy.

`provider_record` (473 lines, tests 691) reaches the rest of the host at one place only: `home_of(shared, account)`, which asks the accounts of the host where the home of an account is. That is a question about the host, not about the record, so it stays in the host (a small module `claude_home`) and the record reader goes whole. The second edge is of another kind: twelve host modules take the two `open` flags (`O_NOFOLLOW`, `O_NONBLOCK`) from `provider_record`, which makes a reader of Claude's record a dependency of `ssh`, `fsview`, `clipboard`, `pasted`, `inbox_read`, `conv_archive` and others that have nothing to do with it. The flags go down to `lico-util`, where all of them can take them.

## SEEN IN CODE (2026-12-11)

- `provider_record/mod.rs` (473 lines) names `crate::` once, in `home_of` (`crate::core::Shared`); the rest is `std`, `serde_json`, `lico_text::{leads::agent_text, lines}`, `lico_util::{shape::valid_provider_session, size::size_text}`.
- Public names: `READ_VERSIONS`, `versions_text`, `MAX_LINE`, `MAX_RECORD`, `MAX_PROJECTS`, `Fault` (+ `code`), `locate`, `Line`, `next_line`, `next_line_at`, `render`, `read`, and the crate-private `O_NOFOLLOW`, `O_NONBLOCK`.
- Users outside it: `transfer` (`read`, `Fault::code`, `home_of`), `records/{claude,codex,window,mod}` (`locate`, `next_line_at`, `Fault`, `Line`, the two flags), `chats/{seed,follow,mod}` (`home_of`, `locate`, the flags), `native` (`home_of`), the gui (`versions_text`), and twelve modules that take only the flags (`fsview`, `clipboard/{open,settings}`, `pasted`, `folders`, `ssh`, `inbox_read`, `conv_archive/pass`, `records/mod`, `chats/mod`).
- The tests (691 lines, 40 tests): lines 1-523 test the reader alone (render, the cut strings, the head, the versions, `next_line`, finding the file); lines 524-691 run "the whole way through the host's transfer" (`hand_over`, `send`, a `World` of sessions, the home of an account). Two fixtures of the real program (`tests/fixtures/claude_record/`, 66 KB, with a README) are read by `include_str!` and by `tests/test_conversation.py`.
- Five more places keep a private copy of `O_NOFOLLOW` of their own (`stamps`, `browser/{installer,engine}`, `pages`, `chats/agy`; `components/search/bot_find.rs` says why it does not take it): they are not touched here, so that this stays a move; the report names them as a tidy for later.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Read the whole conversation of a Claude Code session from the program's own record and turn it into the text a receiver reads: find the one file of an id under a home (no link followed, more than one file refused), read it line by line with a bound, and say by name and count what was left out. It owns no account, no session and no policy; it never writes. |
| Public API (names SEEN) | `lico_claude_record::{READ_VERSIONS, versions_text, MAX_LINE, MAX_RECORD, MAX_PROJECTS, Fault, locate, Line, next_line, next_line_at, render, read}`; `home_of`, `host_home` and `absolute` stay in the host (`claude_home`); the flags go to `lico_util::flags`. |
| Invariants and errors | A record of a version not in `READ_VERSIONS` is refused whole (`Fault::Format`); an id that is not a plain name opens nothing; two files of one id are `Ambiguous`, never chosen between; no link is followed below the home; a line over `MAX_LINE` is read past and counted; every word of the conversation is cleaned as an agent's text and indented, so nothing in it can pass for a line of the host; a text over the limit is `TooLarge` whole. |
| Dependencies | `lico-text`, `lico-util`, `serde_json`. Nothing of the host. |
| Versioning | A new version of the program that Lico reads is a new component version (`READ_VERSIONS`); a change of what is kept, cut or said in the head is a new version. The host and the window pin `=0.0.1`. |
| Contract tests | one for each of: the version list and its words, the text of a record (who said what and when, a result whole, an image by its size), what is left out said in the head, the refusal of a version, finding the file by id, the refusal of two files and of a plain-name rule, no link, the line reader with its offset, the limit. |
| Pattern | A move. The one edge (`home_of`) is cut by leaving the question where its answer is (the host's accounts); the flags are cut by moving them down, not by copying. |

`lico-util 0.0.3`: `flags::{O_NOFOLLOW, O_NONBLOCK}` (the value of `O_NOFOLLOW` is different on the two architectures the program is built for; any other is a compile error, as before). The contract test opens a link and a pipe with them.

## Steps

1. [ ] S1 `lico-util 0.0.3`: `flags` (the two constants, the architecture check, the contract test that a link is not followed and a pipe with no writer is not waited for); the 12 modules that took the flags from `provider_record` take them from `lico_util::flags`.
2. [ ] S2 `claude_home` (host): `home_of`, `host_home`, `absolute` and the unit test of `host_home`; the callers (`native`, `transfer`, `chats/seed`, `chats/follow`) name it.
3. [ ] S3 `components/claude-record/` (manifest, `SPEC.md`, the module moved with `git mv`, the two fixtures and their README moved to `components/claude-record/fixtures/`, a `testing` feature that hands the builders of a record line and the fixtures to the host tests, `tests/contract.rs`); the 523 lines of the reader's own tests go with it, the 168 lines that run through the host's transfer become `transfer/conversation_tests.rs` of the host; `tests/test_conversation.py`, the testmap and `tests/test_selection.py` name the new place.
4. [ ] S4 The host and the window: callers by prefix (`crate::provider_record::` to `lico_claude_record::`), `lib.rs` loses `pub mod provider_record`, the window names `lico_claude_record::versions_text`, `spec/host-gui.md` follows.
5. [ ] S5 Receipts (`lico-util`, `lico-claude-record` and every dependent of `lico-util`), `check`, `graph`, `verify`; measure.
6. [ ] S6 Patch 0.9.51, CHANGELOG with the measure, the report, the milestone row; the temporary `[[inert]]` entry of P05c (`tests/fixtures/agy_store/*`) is removed in this phase's commit, and the old `tests/fixtures/claude_record/*` is declared before it is removed.

## Acceptance

The component builds and tests alone; every moved test is still there (counts before and after in the report); the host tests are green; the cold host test build is not larger than the 1,259 MiB of P05c (sampling resolution is 1 MiB); the release program links at 0.9.51; the temporary inert entry of P05c is gone; `drift check` is run before publication.

## Personal data and security

The record of a conversation holds what the owner said to an agent: the reader only reads. The fixtures are two scrubbed records (their README says what was changed); no secret, no network. The rules that keep the read safe (no link followed, one file, a plain-name id, a bound on every line and on the record) are contract tests of the component, so a change of them is a red test by name.

## Manual inspection

No screen changes. The check is the real run of the Python tests that read a Claude conversation through the host (`test_conversation`, `test_follow_held`, `test_continue_records`).

## Risks, said to the owner

- Twelve modules change one `use` line: mechanical, compiler-checked.
- The host tests of the transfer move to a file of the transfer: if one is lost the count says so (40 tests before; the same number after, split between the two places).
- The fixtures move: `test_conversation.py` and the generator-free fixtures change a path; a missed place is a test that names it.
