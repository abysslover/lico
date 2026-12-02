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

(Written when the phase is done.)
