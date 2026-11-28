# M25-P20 Plan - The Past Conversations That Began Outside Lico: A Survey Of What Is On This Machine, And One Adapter For Each Program

- Status: built and tested, local, not pushed (2026-11-28); open: the owner's hands-on check G3 and the card OD-177; the owner's order of 2026-11-27 ("sample the past data that is on this machine, per agent, find out whether it is readable, and put one adapter per agent") and of 2026-11-28 ("P20 아래 남은 것은 넘기지 않고 완성 해서 P28을 할 수 있도록 하고"); the branch prefix `phase/M25-P20-` was taken from the owner's "진행"
- Version: 1.2.0 (this document's own version; the product raises its patch by one in this phase's last step, `0.9.16` to `0.9.17`, the owner's rule of 2026-11-28)
- Branch: `phase/M25-P20-records-of-the-programs-own-files` from `36dd15c` (the tip of M25-P19; nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P19](../20261127/20261127_07_M25-P19_continue_in_another_agent_plan.md) (a session's conversation goes on in another program from Lico's own record of it). P19 cannot start from a conversation that only the program kept in its own files; this phase can. [M25-P28](20261128_05_M25-P28_pinned_bot_plan.md) (a pinned Bot reads the working session's conversation) stands on it.

## What the owner will be able to do

1. On a card of **Chats** whose conversation began outside Lico (Lico has no record of it: no session is open on it), choose **Continue in...** and a program. Today that card says the session has nothing recorded yet. It will open a **new** session of the chosen program in the conversation's folder, with a file of what was said, exactly as P19 does for a session of Lico.
2. The same from the protocol and the command line: `session.continue` with a conversation (program and number) in place of a session.
3. See, by one command and counts only, whether every past conversation of this machine is read, or refused by name: `lico records check`.

## The survey (step 1, done 2026-11-28): what is on this machine

Taken by `python -m lico_measure.record_survey` (read-only; **structure only**: the names of the keys, the JSON types of their values, the short enum-like values of a few discriminating keys, the version strings and the counts; no message text, no path of a person, no name of a project is kept; the output stays in `private/`, the figures are in [the survey note](../../../provider_records_survey.md)). A sample of 60 files for each kind, the head and the tail of each, and a count of every file's version strings (head and tail; for a compressed Codex file the head).

| Program | What is there | Versions measured | Verdict |
|---|---|---|---|
| Claude | 2,258 `.jsonl` records of 31,970 MiB below `projects/` (one JSON object a line); 10 hold no message | `2.1.231` to `2.1.332`, 24 strings; 15 files hold two | **readable as it is**; 0 unreadable lines in 6,611 sampled |
| Codex | 62 `.jsonl` of 905 MiB (2026-11-04 on) and **2,365 `.jsonl.zst`** of 17,571 MiB (2026-08-31 to 2026-11-03); `archived_sessions` is empty | `0.151.0` to `0.172.0`, 28 distinct strings (9 plain and 24 compressed, 5 in both), two of them pre-release builds; 9 files hold two | plain: **readable as it is**; compressed: **readable with a decoder** (25 of 25 sampled decode with the system `zstd`, 0 unreadable lines in 1,755) |
| agy | 1,969 conversation stores `conversations/<id>.db` (SQLite, 44.2 GB = 41.1 GiB) and 31,334 `brain/<id>/.system_generated/logs/NNNNNNNN.jsonl` | no version string anywhere; the stores say `user_version` 1, `step_format` 0, trajectory type 4 source 17 (25 of 25 sampled) | the store: **readable with a decoder** (the reader of P26 reads it: the words of the person are step type 14 and of the program 15, protobuf in `step_payload`); the logs are **not a source** (no version; about 3 percent of the lines are cut by the program itself at 102,400 bytes or are not JSON) |

## Decisions (the lead's defaults; the owner may change any)

- **D1 One adapter for each program, one common answer.** `records::read(provider, home, id, cap)` gives the conversation as neutral sayings (who, when, what) plus the program's title, the folder and the version, or a refusal with a code. Nothing outside the sayings is returned: no tool output, no thinking, no image, no system text (the same rule as the Chats list and the seeding of a tab).
- **D2 Pinned to what was measured, refusing the rest by name.** Each adapter holds the list of version strings it was measured on (Claude 24, Codex 28 distinct, from the survey), and a record of any other version is **refused whole** with `unknown_record_version` and the program and the version in the words (in the host's log; the reply carries the code), never guessed. Claude: every `user` and `assistant` line names a measured version; Codex: every `session_meta` does, and a record with none is refused; agy has no version, so its layout is the version: `user_version` of the header and the text of the table of steps must be the measured ones, and a saying of another `step_format` is refused by the reader itself (this refusal also holds in the live Chats reader, which is a change of its behaviour). A conversation whose file holds two versions needs both known. The gate checks the tables it reads, not every table of the store.
- **D3 One place decides what a saying is.** The adapters reuse the parsers of the Chats list (`claude_msg_text`, `codex_msg_text`, the wake-up and command filters), made `pub(crate)`, so that the list, the opening of a tab, the follower and the continuation agree on what was said.
- **D4 The file written is P19's.** The sayings become the lines of the session record (`>> ` for the person, plain lines for the program) and the times of the lines, and go through `continuation::build` unchanged: the header, the code, the bound (the newest part, 8 MiB), the cleaning and the defusing. The host's verdict `Continued`/`Not read` is the same.
- **D5 The source is a conversation, not a session.** `session.continue` takes `conversation` (`{program, id, account?}`) **or** `session`, never both. The new session takes the conversation's folder (the request's, else the record's when that folder is still there) and its title as the name (the request's, else `customTitle`/`aiTitle`, else the first question); nothing is recorded for the old one and it cannot be sent again.
- **D6 Read-only, bounded, no follow.** Every file is opened once with `O_NOFOLLOW`, only below the homes the host knows (the account's, the default one and the archive roots of P29 are not read here), at most 2 GiB a record (the longest measured is 1.07 GiB), a line over `provider_record::MAX_LINE` is read past and counted, at most 2 conversations are read at a time (`READERS`).
- **D7 The compressed Codex records wait for the owner's card** (OD-177): an own decoder, the crate, the system program or none. Everything else goes on without it; the plain and the agy adapters do not depend on it.
- **D8 The measure is a command, not a test.** `lico records check [program] [--versions]` reads every conversation of this machine through the adapters and prints **counts only**: for each program and version, how many were read, refused by name, or failed. It is the proof that the lists above are the measured ones and the way to extend them (an unknown version is listed with its count). The unit tests use small synthetic records of the measured layouts (the oldest, a middle and the newest version of each program), never the owner's real files.

## Steps

**P20a - the survey** (step 1)
1. [x] (2026-11-28) `src/lico_measure/record_survey.py` (structure only, read-only, streams a `.zst` through the system `zstd` for the measure only), its run on this machine, the version count of every file, `doc/provider_records_survey.md` (the figures, no path, no text).
2. [x] (2026-11-28) The decision on the compressed records is the dashboard card OD-177 (not in this plan).

**P20b - the adapters** (host, `src/host/hostd/src/records/`)
3. [x] (2026-11-28) `records/mod.rs` and `versions.rs`: `Said`, `Found`, `Refusal` (the codes `unknown_record_version`, `record_not_found`, `record_ambiguous`, `record_unreadable`, `too_large`, `record_compressed`, `no_conversation_yet`, `busy`), the version tables, `read`, `to_records` (sayings to the lines and the times of P19's builder), `name_of`; tests for the refusals and the conversion.
4. [x] (2026-11-28) `records/claude.rs`: the whole record bounded, the version of every message record gated, title and folder from the record; tests with synthetic records of `2.1.231`, `2.1.296` and `2.1.332`, an unknown version, a file of two versions, a record with no version at all, a line over the bound, a symbolic link, two files of one id.
5. [x] (2026-11-28) `records/codex.rs`: the plain record (`session_meta` gates the version; messages as the Chats list reads them, the events only when the record has no message of its own); the compressed one through the decoder of OD-177.
6. [x] (2026-11-28) `records/agy.rs`: the store through `agy_store` (the pages read from the end to the bound), its layout gated (`user_version`, `step_format`, tables); the folder from `history.jsonl` when it names the conversation.
7. [x] (2026-11-28) `lico records check` (`records/check.rs` and the subcommand) and its run on this machine, the figures in the survey note.

**P20c - the continuation from a conversation**
8. [x] (2026-11-28) `session.continue` with `conversation` (`ipc/continued.rs`, `v1.py`, the protocol note `0.1.24`), the refusals by name over the socket, the HTTP door and the command line (`lico session continue --conversation <program>:<id> <program>`), `tests/test_continue_records.py` with a private home that holds records of the three programs and the doubles of P19.
9. [x] (2026-11-28) The window: the card of Chats that is not open in Lico offers **Continue in...** and opens the picture screen of P19 with the conversation (`continue_ui.rs`, `chatmenu.rs`); the strip words are P19's; a refusal by name is said in plain words on the bottom line; window test.

**P20d - closing**
10. [x] (2026-11-28) Mutation checks on the adapters (the version gate, the bound, the cleaning, the choice of message or event, the folder) and on the new window part.
11. [x] (2026-11-28) The manual (`doc/manual_end_to_end.md`), the changelog, the product `0.9.17` in its places, the changed-files suite with its receipts, the report in this plan, the local commit.

## Acceptance

| Acceptance | Checked by |
|---|---|
| A record of each program in a measured layout is read to its sayings, in order, with their times | the unit tests of each adapter on synthetic records of the oldest, a middle and the newest measured version |
| A record of an unknown version, of two versions one of which is unknown, a store of another layout, a file with a link, two files of one id and an over-long record are refused by name and nothing is guessed | the unit tests of each adapter, one for each |
| No tool output, thinking, image or system text enters a saying | the unit tests with such lines in the records |
| `session.continue` from a conversation creates a new session of the other program with the folder and the title, the file holds the sayings and the code, and the verdict is `[continued yes]` | `tests/test_continue_records.py` (doubles of the three programs, a private home) |
| The window offers the line on a card that is not open in Lico, and says why on one that cannot be read | the window test |
| The measured lists are the ones of this machine | `lico records check` on this machine: every conversation is `read`, `refused` by name or `failed`, none is silently skipped; the figures are in the survey note |
| The compressed records of Codex | the card OD-177; the check counts them as `refused` (`compressed_record`) until it is answered |

## Report (2026-11-28, the last step of the phase)

**What is built.** `records/` (the three readers, the version tables, `lico records check`), `session.continue` with `conversation` (host, the HTTP door, the command line `--conversation <program>:<id>`, protocol note `0.1.24`), the window part (**Continue in...** on a card of Chats that is not open in Lico, the refusals in plain words), the doubles of the three programs taught to take a continuation, the survey note `1.1.0`, the manual section and the changelog entry of `0.9.17`. The product is `0.9.17`. Nothing is pushed.

**On this machine** (`lico records check`, counts only, 2026-11-28): Claude 114 conversations (and 2,144 side records of sub-agents that are not conversations): read 95, nothing said 19, refused 0, failed 0; Codex 2,427: read 62, refused by name 2,365 (a compressed record: OD-177 is open), failed 0; agy 1,969: read 1,944, nothing said 25, refused 0, failed 0. No unknown version and no unknown layout turned up, so the lists were measured right.

| Acceptance | Result |
|---|---|
| A record of each program in a measured layout is read to its sayings, in order, with their times | met: 22 tests in `records/tests.rs` (synthetic records of the oldest, a middle and the newest version of Claude and Codex; the stores of `tests/fixtures/agy_store` for agy, pages of two against one page of all) |
| An unknown version, two versions one of which is unknown, a store of another layout, a link, two files of one id and a record over the bound are refused by name | met: one test for each, the refusal codes are in the protocol (`unknown_record_version`, `record_not_found`, `record_ambiguous`, `too_large`, `record_compressed`, `no_conversation_yet`, `record_unreadable`, `busy`) |
| No tool output, thinking, image or system text enters a saying | met: the tests put such lines in every record |
| `session.continue` from a conversation makes a new session with the folder and the title, the file holds the sayings and the code, the verdict is `[continued yes]` | met: `tests/test_continue_records.py`, 2 tests, 3 programs x 2 targets over the socket; 11 refusals over the socket and the HTTP door; the command line |
| The window offers the line and says why when it cannot | met in the unit tests of the window (3 tests, the strip words are P19's); **the whole window on a card is not driven by a test** (the owner's check) |
| The measured lists are the ones of this machine | met: the check above |
| The compressed records of Codex | refused as `record_compressed` until OD-177 is answered; the 2,365 are counted, not skipped |

**Tests added: 34** (32 Rust: records 22, continued 3, continue_cli 2, continue_ui 3, continuation 2; 2 Python), inside the budget of 100 for a turn. The changed-files suite with its receipts: **759 tests in 167 files, 759 passed, 249.2 s, peak 1,039 MiB** on 4 workers. The wall is **over the 180 s budget** (under the 300 s cap of the hook; P19 took 258.7 s); the limit stays, nothing was raised or bypassed. A first run was interrupted by a second heavy job that I started beside it; the numbers above are from the clean second run. The xtask guard of the cycle of the hubs went from 55 to 56 modules because `records` is named by `ipc/continued.rs` and uses `chats` and `agy_store`; the number goes down when the module split of M26 takes modules out of it.

**Mutation checks: 35 mutants** (the version gates of the three readers, the bound, the cleaning, the choice of message or event, the folder, the order of the pages, the layout gate of agy including `step_format`, the code of the continuation file, the request shape, the home of an account, the check's exit code and its link rule, the three words of the window). First run: 31 caught, 2 survived (the folder is the first one the record names; the pages of agy joined in order), 2 mutants did not build (their definitions were wrong, not the code). Two tests were added for the survivors and the four mutants were run again: **35 of 35 caught**. One more mutant (the link-skip inside `outside`) was left out on purpose: it has no effect anyone can observe.

**Deviations and things to know.**
- The branch prefix `phase/M25-P20-` was taken from the owner's order to complete P20; the prefixes of P21 and P28 are not approved.
- A change in the live reader of agy: `agy_store` now refuses a store whose `step_format` is not the measured 0 (it used to decode any). It keeps the cards of Chats from showing words that were decoded as if the format were known; a store of a new format shows as unreadable until it is measured.
- Native accounts (`native-claude`, `native-codex`) resolve to the program's own home; an account of another program is refused as `unknown_account`.
- An acceptance run (clean-clone build, `python -m lico_measure.suite acceptance`) is due before any merge; the suite names `Cargo.lock`, `Cargo.toml` and `tests/test_single_executable.py` for it.
- Gate G3 (a real conversation of each program continued in a real program with a real account) is the owner's.

## Not decided here (the owner's)

- OD-177 (the compressed Codex records). The answer picks the part of step 5 that reads them.
- A new version of a program (Claude moved through 24 versions in about 3 months, Codex through 28) is **refused by name until it is measured** (D2, the owner's rule). `lico records check --versions` lists the strings that are not in the table and how many conversations carry them; adding one is a line in the table after the check has read those conversations. The older reader of the whole hand-over (`provider_record`, `READ_VERSIONS` = `2.1.310`, `2.1.311`) is **not** touched by this phase; widening it needs its own check of the layout of the tool calls it shows.
- Gate G3: a real conversation of each program continued in a real program, with real accounts: the owner's.
