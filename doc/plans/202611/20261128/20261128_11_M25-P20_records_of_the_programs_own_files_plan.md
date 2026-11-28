# M25-P20 Plan - The Past Conversations That Began Outside Lico: A Survey Of What Is On This Machine, And One Adapter For Each Program

- Status: in progress (2026-11-28); the owner's order of 2026-11-27 ("sample the past data that is on this machine, per agent, find out whether it is readable, and put one adapter per agent") and of 2026-11-28 ("P20 아래 남은 것은 넘기지 않고 완성 해서 P28을 할 수 있도록 하고"); the branch prefix `phase/M25-P20-` was taken from the owner's "진행"
- Version: 1.0.0 (this document's own version; the product raises its patch by one in this phase's last step, `0.9.16` to `0.9.17`, the owner's rule of 2026-11-28)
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
| Codex | 62 `.jsonl` of 905 MiB (2026-11-04 on) and **2,365 `.jsonl.zst`** of 17,571 MiB (2026-08-31 to 2026-11-03); `archived_sessions` is empty | `0.151.0` to `0.172.0`, 33 strings, two of them pre-release builds; 9 files hold two | plain: **readable as it is**; compressed: **readable with a decoder** (25 of 25 sampled decode with the system `zstd`, 0 unreadable lines in 1,755) |
| agy | 1,969 conversation stores `conversations/<id>.db` (SQLite, 44.2 GB) and 31,334 `brain/<id>/.system_generated/logs/NNNNNNNN.jsonl` | no version string anywhere; the stores say `user_version` 1, `step_format` 0, trajectory type 4 source 17 (25 of 25 sampled) | the store: **readable with a decoder** (the reader of P26 reads it: the words of the person are step type 14 and of the program 15, protobuf in `step_payload`); the logs are **not a source** (no version; about 3 percent of the lines are cut by the program itself at 102,400 bytes or are not JSON) |

## Decisions (the lead's defaults; the owner may change any)

- **D1 One adapter for each program, one common answer.** `records::read(provider, home, id, cap)` gives the conversation as neutral sayings (who, when, what) plus the program's title, the folder and the version, or a refusal with a code. Nothing outside the sayings is returned: no tool output, no thinking, no image, no system text (the same rule as the Chats list and the seeding of a tab).
- **D2 Pinned to what was measured, refusing the rest by name.** Each adapter holds the list of version strings it was measured on (Claude 24, Codex 33, from the survey), and a record of any other version is **refused whole** with `unknown_record_version` and the program and the version in the words, never guessed. The same for a store of agy whose `user_version`, step format or tables are not the measured ones. A conversation whose file holds two versions needs both known.
- **D3 One place decides what a saying is.** The adapters reuse the parsers of the Chats list (`claude_msg_text`, `codex_msg_text`, the wake-up and command filters), made `pub(crate)`, so that the list, the opening of a tab, the follower and the continuation agree on what was said.
- **D4 The file written is P19's.** The sayings become the lines of the session record (`>> ` for the person, plain lines for the program) and the times of the lines, and go through `continuation::build` unchanged: the header, the code, the bound (the newest part, 8 MiB), the cleaning and the defusing. The host's verdict `Continued`/`Not read` is the same.
- **D5 The source is a conversation, not a session.** `session.continue` takes `conversation` (`{program, id, account?}`) **or** `session`, never both. The new session takes the conversation's folder (from the record) and its title as the name; nothing is recorded for the old one.
- **D6 Read-only, bounded, no follow.** Every file is opened once with `O_NOFOLLOW`, only below the homes the host knows (the account's, the default one and the archive roots of P29 are not read here), at most 1 GiB a record, a line over 4 MiB is read past and counted (`provider_record::MAX_LINE`), at most 2 conversations are read at a time (`READERS`).
- **D7 The compressed Codex records wait for the owner's card** (OD-177): an own decoder, the crate, the system program or none. Everything else goes on without it; the plain and the agy adapters do not depend on it.
- **D8 The measure is a command, not a test.** `lico records check [program] [--versions]` reads every conversation of this machine through the adapters and prints **counts only**: for each program and version, how many were read, refused by name, or failed. It is the proof that the lists above are the measured ones and the way to extend them (an unknown version is listed with its count). The unit tests use small synthetic records of the measured layouts (the oldest, a middle and the newest version of each program), never the owner's real files.

## Steps

**P20a - the survey** (step 1)
1. [x] (2026-11-28) `src/lico_measure/record_survey.py` (structure only, read-only, streams a `.zst` through the system `zstd` for the measure only), its run on this machine, the version count of every file, `doc/provider_records_survey.md` (the figures, no path, no text).
2. [x] (2026-11-28) The decision on the compressed records is the dashboard card OD-177 (not in this plan).

**P20b - the adapters** (host, `src/host/hostd/src/records/`)
3. [ ] `records/mod.rs`: `Said`, `Found`, `Refusal` (`unknown_record_version`, `record_not_found`, `record_ambiguous`, `record_unreadable`, `record_too_large`), the version tables, `read`, `to_lines` (sayings to the lines and the times of P19's builder); tests for the refusals and the conversion.
4. [ ] `records/claude.rs`: the whole record bounded, the version of every message record gated, title and folder from the record; tests with synthetic records of `2.1.231`, `2.1.296` and `2.1.332`, an unknown version, a file of two versions, a record with no version at all, a line over the bound, a symbolic link, two files of one id.
5. [ ] `records/codex.rs`: the plain record (`session_meta` gates the version; messages as the Chats list reads them, the events only when the record has no message of its own); the compressed one through the decoder of OD-177.
6. [ ] `records/agy.rs`: the store through `agy_store` (the pages read from the end to the bound), its layout gated (`user_version`, `step_format`, tables); the folder from `history.jsonl` when it names the conversation.
7. [ ] `lico records check` (`records/check.rs` and the subcommand) and its run on this machine, the figures in the survey note.

**P20c - the continuation from a conversation**
8. [ ] `session.continue` with `conversation` (`ipc/continued.rs`, `v1.py`, the protocol note `0.1.24`), the refusals by name over the socket, the HTTP door and the command line (`lico session continue --conversation <program>:<id> <program>`), `tests/test_continue_records.py` with a private home that holds records of the three programs and the doubles of P19.
9. [ ] The window: the card of Chats that is not open in Lico offers **Continue in...** and opens the picture screen of P19 with the conversation (`continue_ui.rs`, `chatmenu.rs`); the strip words are P19's; a refusal by name is said in plain words on the bottom line; window test.

**P20d - closing**
10. [ ] Mutation checks on the adapters (the version gate, the bound, the cleaning, the choice of message or event, the folder) and on the new window part.
11. [ ] The manual (`doc/manual_end_to_end.md`), the changelog, the product `0.9.17` in its places, the changed-files suite with its receipts, the report in this plan, the local commit.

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

## Not decided here (the owner's)

- OD-177 (the compressed Codex records). The answer picks the part of step 5 that reads them.
- A new version of a program (Claude moved through 24 versions in about 3 months, Codex through 33) is **refused by name until it is measured** (D2, the owner's rule). `lico records check --versions` lists the strings that are not in the table and how many conversations carry them; adding one is a line in the table after the check has read those conversations. The older reader of the whole hand-over (`provider_record`, `READ_VERSIONS` = `2.1.310`, `2.1.311`) is **not** touched by this phase; widening it needs its own check of the layout of the tool calls it shows.
- Gate G3: a real conversation of each program continued in a real program, with real accounts: the owner's.
