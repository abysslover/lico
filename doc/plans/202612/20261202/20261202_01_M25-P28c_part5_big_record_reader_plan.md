# M25-P28c-5 Plan: A Bot's Search Finds Words Inside Conversation Records Over 64 MiB, And The Tests Waste Less Time

- Status: in_progress (built 2026-12-02, waiting for the owner: G3, the acceptance run and the word to publish; approved by the owner's answer A to the dashboard card OD-189 of 2026-12-02 15:29, by his chat order of the same day, "이제 merge, push 등을 하고 다음 phase 수행. 대시 보드 결정은 함.", and by his second order of the same day, "다만 진행하면서 현재 테스트 코드 등에 비효율서 있는지 파악해서 개선하면서 진행.")
- Version: 1.2.0 (this document's own version; the product rises by one patch at the end of the phase: P28c-5 is 0.9.32)
- Branch: `phase/M25-P28-c5-big-record-reader` from `1c61362` (the tip of `main` after the publication of PR #18; the prefix `phase/M25-P28-` is the one the owner approved)
- Approved: OD-189 A (2026-12-02 15:29), the chat orders above
- Follows: [M25-P28c](../20261201/20261201_08_M25-P28c_librarian_plan.md) (the two indexes; its Report names the 104 records over 64 MiB that a search judges by title only) and [the specification of the indexes](../../../../spec/bot-index.md)

## The owner's words (the whole of them, kept)

- OD-189 A (2026-12-02 15:29): "Build the reader: a record over 64 MiB is read as a stream, only what was said is kept (newest first, 8 MiB of text at most), put in the index as a conversation and read in depth by a search like the others."
- Chat (2026-12-02): "이제 merge, push 등을 하고 다음 phase 수행. 대시 보드 결정은 함." and "다만 진행하면서 현재 테스트 코드 등에 비효율서 있는지 파악해서 개선하면서 진행."
- Not approved (the card): a change of any conversation record or of the archive; a read of such a record at the normal priority (the BUILD reads at the lowest one; a SEARCH reads at its own, as every search does); an index outside the owner-only state folder; a record shown to a Bot of another folder.

## How the lead reads the words (the owner may change any)

- "A record over 64 MiB is read as a stream" is the way the readers of Claude and Codex already read every record (a line at a time, the newest `cap` bytes of what was said kept in `chats::Sayings`); only the bound that refused a record before it was opened changes. The bound of a record for the index and for a deep read is raised from 64 MiB to **2 GiB** (the bound `records::MAX_RECORD` already has for Claude; a Codex record is counted decoded). A record over that stays `Long` (no text, found by title).
- "Put in the index as a conversation": a conversation whose record is over 64 MiB is in a unit with its text like any other (the newest `READ_BYTES` of what was said), with a kind of its own, `Over`, so that the plain way knows that its record is over what a search without the index opens.
- "Read in depth by a search like the others": when the index says that an `Over` conversation may hold every word, the search reads its record as a stream with the raised bound and judges it as it judges every other. The index still never answers. This costs one pass over the whole record (a record of 300 MiB is about a second of reading and parsing), so a search keeps a **budget of bytes for such reads** (the lead's default is 512 MiB of record in one call, to be set from the measure below) and says, in words, how many it could not read in this call.

## Steps

- **T - the tests wait less (no product number; its own commit before the feature)**: the owner asked to find the inefficiencies of the tests as the work goes. Measured from the ledger of the last full run (`private/suite/20261202-145442`): 823 tests, 954 s of test time in Python, 98 tests of 3 s or more hold 528 s of it, and several negative tests wait a fixed time for a cadence of the host. The Report names each change with the seconds it saved, measured on the same tests before and after; no test is weakened (a wait is shortened only by shortening the cadence it waits for, through an environment knob of the host that the tests set, as `LICO_GUARD_TYPING_QUIET_MS` already is), and no limit is raised.
- **S1 - the index holds them**: `hist_corpus.rs` (kind `Over`, letter `o`; the manifest says `lico-hist-index 2`, so that an index of 0.9.31, which holds these records as `Long` with no text, is made again once; `narrow` says which conversations are `Over`; a conversation with no text is still only `Big` and `Long`), `ipc/bots_chats.rs` (`BIG_FILE`, the build reads a record that a search refuses with the raised bound and keeps it as `Over`; a conversation over the raised bound stays `Long`; the build carries an `Over` conversation of the open unit as it carries a text one), tests for each rule.
- **S2 - the search reads them**: a way `Huge` (the index names the conversation and its record is over the bound of a search: it is read as a stream with the raised bound, inside the budget of the call), the plain way of an `Over` conversation stays `Long` (counted, as before); `bot.session` opens a record of up to the raised bound (it was 256 MiB), so that a hit in such a conversation can be read; the answer says how many were not read for the budget; `bot.find` field `history` gains the number of `Over` conversations that the index holds.
- **S3 - the real measure and the documents**: on the real archive of this machine (read-only, the build at the lowest priority in a private host, as in 0.9.31): how long the first build takes with the 104 records, the peak memory, how long a search takes that reads one such record in depth, and whether the budget holds; the specification `spec/bot-index.md` (new constants and the rules), the protocol note, `CHANGELOG.md`, the guide, `PLAN.md`, the version 0.9.32.

## Design (the lead's defaults)

- **Constants**: `SEARCH_FILE` 64 MiB stays (what a search without the index opens); `BIG_FILE` 2 GiB (the raised bound of the build, of a deep read and of `bot.session`); the budget of big reads in one call (a count of bytes of record) is set from the measure.
- **No new place for text**: the said text of a big record is in the unit of the index like any other conversation's (the owner-only state folder), nowhere else; nothing is cached beside it.
- **Cost of the first build**: the 79 Codex rollouts decode to more than 64 MiB each and the 25 Claude records hold 7.26 GiB, so the first build after the manifest changes version reads about as many bytes as the whole index was built from before, at the lowest priority; the Report gives the measured figure.
- **A record that grows**: its stamp changes and the build reads it again, as for any conversation; a live long session is therefore read again about every build (not more than once in five minutes). That is the cost the card named.

## Acceptance

| Acceptance | Checked by |
|---|---|
| a conversation whose record is over 64 MiB and under 2 GiB is in the index with its newest `READ_BYTES` of what was said, and one over 2 GiB is `Long` | unit tests of the build with a sparse record and of the manifest |
| a search for a word that only such a record holds finds it (a hit with its handle), and a search for a word it does not hold finds nothing in it; the index never answers (the same answer as a search that reads it plainly) | unit tests with real records (a Claude record over the plain bound, a Codex rollout compressed and plain) against the plain read |
| the plain way (no word can be told apart) does not read an `Over` record and counts it as before | unit test of the plan |
| a call reads at most the budget of such records and says how many it left; the rest of the answer is whole | unit test of the search with the budget lowered |
| `bot.session` opens a record over 256 MiB and under the raised bound | unit test |
| an index of 0.9.31 (`lico-hist-index 1`) is not used and is made again; nothing breaks | unit test of the manifest and of the build |
| the real measure of the first build and of a deep read on this machine's records is in the Report | measure, read-only |
| the tests named in step T take less time with the same assertions | before and after times of the same tests in the Report |

## Personal data and security

Rules S1 to S12 of the personal projects apply as for P28c-4: what is indexed stays in the owner-only state folder (0700/0600), a record is only read (never written), the text in the index is redacted and folded as the judge matches it, a conversation outside the folder of a Bot is `not_in_folder`, the budget bounds what one call reads (an attacker's call cannot make the host read the 7 GiB at once), and the build reads at the lowest priority. A record over 2 GiB is not opened at all.

## Manual inspection (the owner)

Ask a pinned Bot for a word that was said only in one of the long sessions of its folder; the Bot should answer with the conversation and read it with `session` (before: it said the record was too long to read).

## Risks, said to the owner

- The first build after this version reads again every record (the manifest version changes) and also the 104 big ones: some minutes of processor time at the lowest priority, once.
- A deep read of a 300 MiB record is about a second of work in the search itself; the budget keeps a call near its three seconds and says what it left.
- A record that grows by the minute (the session in use) is read again by every build, at most once in five minutes; its cost is the pass over the whole record.

## Report

**T, done (the commit `test(M25-P28c-5-T)`, no product number).** Seconds of test time, the same tests before (`private/suite/20261202-145442`) and after (a cold run of those files under `pri-heavy` with four workers), 66.1 s of work in all, about 16 s of the wall of a full run:

| file | before | after | what was waited for |
|---|---|---|---|
| `tests/test_follow_held.py` | 47.4 s | 13.0 s | the follower looks every 2 s and the holder scan is kept 3 s; the test host now has `LICO_FOLLOW_EVERY_MS=250` and `LICO_HELD_KEEP_MS=250`, and a test that expects nothing waits 1.5 s (six looks; it was 4.5 s, two and a quarter looks, so it looks harder than before); one settle of 0.5 s after a window is let go, so that no look falls between the close and the write |
| `tests/test_memory_guard_window.py` | 21.9 s | 7.7 s | the host looks at the memory every 3 s; the test host has `LICO_MEMORY_EVERY_MS=500` |
| `tests/test_selection.py` | 23.7 s | 8.7 s | the import graph parsed every Python file of the tree on every call; `testmap._import_parts` keeps the parse by path and text (one regression test: a file that changed is parsed again) |
| `tests/test_stamps.py` | 16.3 s | 13.8 s | seven fixed `sleep(1.2)` became `next_second()`, the wait for the next whole second of the wall clock (half a second on the average) |

The three knobs live in the new leaf module `knob.rs` and only ever shorten (a value outside 100 ms (250 ms for the memory) to the default is ignored). Three races that the run of this change showed (each failed once under load and passed alone) are mended in the same commit, not retried: `tests/test_terminal_cli.py` and its Rust twin `terminal::tests::with_no_shell_asked_for_the_persons_shell_is_used_and_with_no_folder_the_home` took the end of the shell for the end of its output (`stty size` and `pwd` come a moment later), and `tests/test_call_rooms_and_mentions.py` read the lines of the window's model before the picture had a band for them; each now waits for the thing it asserts. The suite of the commit: 758 tests in 175 files, 756 passed and the three above failed once, then the 24 tests of the five files that had to run again passed (the rest by their receipts), 249.4 s for the first run (the owner's 180 s stays; the whole-binary run with the cold build is what it measures).

Not done, and why: the registry waits of `test_pinned_bot.py`, `test_bot_memory.py` and `test_recovery.py` (1.5 s each, about 3 s in all: it needs a knob on the host's one-second tick, which also drives the Bots' keep-alive), the Bot pace floors of `test_pinned_bot.py` and `test_bot_slash.py` (they are the guard against a host that looks too often), and the real-clock dwell of `test_card_window.py` (it is what the test is about).

**S1, done (`343cdd8`, 0.9.31 + 4 tests).** The kind `Over` (letter `o`) in the packer, the table and the side file; the build reads a record that a search refuses as too long once more as a stream that keeps only the newest said text (up to `READ_BYTES`, 7 MiB), bound `BIG_FILE` 2 GiB (a Codex rollout counted decoded); a record over 2 GiB stays `Long`; the manifest says `lico-hist-index 2`, so an index of 0.9.31 is made again once.

**S2, done (`71bc2a0`, 0.9.31 + 4 tests).** The way `Huge`: the index names an `Over` conversation, the search reads its record as a stream and judges it as it judges every other; the plain way of an `Over` conversation stays `Long`; a call reads at most `HUGE_BYTES` of such records, newest first, and the line `chats:` says how many it read in depth and how many it left; `bot.session` opens a record of up to 2 GiB; `LICO_HIST_HUGE_BYTES` for tests (shortening only).

**S3, done (the commit `feat(M25-P28c-5-S3)`, 0.9.32, 9 new tests).** The real measure found three defects that no unit test had shown, and S3 repairs them before the documents: (1) a read of a long record outlived the call (`records/until.rs`: a deadline kept for the thread and a wrapper of the readers of Claude and Codex that fails with `TimedOut` after it; set for every way of reading); (2) a unit whose pages were not in memory made every search wait on the disk (`mincore` check, `Mapped::resident_permille`, `hist_corpus::warm`, the unit is left to the warming thread and its conversations are counted `late`); (3) the narrowing could take the whole call (it has the first half, `narrowing_time`). The documents: `spec/bot-index.md` 1.2.0, the protocol note 0.1.32, the manual, `CHANGELOG.md`, `README.md`, `PLAN.md`, the version 0.9.32.

**Acceptance (checked on 2026-12-02).**

| Acceptance | Result |
|---|---|
| a record over 64 MiB and under 2 GiB is in the index with its newest `READ_BYTES` of said text, one over 2 GiB is `Long` | met (S1 tests of the build with sparse records and of the manifest; the real archive: 1,684 conversations with text, 103 of them `Over`, one `Long`, one `Big`) |
| a search finds a word only such a record holds, finds nothing for a word it does not hold, and the index never answers | met (S2 tests with real records, Claude plain and Codex compressed and plain, against the plain read; the real run found long records in depth, 1 to 3 in one call) |
| the plain way does not read an `Over` record and counts it as before | met (unit test of the plan) |
| a call reads at most the budget and says how many it left | met (unit test with the budget lowered; the real run said `N long records left unread` on the common words) |
| `bot.session` opens a record over 256 MiB | met (unit test; the real run: Claude 100 to 1,096 MiB in 0.7 to 7.3 s, Codex 49 to 436 MiB in 1.0 to 6.2 s) |
| an index of 0.9.31 is not used and is made again | met (unit test of the manifest and the build; the real build started from none) |
| the real measure of the first build and of a deep read is in the Report | met, below |
| the tests of step T take less time with the same assertions | met, the table of T |

**The real measure** (a private host with a private home and state on hard links of the archive; the release binary; `pri-io -- nice -n 10`; only counts, sizes and times kept; the machine carried other work, load 1 to 6, the disk busy). Seven runs, the last four of the final sources or near them:

| Figure | 0.9.31 | 0.9.32 (range over the runs) |
|---|---|---|
| first build, processor time | 131 s | 290 to 342 s |
| first build, wall time | about 2 min | 317 to 721 s |
| peak memory of the host | 253 MiB | 259 to 315 MiB |
| memory after the build | 35 MiB | 37 to 63 MiB |
| the index on the disk | 117 MB | 363 to 384 MB |
| indexed searches: 32 answers, empty at the deadline (`time`/`busy`, no hit) | not measured | 25, about 16, 10, 5 over the four runs that followed each repair; the last run: 21 with hits, 4 whole and empty, 7 empty at the deadline |
| the Chats listing alone, cold / warm | 22 s / 22 ms | 22 s / 22 ms (not changed) |

**Deviations from the plan, said plainly.** (1) The budget of long reads in one call is **256 MiB**, not the lead's default of 512, and a Codex rollout is counted **twice** (`CODEX_WEIGHT` 2; the first guess was 8): measured, a Codex rollout is read at 40 to 90 MiB of record a second and a Claude record at 133 to 184. (2) The plan said the field `history` of `bot.find` would gain the number of `Over` conversations; **it does not**, the field is as in 0.9.31 and the line `chats:` is where the call says what it did with long records. (3) Four repairs that the plan did not foresee (the deadline of every read, the cold-unit check and the warming, the half of the call for the narrowing, `HUGE_BYTES` and the weight above), each shown first by the real archive and each with tests. (4) The first build is about 2.3 times the processor time and 3 times the disk of 0.9.31: the plan named "some minutes of processor time, once"; it is 5 minutes of processor time.

**Not claimed, and the limits that are left.** The first search on a cold or loaded machine can still end `chats: time` (and the next one `busy` while the abandoned thread finishes: a word of a thousand places in every unit was the case in the last run); a plain read of a cold record waits on the disk; the five biggest records (over a gigabyte) are left to a title search by the budget and counted; a word said before the newest 7 MiB of a long record is not found in it; `bot.session` of a 1 GiB record takes 6 to 10 s. The acceptance run, the push, the PR and the merge are the owner's. The dashboard card OD-189 stays open until the owner has seen this.

**S3b, done (the commit `test(M25-P28c-5-S3b)`, no product number).** A hand-made mutation of eight rules of S3 (`mutate_p28c5.py`: a read never late, the deadline of a read not set, a cold unit touched, the share of resident pages, the half of the call for the narrowing whole and none, the weight of a Codex rollout) killed six and let two survive: the deadline of a read was set by a closure that the tests do not reach (it now is set in `search_chats` around every read, and a test sees it through the test-only `records::until_now`), and the share of a unit's pages that counts as in memory (`warm_enough`, a test of 899 and 900 of a thousand). Both rerun and killed. The driver of the first run restored a mutated file with `git checkout`, which dropped the repairs that were not yet committed; they were put back and the driver now restores the text it read.

**Tests added over the phase**: 19 in Rust (S1 4, S2 4, S3 9, S3b 2: the index and the manifest, the plan and the budget, the search of long records, the deadline of a read, of its thread and of the search, the half of the call, the cold unit and the warm-up) and 1 in Python (T, the import-graph parse kept by path and text); no test was weakened and no limit was raised (180 s, 1,536 MiB, 300 s of the hook stay).
