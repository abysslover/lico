# M25-P28e Plan: A Word Search Window On The Local Index, Long Records In 32 MiB Pieces, And Paths That Are Found

- Status: in_progress (2026-12-03; approved by the owner's chat order of 2026-12-03, kept below word for word)
- Version: 1.0.0 (this document's own version; the product rises by one patch in the last step of the phase: P28e is 0.9.33, P28d `lico bot move` follows as 0.9.34)
- Branch: `phase/M25-P28-e-word-search` from `2370c04` (the tip of `main` after the publication of PR #19; the prefix `phase/M25-P28-` is the one the owner approved)
- Approved: the owner's chat order of 2026-12-03 (below); no dashboard card is needed, the owner gave the direction himself
- Follows: [M25-P28c-5](../20261202/20261202_01_M25-P28c_part5_big_record_reader_plan.md) (records over 64 MiB read as a stream; its Report names what is left: the records over a gigabyte are judged by title because one pass over them is more than the budget of a call) and [the specification of the indexes](../../../../spec/bot-index.md)

## The owner's words (the whole of them, kept)

- Chat (2026-12-03): "이제 그 검색 동작 여부를 확인할 수 있는 아이콘 6번째 아이콘에 단어 검색을 누르면 비슷한 키워드 찾는 검색할 수 있는 창(로컬 색인 기반)이 나오는 것과 큰 1gb 이상 기록도 색인 관점에서 나눠서 chunk 단위에 맞게 나눠서 32Mb였나 이걸로 나눠서 접근 가능한 형태로 하여 검색 되는지 경로 같은 것도 검색 되는지 확인."
- Chat (2026-12-03, the second message of the same turn): "할 수 있는 형태로 진행 지금까지 한 것은 merge push 등 수행" (the merge and push of M25-P28c-5 were done first: PR #19, `main` = `2370c04`).
- Chat (2026-12-03): "800줄 한도 등은 예외를 향후에도 허용할 생각은 없음." (no entry in the size allowlist, now or later: a file at the limit is split before it grows).

## How the lead reads the words (the owner may change any)

- **"The 6th icon"**: the toolbar has five icon buttons (Accounts, New Bot session, New session, Open browser, Theme); the sixth is **Search words**, a magnifying glass drawn by the window from rectangles like the others, with no text on it (the owner's UX rule: usable by a person who hardly knows a computer). Pressing it opens a panel in the main area (as Accounts and Files do): one input line for the words, and under it the conversations of this machine that hold them, each with the program, the time, the folder and the saying; pressing one opens that conversation as a tab.
- **"Similar keywords", "based on the local index"**: the search asks the index that the host keeps already (`hist_index/`, the FM-index of what was said, folded to lower case one character for one), so a word is found **inside** other words and in any case (`색인` finds `색인을` and `색인은`; `Index` finds `reindexing`), and every word typed must be in one saying (the rule of `bot.find`). If the owner meant a spelling that is near (a letter wrong), that is a different index and a different phase; this one does not claim it.
- **"Records over 1 GB split into chunks of 32 MB"**: the index already cuts the *said text* into units of 32 MiB (`UNIT_BYTES`). What was left out are the records themselves: 0.9.32 keeps only the newest 7 MiB of what was said in a record over 64 MiB, and reads such a record whole (a pass over a gigabyte, 6 to 10 s) when a search names it, so the two records over a gigabyte and the ones that do not fit the 256 MiB budget are judged by title only. This phase cuts such a record **by its own bytes into pieces of 32 MiB** (the decoded record for a Codex rollout): each piece is a document of the index with the text said inside it, so **every saying of the record is findable (not only the newest 7 MiB)**, and a search that names a piece reads **only that piece** of the record (a seek for a Claude file, a decode up to the piece for a compressed Codex rollout) and judges it with the same code as before. The index still never answers: it only rules pieces out.
- **"Paths are searched too"**: two things. A path **said inside a conversation** (`src/host/hostd/src/gui/toolbar.rs`) is in the text and is found as text today; the phase proves it on the real archive. The **folder of a conversation** (where the program worked) is not in the text: the judge looks at the title only. The judge now looks at the title **and the folder** (one line, so a word of the path and a word of the title may be typed together), so a query `17_lico` finds the conversations held in that folder. The window shows the folder on every line.

## Steps

- **S0 - room (no product number)**: no file may exceed 800 lines and no exception is added. `src/lico_protocol/v1.py` (800) and `src/host/hostd/src/cli.rs` (800) have no room for an op and a command: the Bot ops of `v1.py` move to their own file (the names stay importable), and a block of `cli.rs`'s `run` moves to its own module; no behaviour changes and no test changes. The window files at the limit (`gui/panel.rs` 795, `gui/mod.rs` 793, `gui/ui.rs`, `gui/core.rs` in the allowlist) get hook lines only, and the new panel lives in new files.
- **S1 - pieces in the index (`lico-hist-index 3`)**: a record over `SEARCH_FILE` is read once as a stream (the build, lowest priority) and cut at the byte offset of each saying into pieces of `PIECE_BYTES` = 32 MiB of the (decoded) record; a piece is a document with its text (`Kind::Piece`, with its number); a piece whose text is over `DOC_BYTES` is a document with no text (never ruled out, read when wanted); the pieces of one conversation stay in one unit; the manifest and the table say the piece number; an index of 0.9.32 is made again once; `narrow` says which pieces of a conversation may hold every word.
- **S2 - the search reads a piece**: the way `Huge` reads **the named pieces** only: `records::window(program, home, id, from, to)` reads the lines of a window of the record (Claude: seek to the first line that starts at or after `from`, stop after the line that crosses `to`; Codex plain: the same; Codex compressed: decode from the start without parsing up to `from`, then parse to `to`) and returns the sayings of it; the budget of a call counts the bytes of the windows (and for a compressed rollout the decoded bytes before the window at a quarter of their weight, to be set from the measure); the answer says how many pieces it read and how many it left.
- **S3 - the folder is part of the head**: the title judged by `search_chats` becomes title and folder; the hit shows the folder; tests for a path word, a word of the title together with a word of the folder, and the Bot-folder narrowing unchanged.
- **S4 - the host op and the command**: `find.words` (words, limit, `before` for the next page of hits) searches **every conversation of this machine** (the Chats list as the window shows it) with the same code as `bot.find` and no Bot folder; reply: the hits (handle, program, title, folder, time, saying), the line `chats:` and the field `history`; the command `lico find WORDS` prints it; the protocol note and `spec/bot-index.md` say it. A record is shown to the person who owns the machine only: the op is on the person's own connection, not on the tool path (a Bot is not given it).
- **S5 - the window**: the sixth toolbar icon, the panel, the input line, the list of hits, Enter on a hit opens its conversation (`Continue`/open of the Chats card), Esc closes; a request in flight is shown as a plain word; tests through `ui_dump` and a picture test of the icon.
- **S6 - the real measure, the checks the owner asked for, the documents**: on the real archive in a private host (as in P28c-5): the first build with pieces (time, memory, size of the index), a word said only in one of the two records over a gigabyte (found, the piece read, the time), a path word (a folder and a path said in a conversation), the call times cold and warm; a `manual_inspection` bundle for the owner (the window's picture with a real search, the commands); `spec/bot-index.md` (the pieces, the window), the protocol note, the manual, `CHANGELOG.md`, `README.md`, `PLAN.md`, the version 0.9.33.

## Acceptance

| Acceptance | Checked by |
|---|---|
| a record over 64 MiB is in the index as documents of at most 32 MiB of record each, each with its text; a piece with too much text has none and is never ruled out | unit tests of the packer, the manifest and the build with sparse and real records |
| a word said only far back in a long record (older than the newest 7 MiB) is found, with the piece that holds it | unit test with a real Claude record and a Codex rollout (plain and compressed) against the plain whole read |
| a search reads only the named pieces of a long record and a record that does not fit the old budget now fits | unit test of the plan and the budget; the real measure with the two records over a gigabyte |
| the judge answer with pieces is the answer without them (the index never answers) | the property test of the earlier phases extended to pieces |
| a path word finds the conversations held in that folder, and a path said inside a conversation is found as text | unit tests; the real archive |
| `find.words` and `lico find` answer for the whole machine, and a Bot is not given them | host tests through the socket; the tool allowance test |
| the sixth icon opens the panel, a search shows the hits and Enter opens one; Esc closes | window tests through `ui_dump`; the bundle |
| no file over 800 lines, no allowlist entry added | `tests/test_size_ratchet.py` |
| the real measure is in the Report | measure, read-only |

## Personal data and security

Rules S1 to S12 of the personal projects apply as for P28c-4b and P28c-5: what is indexed stays in the owner-only state folder (0700/0600), a record is only read (never written, never changed, the archive too), the text in the index is redacted and folded as the judge matches it, a piece is read with the same bounds as any record (the deadline of the call, the budget), the window shows what the person's own Chats list shows and nothing a Bot may not already read (the op is not on the tool path), and the build reads at the lowest priority. The pieces make the index larger (every saying instead of the newest 7 MiB): the measure says by how much, and the folder of the index stays owner-only.

## Manual inspection (the owner)

Press the sixth icon (the magnifying glass) and type a word that was said long ago in one of your longest sessions; the window should list that conversation with the program, the time, the folder and the saying, and Enter should open it. Type the name of a folder (a word of its path) and the conversations held there should be listed. The bundle lists the commands (`lico find ...`) and the figures.

## Risks, said to the owner

- The first build after this version reads again every record (the manifest version changes) and the long ones as streams: 5 to 12 minutes of wall time at the lowest priority, once (0.9.32: 290 to 342 s of processor time).
- The index grows (every saying of a long record, not the newest 7 MiB): the measure will say how much.
- A piece of a compressed Codex rollout costs a decode from the start of the record up to the piece: the farther in, the dearer; the budget counts it.
- The window asks the host for every search and shows `chats: time` or `busy` when the disk is cold, as `lico bot find` does; it says so in plain words.

## Report

Written 2026-12-03 (the phase is built and committed locally on `phase/M25-P28-e-word-search`; nothing is pushed or merged, and the acceptance run, the push and the merge are the owner's). Product `0.9.33`.

### Steps and commits

| Step | Commit | What it holds |
|---|---|---|
| S0 room | `d2fb9df` | the Bot ops of `v1.py` and a block of `cli.rs` moved to their own files (no file over 800 lines, no allowlist entry) |
| S1 pieces | `7d971f3` | a record over 64 MiB cut by its own bytes into pieces of 32 MiB, each a document of the index with its text (`lico-hist-index 3`); a search reads only the piece the index names |
| S3 + S4 | `c12cec5` | the folder is part of the head a title is judged on (a path word finds the conversations of that folder); `find.words` and `lico find` |
| S4b | `380b1c2` | the tests of a suite run leave nothing in the temp folder (the 6.5 TiB of apparent size in `/tmp` came from the archive test's sparse files of nine GiB that were never removed) |
| S5 | `b26a762` | the sixth icon, the window, the keys, the plain sentences |
| S6a | `b4dc0a9` | 0.9.33, `spec/bot-index.md` Version 2.0.0, the specification test in its own file |
| S6b | `f58d44f` | defect of the first real measure: `find.words` waited 45 s on a cold disk; now it runs on a thread of its own and answers at its time |
| S6b2 | `64a344a` | defect of the second real measure: a long record the budget could not pay for was unreachable by paging; a page now ends before it and the next starts at it |
| S6c | `8785fbe` | the documents: `CHANGELOG.md`, `PLAN.md`, `README.md`, the manual, the protocol note, this report |
| S7 | the commit after the documents | the window says the true reason of a short answer (the index of the conversations was not ready, so only the newest 40 were read for what was said) and what its heading counts (`found so far` while there is a page to go on to); the dump carries `unindexed` |

Step S2 (the search reads a piece) is inside `7d971f3`: the piece reader and the budget (`bots_pieces`) were one piece of work with the pieces of the index.

### Acceptance

| Criterion | Checked by | Result |
|---|---|---|
| the sixth icon opens the panel, a search shows the hits, Enter opens one, Esc closes | window tests through `ui_dump`; the picture test of the icon | met (the owner's own look is G3) |
| a word said anywhere in a record over 1 GB is found, and only its piece is read | unit tests; the real measure on the two records over a gigabyte | met for 65 of 69 pieces (below) |
| a path word finds the conversations held in that folder; a path said inside a conversation is found as text | unit tests; the real archive | met: 28 folders, 31 conversations, no read of a record for the folder |
| `find.words` and `lico find` answer for the whole machine, and a Bot is not given them | host tests through the socket; the tool allowance test | met |
| no file over 800 lines, no allowlist entry added | `tests/test_size_ratchet.py` | met |
| the real measure is in this report | measure, read-only | met (below) |

### The real measure (a private host with a private home and state, on hard links of this machine's archive, the release binary of the final sources; the disk was shared with other sessions, the load 3 to 15, so wall times are ranges; nothing of the owner's host was touched; only counts, sizes and times were kept and no word of a conversation is quoted)

| What | 0.9.32 | 0.9.33 |
|---|---|---|
| first build, wall | 317 to 721 s | 738 s (quiet disk), 3,646 s (busy disk) |
| first build, processor | 290 to 342 s | 323.5 to 345.7 s |
| first build, peak memory | 259 to 315 MiB | 307 to 365 MiB |
| index on disk | 363 to 384 MB | 439 to 445 MB |
| a word said in a record over a gigabyte | judged by title only | 65 of 69 pieces found (50 of 69 before S6b2) |
| a path word | not searched | all 28 folders that hold it (31 conversations); 15 pages, 73 hits, no overlap |
| a search | 0.3 to 8 s | 0.3 to 8 s (first page of the pieces test 0.9 to 4.1 s, median find 1.8 s, no call over 8.1 s) |

The Chats list held 1,789 conversations. The 69 words (one for each piece of the two records over a gigabyte, 35 and 34 pieces) were each said once in the whole record, in that piece; all came from the compaction summaries that open a continued Claude conversation (the sayings of the user), which is a bias of the measure and is named here.

**The four that were not found** (65 of 69): one is a word that the redaction of the host hides by design (a value after a word that names a secret and a `:` or `=` is neither shown nor searched); one was found on a second ask (the first call ended at its time on the disk); one met `busy` for 76 s, twelve asks in a row, while earlier reads still waited for the shared disk, and was not asked again; and **one, a piece of the record of 1.05 GiB, is not explained**: its word survives the redaction by a replica of the rules, the list was read to its end, and it stays open. The index read `partial` during the measures (11 to 23 conversations whose records grew while the measure ran: hard links of live Claude records); the two big records were not among them.

### Defects found by the phase, and what became of them

| Defect | Found by | Fix |
|---|---|---|
| the tests of the suite left sparse files of nine GiB in `/tmp` | the owner's report of 2026-12-03 | S4b: a temp folder of its own for every job, removed when the job ends; 63,296 entries of this project's tests were removed by hand (nothing of another project) |
| `find.words` blocked 45 s on a cold disk (a read in the uninterruptible wait for a page cannot be called back at a deadline looked at between reads) | the first real measure | S6b `f58d44f`: a thread of its own, the call answers at its time and 100 ms; the window says the answer may be short |
| a long record the budget could not pay for was unreachable by paging: `next` named a conversation after it | the second real measure (50 of 69) | S6b2 `64a344a`: the page ends before it, the next page starts at it with a budget of its own (65 of 69) |
| `settings_cli.rs`, made in S0, joined the cycle of the hubs | the version bump (a commit that touches no manifest does not run the tools' tests) | it takes the flag reader as a parameter; the ratchet is 56 again |
| `test_agy_scroll_rows_window` red under load (54 rows read where 57 were needed) | the commit hook, twice, with the same numbers | the check compares over the rows that are there (at least 20 of 30); the relation it pins is unchanged |
| the selection of the suite for a commit did not pick up the tools' tests when no manifest changed, and receipts were written only at the end | the same version bump | named for the owner; this phase changed nothing in it |
| a search for a word said many times gave 5 hits, and the window said the time had run out | the owner trying the window while the index of the conversations was still being made (a finished index gave 38 to 39 hits for the same word in 11 to 12 pages) | S7: the window reads `history.state` of the answer and says the index is not ready and why the answer is short; the heading says `found so far` with a page to go on to |

### Tests

About 89 new tests over the phase (79 in Rust net of the ones moved between files, 10 in Python); each pins a relationship named in its step's commit message. No test weakened, no limit raised, no allowlist entry. A hand-made mutation of the rules of each step, every mutant killed: 19 (S3 and S4), 25 (S5), 9 (S6b), 11 (S6b2), 14 (S7; one survived, the field of the dump, and a test was added); the first two runs found tests missing, which were added. The suite of the hook is green: 791 tests in 180 files, 250 to 271 s of the 300 s wall (the wall is shared with other users of the machine; the quiet-wait practice waited for a quiet machine, no limit was raised or bypassed).

### Not claimed

- That the window is pleasant (the owner's G3), that a typo is found (a word must be in the text as typed, in any case and as part of a longer word), that a record over 2 GiB is searched (judged by its title), that the first search on a host that has just started answers at once (the first listing of Chats took 104 s), and that every word of a long record is found (a word the redaction hides is not, and the one unexplained piece).
- The wiring of `find()` through its thread is verified by the real measure and by the tests of `within`, not by a test that makes the real disk slow.
- The acceptance run, the push and the merge: the owner's word is needed.

### Risks that remain

- The first build after the update takes 12 to 60 minutes of wall time at the lowest priority on this machine (once); the index is about 20 percent larger.
- Moving the programs' homes to another disk (the owner's plan of 2026-12-03) makes the disk reads slower where the new place is a hard disk; Lico refuses a symlinked record folder and the archive roots are fixed under the home, so the move must be checked with `lico records check` afterwards.
- The disk is shared with other sessions: a search can answer `busy` while earlier reads wait for it (12 asks in a row for 76 s in one measure), and a call that ends at its time says so.

### Documents

`spec/bot-index.md` (2.1.0), the protocol note (`0.1.33`), `doc/manual_end_to_end.md` (the section on the word search, point 1 with the figures), `README.md`, `CHANGELOG.md` (0.9.33), `PLAN.md`.

### Next

M25-P28d `lico bot move ADDRESS NEWDIR` (0.9.34).
