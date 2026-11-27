# M25-P22 Plan — The Record In Rows (PostgreSQL), One Table Per Agent, If It Is Needed

- Status: draft (2026-11-27), not started; the owner said "if needed", so this phase starts only with the owner's decision on the points under "Decisions for the owner"; the first part of the owner's rule (the record is whole) is already built as step 0 of [M25-P19](20261127_07_M25-P19_continue_in_another_agent_plan.md)
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P22-record-rows`, after M25-P20 (the survey gives the columns); the prefix `phase/M25-P22-` needs the owner's yes
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- The owner's words (2026-11-27): "기록은 완전히 다 남음. 현재 2048줄은 잘못됨. 이걸로는 기록 못함. 필요하면 postgresql로 row 단위 저장하여 관리.(agent 별로 따로 테이블 유지)" (the record is kept entirely; the present 2048 lines is wrong, it cannot record; if needed, keep it row by row in PostgreSQL, a separate table per agent).

## What is true today (measured 2026-11-27)

- The host's record of a session is a folder of segment files `<id>.<first seq>.seg` of records `[len][seq][bytes]` plus a sidecar book of times; before step 0 of P19 the oldest whole segments were dropped beyond `--retain` (2048 lines), so a long session had lost its beginning, and sessions on the owner's machine already show a first segment that does not begin at 0. Since step 0 the default keeps every record.
- The bytes of a record are the **provider-neutral lines the window shows**, not each program's own events. A file log with this content is whole, but it has no per-agent structure and cannot be asked questions without reading it.
- This machine has **no PostgreSQL**: no server, no `psql`, nothing listening on 5432, and no PostgreSQL client crate in the offline cargo cache of the build (`--offline --locked`). Using it means: a server installed and administered (the owner's act), a client library added to the product (a new dependency, pinned and vendored for the offline build), and a credential kept in the OS keyring (the owner's standing rule: credentials only in the keyring).
- The start of the host reads every segment of every session once (to count records and to set a torn tail aside); with a log that is never dropped this grows with the total record. It is the first cost to watch and the first thing a row store would remove.

## Design if the owner says go

- **Write-ahead, never lose a line:** the file segment is written first, as today; the row follows; a per-session marker `stored_seq` says how far the rows have caught up, so a stopped or missing database never loses a line and is caught up at the next start.
- **One table per agent:** `record_claude`, `record_codex`, `record_agy` (a Lico terminal or local session gets its own table when it is decided that it is kept in rows too). Common columns: `lico_session`, `seq`, `at`, `kind`, `text`; per-agent columns come from the survey of [M25-P20](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md) (what each program's own events really contain: ids, tool calls, usage, model), with the program's own event kept whole in a `raw` column so nothing is lost by the mapping. Primary key `(lico_session, seq)`.
- **Adapters:** one adapter per agent (P20), each pinned to the versions it was measured on and refusing an unknown version by name; the same adapters import the history that began **outside** Lico (the programs' own files) into the same tables.
- **Reading:** the window, `history`, `session.continue` and the command line read the rows when the database is there and the files when it is not; the answer is the same either way (a test pins it).
- **Rules that apply:** the personal-data rules S1-S12 of the project (the record holds conversation content: owner-only, never in the repository, never uploaded, no telemetry); the rule that patient-identifying information is kept out of repositories is not touched because the database lives outside every repository, and a backup of it is the owner's choice.

## Decisions for the owner

1. **Is a database needed now?** The file record is already whole (step 0), so P19 does not wait for it. The database is for asking questions across sessions, the per-agent structure, a host start that does not read everything, and survival of a reinstalled product. Default here: **after P20**, because the columns come from the survey.
2. **Who installs and runs PostgreSQL**, where its data lives (a folder on the data disk, local socket with peer authentication only, no network port), and whether a missing database may degrade to the file record (the default here: yes).
3. **How the product talks to it:** a client crate (pinned, vendored; a new dependency for a product that is one executable), or the system `libpq` loaded at run time (the way the window loads X11), or the `psql` program as a child process. The default here decides after the survey and a size measurement; none is chosen now.
4. **Past data that exists only in the programs' own files** (Claude deletes its own records after 30 days by default; the oldest one on this machine is of 2026-08-14): a **read-only one-time copy** of those files into a private folder outside every repository, before any deletion, with the owner's yes (it touches files Lico does not own, nothing is changed in them, `pri-io` wraps the copy).

## Steps (when the owner decides)

1. [ ] The table definitions from the survey (one per agent) and the migration script; 2. [ ] the writer (file first, rows after, `stored_seq`), with a fake database in the tests and a real one in a by-hand run; 3. [ ] the reader and the equality test (rows and files answer the same); 4. [ ] the adapters' import of the programs' own history; 5. [ ] the start of the host that no longer reads every segment; 6. [ ] the guide, the CHANGELOG, mutation checks.
