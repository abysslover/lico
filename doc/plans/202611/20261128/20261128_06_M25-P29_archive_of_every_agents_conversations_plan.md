# M25-P29 Plan: Lico Keeps Its Own Copy Of Every Agent's Conversations, Made By A Steady Background Process, So That What An Agent Deletes By Its Own Policy Is Not Lost

- Status: done (2026-11-28, closed after the real first pass and the second pass below; the earlier in_progress note:  the owner's words below; the branch prefix `phase/M25-P29-` approved by the owner's yes, "셋 다 허가 (Recommended)", 2026-11-28; the place of the archive chosen by the owner the same day: a folder named `lico_archive` on the data disk; the owner also said yes to a stop-gap, `cleanupPeriodDays` of Claude Code raised to 3650 in the two settings files, done 2026-11-28 with a backup beside each)
- Version: 1.1.0 (this document's own version; the product is `0.9.1`, this phase changes no product version)
- Branch: `phase/M25-P29-conversation-archive` from the tip of M25-P26 (local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P22](../20261127/20261127_11_M25-P22_record_in_postgresql_plan.md) decision 4 (a read-only one-time copy of what exists only in the programs' own files, before any deletion, with the owner's yes: this is that yes, and more: not once but always); [M25-P19](../20261127/20261127_07_M25-P19_continue_in_another_agent_plan.md) step 0 (Lico's own record of a session it drives is already whole).

## The owner's words (2026-11-28)

"만약 사라질 때를 대비해서 내가 읽지 않더라도 일관된 프로세스로 lico 전용 db로 이전 대화 데이터를 모두 이전하여 각 agent에서 데이터를 본인들 정책대로 사용자에게 묻지 않고 제거하는 것에 대비해서 저장하는 로직 작성.. 현재 이전에 작업했던 대화가 없어서 다시 작업해야 하는 문제 있음.." and, asked where, the data disk, in a folder named `lico_archive` (the full path is in the host's setting on the machine, not in this repository).

In words: whether or not the owner ever reads a conversation, one steady process moves every earlier conversation of every agent into a store that belongs to Lico, so that when an agent removes its own data by its own policy without asking, the conversation is still there. Today earlier work is missing and has to be done again.

## What is true today (measured 2026-11-28, counts and dates only, no text read)

| Agent | Where its program keeps conversations | Files | Size | Oldest (by last write) | What was found |
|---|---|---|---|---|---|
| Claude Code | `~/.claude/projects/<project>/<id>.jsonl` (+ sub-agent and tool-result files below it) | 2,258 transcripts, 3,018 other files | 33.5 GB + 0.1 GB | 2026-08-14 | 464 transcripts are older than 30 days; there are **no transcripts at all between 2026-09-04 and 2026-10-11**; `cleanupPeriodDays` was not set, so the program's own default of 30 days deletes by itself, without asking. The same folder is also reached through each Orca profile's home (the same files, counted once) |
| Codex | `~/.codex/sessions/<y>/<m>/<d>/rollout-*.jsonl`, `history.jsonl` | 62 | 0.9 GB | 2026-11-04 | its own input history (`history.jsonl`, 12,916 entries) goes back to **2026-08-31**, but no session file is older than 2026-11-04: the first two months of conversations are gone |
| agy | `~/.gemini/antigravity-cli/conversations/<id>.db` (SQLite; a `-wal` file stands beside a live one), `history.jsonl`, `brain/<id>/` | 1,967 | 44 GB | 2026-10-14 | the folder is the program's; a conversation of 100 MB is one file |

- The home disk has 151 GB free and is 83 % full; the three stores are about 78 GB. The data disk has 6.7 TB free. So the archive goes to the data disk (the owner's answer).
- The offline build of Lico has **no SQLite writer and no PostgreSQL client** (P22). A database of rows is therefore not the first thing to build; see the design.
- A big copy fills the page cache of the host; on 2026-10-10 that led to the whole session being killed by `systemd-oomd`. The archive must bound its own cache and speed.

## Design

**Two layers, the safe one first.**

1. **The archive of files (this phase).** A byte-exact copy of the programs' own files into a folder Lico owns. A copy loses nothing and needs no knowledge of a format: a program that changes its format tomorrow cannot make the copy unreadable, and nothing has to be refused by name. Whatever a program deletes later, the copy stays.
2. **Rows (P22, later).** Per-agent tables read **from the archive**, never instead of it. A database that holds the only copy is the one that can lose it.

**What is archived (read-only on the sources, nothing is ever written to them):**

| Agent | Files taken |
|---|---|
| Claude | every regular file under `projects/` of each Claude home found (the user's home and each Orca profile home; the same file reached twice is taken once, by device and inode), and `history.jsonl` |
| Codex | every regular file under `sessions/` and `archived_sessions/`, and `history.jsonl` |
| agy | every `conversations/<id>.db` with its `-wal` when one stands beside it, and `history.jsonl`; `brain/` (the program's own scratch of a conversation) is **not** taken in this phase |

**Where, and how it lies:** `<archive folder>/<agent>/<the path below the program's folder>`, so a person can open the copy with the program's own tools. The folder is made 0700 and every file 0600; it is never inside a repository. The folder comes from a setting (`lico archive --set-dir PATH`, kept in Lico's own config file), never from the source code, so no path of the owner's machine is in the repository.

**The rules that make it safe:**

- **Never delete from the archive.** There is no pruning in this phase. A source that has disappeared stays in the archive and the manifest says when it was last seen.
- **Never write to a source, never follow a link** out of the folders named above (a link is skipped and counted); files are opened `O_NOFOLLOW`, regular files only.
- **A file that changes.** A file is skipped while it was written in the last 60 seconds (a live conversation is taken in the pass after it pauses, so a half-written line or page is not taken), then: new file, copied; same size and time as the manifest says, skipped; grown and its first and last 64 KiB of the archived part match the archive's, only the new bytes are appended (an append-only transcript costs what it grew by); anything else is copied whole to a temporary file and put in place by a rename, and when the new file is **smaller** than the archived one (a purge or a rewrite) the old copy is kept beside it as `<name>.prev-<time>`, so no byte that was archived is ever lost.
- **An agy conversation with a `-wal`** is copied as a pair (database first, then its `-wal`) and checked: if either changed while it was copied, the pass drops that conversation for now and takes it in the next pass. A reader of the copy then sees what the program would see.
- **A pass that crashes** leaves a temporary file at most (named `*.part`, removed at the start of the next pass); the archive's files are complete or absent. The manifest line is written after the file is complete and flushed, so a line never promises a file that is not there.
- **The disk is never filled.** Before each copy the free space of the archive's disk after the copy must stay above a floor (default 20 GiB); under it the pass stops, says so in one line, and keeps the exit code 0 for the part done.
- **Quiet.** One 1 MiB buffer, an average speed limit (default 48 MiB/s, a setting), one file at a time, `fsync` at the end of a file, and the program asks the kernel to drop the pages it has just read and written (`posix_fadvise`), so the cache does not grow with the size of the archive. When the host starts a pass it does so inside a systemd user scope with a memory limit when `systemd-run` is there (the way `pri-io` does), and without it when it is not.
- **Private.** Conversations hold the owner's work and may hold anything the owner pasted: the folder is owner-only, nothing is sent anywhere, there is no telemetry, no sample is read or printed by the program (it never opens a file's content except to copy it), and the rule that patient-identifying information is kept out of repositories is not touched because the archive lives outside every repository.

**The manifest** `<archive folder>/manifest.jsonl`, append-only, one JSON object per event: `agent`, `path` (below the agent's folder), `size`, `mtime_ns`, `sha256` of the archived bytes, `event` (`copied`, `appended`, `replaced`, `kept_prev`, `gone`), `at` (seconds), `source_dev`, `source_ino`. The state of a path is its last line. A truncated last line (a crash) is ignored and the file is re-checked, never trusted.

**The steady process:** `lico archive` (a mode of the one executable, as `lico session` is): `--once` (the default, one pass), `--every SECONDS` (a loop), `--dry-run` (lists what a pass would take: counts and bytes per agent, nothing is copied), `--status` (what the manifest knows: files and bytes per agent, the oldest and newest, the last pass), `--set-dir PATH`, `--rate`, `--min-free`. The host starts one pass at its start and then every 30 minutes on a low-priority thread when an archive folder is set, and says nothing in the window when it works (the owner's line: almost no text); a pass that fails writes one line to the host's own log. A systemd user timer is the alternative when the host is not running; its unit text is in the guide.

## Steps

1. [x] **Measure the sources again from the program, not from this plan** (counts per agent for the first pass, the free space, the longest conversation) and write them in the guide's first-run section. Done with `lico archive --dry-run` before the first pass: agy 1,977 files (41.0 GiB), Claude 5,279 (31.3 GiB), Codex 2,431 (18.0 GiB), Lico's own record 85 (76.5 KiB); 3 links left out; the data disk had 6.6 TB free.
2. [x] `conv_archive/sha256.rs` (streaming SHA-256, checked against the published test vectors) and `conv_archive/manifest.rs` (the append-only file, the last line of a path, a torn last line).
3. [x] `conv_archive/sources.rs` (the discovery table above, links and special files skipped and counted, the Orca profile homes, the same inode once) with a fixture tree that holds every kind of file named above.
4. [x] `conv_archive/copy.rs` and `conv_archive/pass.rs` (the rules: skip while recent, new, same, appended with the 64 KiB fingerprints, replaced, kept as `.prev`, the agy pair, the temporary file, the free-space floor, the speed limit, `posix_fadvise`).
5. [x] `conv_archive/mod.rs` and the command `lico archive` (`--once`, `--every`, `--dry-run`, `--status`, `--set-dir`, `--rate`, `--min-free`), the config file, the usage text.
6. [x] The host's schedule (one pass at start, then every 30 minutes, one at a time, never two passes at once: a lock file in the archive folder) and the scope with a memory limit.
7. [x] **A real first pass on the owner's machine** in the background with `pri-io` (a dry run first, then the pass, watching the memory pressure and the free space), then the numbers in the report: files, bytes, how long, how much the page cache grew.
8. [x] Mutation checks (each rule above: delete a rule, a test must go red), the guide, the CHANGELOG, the changed-files suite, the commit (the prefix is approved), `~/bin/lico` rebuilt.

## Personal data and security (S1-S12 as they apply)

- The archive holds conversation content: owner-only folder and files, no network, no logs of content, no content in any message or manifest line (the manifest holds names, sizes, times and a hash, never text; a file name may hold a project folder's name, which is already on the owner's disk).
- A hostile or odd source: a link, a device, a pipe, a path with `..`, a name with a newline, a file that grows without end, a folder with a million entries: each is skipped or bounded and counted (a limit on entries per pass, on depth, on one file's size is stated in the guide), never followed and never able to write outside the archive.
- The archive's own folder is never a source (it may sit under a source's parent on another disk layout): it is excluded by device and inode.

## Manual inspection

Open the archive folder next to the program's own folder and check a conversation of each agent: Claude's file opens with `claude --resume` pointed at a copy of the home, Codex's `rollout` opens in its own reader, an agy conversation opens with SQLite (`PRAGMA integrity_check`) and has the same number of steps as the original. Then delete **a copy of a copy** (never an original) in a scratch home and show that the next pass does not lose the archived file.

## Not in this phase

- Rows in a database, per-agent tables, PostgreSQL (P22; it reads from this archive).
- `brain/` of agy, other programs' stores, remote (ssh) accounts' conversations.
- Compression of the archive (a later step once the size is known; the first copy is plain so that it can be checked against the original byte by byte).
- Pruning, a retention policy, an off-machine backup (the owner's choice).
- Seeing the archive in the window (a card of a conversation that exists only in the archive): later, after the archive exists.

## Closed (2026-11-28)

What was built: the command `lico archive` (`--once`, `--every`, `--dry-run`, `--status`, `--set-dir`, `--rate`, `--min-free`, `--quiet`), the layer of byte-exact copies with an append-only `manifest.jsonl`, and the schedule in the host (one pass 60 s after the host starts and then every 30 minutes, one at a time, in a memory-capped user scope when the system can make one, at the lowest CPU and disk priority). A conversation that an agent removes is never removed from the archive; a source is never written to.

Measured on the owner's machine (counts and sizes only, no text read):

| | First pass (2026-11-28 10:42) | Second pass (a few minutes later) |
|---|---|---|
| Files the pass decided to copy | 9,769 (agy 1,975, Claude 5,278, Codex 2,431, Lico 85), of which 9 changed while they were copied and were dropped for the next pass | 7 changed or new files, of which 1 changed meanwhile; 9,746 found unchanged |
| Bytes | about 89.7 GiB (agy 40.6, Claude 31.1, Codex 18.0) | 606.7 MiB |
| Time | 1,914 s (31 min 54 s), 48 MiB/s on average (the limit is 48) | under a minute |
| Left for the next pass | 3 files written within the last minute (live sessions of the owner) | 34 written within the last minute |
| Failed | 0 | 0 |
| **Held in the archive afterwards** | **9,766 files, 89.9 GiB** (agy 1,973 / 40.8 GiB, Claude 5,277 / 31.1 GiB, Codex 2,431 / 18.0 GiB, Lico 85 / 76.5 KiB), counted from the manifest | |

- A finding of this run, fixed in this phase: the report counted the work at the moment it was decided on, so the 9 files that changed while they were copied (and the bytes of their groups) were shown as "copied". A group that is not put in place is now taken back from the counts (`Tally::take_back`); the test of the agy pair pins it and the mutation that removes the take-back is caught.
- Memory: the page cache stayed between 8.6 and 10.1 GiB for the whole copy (no growth), `MemAvailable` never under 18 GiB, and the memory pressure (`avg10`) was 0.00 to 0.54 % in 15 of 16 samples; **one sample, at 12 minutes, read 7.54 %**, and the next one (two minutes later) 0.06 %. It cannot be told from here whether that one reading came from the copy or from the other sessions on the machine.
- Check of the copies: 40 files picked at random (each under 30 MB, from the three programs) were compared byte by byte with their sources: 0 differ.
- Tests: 27 unit tests, 11 command-line tests (through the real executable), 29 mutations of the rules and 4 of the permissions, each caught.
- Settings changed outside the repository with the owner's yes: Claude Code `cleanupPeriodDays` raised to 3650 in the two settings files (backups beside them); the archive folder is set in `~/.config/lico/archive.json`.
- Left for later, as the plan said: rows and PostgreSQL (P22), compression, retention, an off-machine copy.
