# Bot index: what a pinned Bot searches, what its two indexes keep, and what they give back

Version: 3.1.0

Kind: a general specification of a part of the product. It is not a dated artifact (it follows no `YYYYMM/YYYYMMDD/NNNNN_title` path) and it is changed in place; the `Version` line moves with every change (section 15).

Written for: Lico 0.9.33, the release that cuts the records over 64 MiB into pieces of 32 MiB of the record, each a document of the second index, so that every saying of a long record is found (0.9.32 held only the newest 7 MiB of what was said in it), that adds the search of the whole machine (`find.words`, the command `lico find` and the sixth button of the window, section 6.4) and that makes the folder of a conversation part of what its title is judged on. The second index exists since 0.9.31 and the index of the files since 0.9.30.

Authority: the code. Where a number below has a name, the name is the constant of the code that holds it, and the table of section 11 is compared with the code by a unit test (section 15); the other numbers are written from the code and are not compared. Where this document and the code disagree, the code is right and this document is a defect.

Privacy of this document: it holds counts, sizes, names of fields and shapes of records. It holds no text of any conversation, no path of this machine and no identifier of a person.

## 1. What this is

A pinned Bot answers the question "where is X written?" for one folder. The operation is `bot.find` (command `lico bot find`, action `find` of the tool `bot`). It looks in three places:

1. the files of the folder,
2. the commits of the folder (their messages; every branch; for a folder that is only a part of its repository, the commits that touched it), and
3. the conversations held in the folder or below it (what the person and the agent said in them).

Without an index every call lists the files and reads the ones it may, and reads the newest 40 of the conversations again, all of it inside 3 seconds. Two indexes make the same search cheaper and, for conversations, deeper. Both follow one rule, the invariant of section 8.1:

> The index never answers. It only rules out. Whatever it leaves in is read and judged exactly as it is without an index.

So the hits of a search with an index are the hits of the search without it. For the conversations there is one addition, said in section 8.1: with the index a search may also find older conversations that the plain search, which reads the newest 40 only, does not reach. It never finds less.

Since 0.11.0 most of what the conversations say does not come from their records any more, but from the store of the host (`lico-said`, `components/said/SPEC.md`, section 6.4), for `bot.find` and `find.words` alike. The conversation index described here is made and asked only while there is no such store, and asked while the store is being filled.

The commits are searched by `git log`; they have no index and are not described further than in section 4.

Since 0.9.33 the conversations can also be searched with no Bot and no folder, for the whole machine: the operation `find.words` (command `lico find`, the sixth button of the window, section 6.4). It is the same search of the conversations with the same judge and the same index; what differs is the list (every conversation of the Chats list), the time (a person waits for it) and the head that is judged (the title and the folder, section 8.3). It is on the person's own connection and is not an action of the tool `bot`, so a program in a Bot's place cannot ask it.

## 2. Terms

| Term | Meaning |
|---|---|
| Bot, pinned Bot | a Lico session pinned to a folder (`lico bot pin`). Its address is `lico://bot/<id>`; the id is twelve lowercase hexadecimal digits. |
| folder | the directory the Bot is pinned to. |
| saying | one thing a person or an agent said: the text of a turn, as the program's own record has it. Never tool output, never reasoning, never an image, never text the program made for itself (section 5). |
| conversation | the sayings of one session of Claude, Codex or agy. Named by a handle: `program:id`, or `program:id@account` when an account of Lico holds it and not the program's own home. |
| record | the program's own file of a conversation (section 5.1). |
| the rest of the data | everything in a record that is not a saying (section 5). |
| state folder | where Lico keeps its own state: the `--state-dir` of `lico host`, else the folder that holds the host's socket. |
| document | one byte string in an FM-index: one file in the files index, one conversation in the conversation index. |
| segment, unit | one FM-index file holding many documents. The files index calls it a segment, the conversation index a unit. |
| fold | each character to its lower case, one for one (a character whose lower case is longer keeps its first character). There is no Unicode normalisation: a word typed in another form than the text has it is not found. |
| redact | the value after a word that names a secret is replaced by `<hidden>`; a private key block by `<private key hidden>` (section 8.3). |
| rule out | to know that a document cannot hold every word of the query, so that it is not read. |
| stamp | what a file was when its text was read: its size and its time of change in nanoseconds (for a conversation also its handle). |
| cover | a document is covered when the index holds a document with the same name and the same stamp. A document that is not covered is always read. |

## 3. Overview

```
query --> Terms (1..8 words, folded)
  |
  +- files ---> list of the folder (git, else a walk) --> cover? --> FILES INDEX (one per Bot)
  |                                                          |        rules out files that lack a word
  |                                                          +--> read the others --> judge each (bot_find::look)
  |
  +- commits -> git log (messages) ------------------------------> judge each
  |
  +- chats ---> the Chats list of this machine --> keep those held in the folder or below
                   |
                   +--> CONVERSATION INDEX (one per host, all conversations)
                   |      Skip  = rules the conversation out        (not read)
                   |      Deep  = the index says every word is in it (read as far as 7 MiB of its newest sayings)
                   |      Huge  = a record over 64 MiB: the index names the PIECES of 32 MiB that may hold every word (only those are read)
                   |      Plain = the index tells nothing of it      (read as before, the newest 40 only)
                   +--> read what is to be read --> judge each (said_with)
```

| | Files index | Conversation index |
|---|---|---|
| since | 0.9.30 | 0.9.31 |
| scope | one per Bot, for the files of its folder | one per host, for every conversation of the machine; a Bot narrows it to the conversations of its own folder |
| document | a file (text, at most 1 MiB) | a conversation (its sayings, at most 8 MiB of folded text), or one piece of 32 MiB of a record over 64 MiB (its sayings, at most 8 MiB of folded text) |
| segment size | about 4 MiB of text per segment, at most 128 MiB per Bot | 32 MiB of said text per unit, sealed when full, no upper bound of units except 1,024 |
| where | `bot_index/<id>/` in the state folder | `hist_index/` in the state folder |
| code | `bot_corpus.rs`, `bot_index.rs` | `hist_corpus.rs`, `hist_pieces.rs`, `ipc/bots_chats.rs`, `ipc/bots_pieces.rs`, `ipc/bots_read.rs` |
| shared piece | `components/fmindex/` (the FM-index, now the component `lico-fmindex`, brought over from the owner's other project, with Lico's own file format) | the same |

## 4. Inputs

### 4.1 The request

The operation `bot.find` takes:

| Field | Rule | Refusal |
|---|---|---|
| `bot` | the address `lico://bot/<id>` or the bare id | `bad_request` for another shape; `unknown_bot` for one that is not pinned |
| `query` | one to eight words, see 4.2 | `bad_request` |
| `kind` | `files`, `commits`, `chats`, or `all` (also when absent): which places to look in | `bad_request` for any other word |
| `limit` | hits per place, 1 to 30, default 10; the host holds it between 1 and 30 | `bad_request` outside the range on the wire |

The same search is made by the command `lico bot find ADDRESS WORDS [--kind files|commits|chats] [--limit N]`, and by the program of a pinned session through the tool `bot` with `action=find` (arguments `query`, `kind`, `limit`). The answer of the tool is the `text` of section 6.1.

Other refusals: `folder_missing` (the Bot's folder is gone), `busy` (two searches are running already; `FINDERS`), `settings_failed` (the list of pinned Bots cannot be read from the state folder). The index never makes a search fail: whatever is wrong with it is said in the note (section 6.3) and the plain reading runs.

### 4.2 The query

| Rule | Value | Constant | File |
|---|---|---|---|
| characters in the whole query | at most 200 | `MAX_QUERY` | `bot_find.rs` |
| words | one to eight, split at white space, equal words (after folding) counted once | `MAX_TERMS` | `bot_find.rs` |
| characters in one word | at most 64 | `MAX_TERM` | `bot_find.rs` |
| control characters | none, except white space | | `Terms::parse` |

A word is found as a part of a longer word too (the test is `str::contains` on the folded text), so `cache` finds `cached`. A hit needs ALL words: a file holds them anywhere in its text or its path, a commit in its message, a conversation in its title or in ONE saying (the words may not be spread over two sayings).

### 4.3 What the files index reads

The listing of the folder is the one the plain search uses: the files that `git ls-files --cached --others --exclude-standard` names (git runs with a clean environment, with `core.fsmonitor` and `log.showSignature` switched off, and is given 1.5 seconds and a read of 8 MiB; a path that is not tracked and has a hidden part, folder or file name, is dropped), else, when git lists nothing or cannot run, a walk of at most 12 levels that enters no hidden folder and none called `target`, `node_modules`, `__pycache__`, `venv` or `site-packages`, lists no hidden file and follows no link. At most 20,000 files (`MAX_FILES`), looked at newest first (by their time of change).

A file is read only when its path stays under the folder (relative, no `..`, no empty part), every directory on its path is a real directory, it opens without following a link, it is a regular file of at most 1 MiB, and its first 4 KiB hold no NUL byte. A file is not even opened when its name says it is a secret (`secret_name`): `.env*`, `.netrc`, `.npmrc`, `.pypirc`, `.htpasswd`, `authorized_keys`, `known_hosts`, a name ending in `.pem`, `.key`, `.p12`, `.pfx`, `.jks`, `.keystore`, `.kdbx`, `.sqlite`, `.sqlite3`, `.db` or `.asc` (or holding `.sqlite-` or `.db-`), `id_rsa`/`id_dsa`/`id_ecdsa`/`id_ed25519` with any extension, and a name with one of the words `secret(s)`, `credential(s)`, `token(s)`, `password(s)`, `passwd`, `apikey` between the dots, underscores and dashes (so `credentials.json` and `api_token.txt` are secrets and `tokenizer.rs` is not). A file that holds a private key block is passed over. One call reads at most 64 MiB of files (`READ_BUDGET`).

The text a file contributes is `corpus_text`: every line redacted, then folded, each ended by a newline; a NUL byte becomes a newline. A binary file and a file with a private key are put in with no text (they are passed over by the search, so the index keeps them from being read again).

A build leaves a file out and counts it (`left`) when its name has a control character, a directory on its way is not a real directory, it was written less than 2 seconds before the build (written twice in one tick of the clock it could keep its time of change) or while the build read it, it could not be read, or the corpus already holds 128 MiB of text (the newest files go in first, so the oldest are the ones left). A file that is left out is read by every search, as it would be with no index.

### 4.4 What the conversation index reads

Since 0.11.0 a host makes this index only when it has no store of what was said (section 6.4): this section and sections 8.4 and 8.5 describe such a host, and the reading of the conversations the store does not have to their end yet.

The conversations are the ones of the Chats list of this machine: Claude, Codex and agy, every account of Lico and the programs' own homes (`chats::collect` with `all`, `recorded` and `agy`). A conversation is put in the index when it is held in a folder (`cwd`), has a record on this machine (it is not a remote one), is not deleted, and has a handle that a line of a manifest can hold (not empty, at most 200 bytes, no white space or control character).

Its text is what the programs' own readers (`records`) give for it: the newest 7 MiB of its sayings (`READ_BYTES`), each saying redacted and folded as section 8.3 says, one to a line. Rules of the read:

| Rule | Value | Constant | File |
|---|---|---|---|
| text of one conversation in the index | at most 8 MiB folded; over it the conversation is `Big` | `DOC_BYTES` | `hist_corpus.rs` |
| said text read for the index, and by a search in depth | the newest 7 MiB | `READ_BYTES` | `hist_corpus.rs` |
| record file that a search opens (a Codex one counted decoded; an agy store has no file in the list and is read page by page up to the bound below) | at most 64 MiB; over it the reader refuses the record | `SEARCH_FILE` | `ipc/bots_chats.rs` |
| record file that the build opens for the index, and a search opens for a record the index names, as a stream (counted decoded for a Codex one) | at most 2 GiB (the bound of the programs' own readers); over it the conversation is `Long` | `BIG_FILE` | `ipc/bots_chats.rs` |
| piece of a long record (a record over the bound of the third row is cut into them, by its own bytes) | 32 MiB of the record (decoded, for a compressed Codex rollout); at most 64 of them in a record | `PIECE_BYTES`, `MAX_PIECES` | `components/records/src/window.rs`, `hist_pieces.rs` |
| folded text of the pieces of one conversation in the index, in all | at most 16 MiB; the newest pieces keep their text first, and a piece over 8 MiB of folded text, or one that would pass the 16 MiB, has none | `PIECES_TEXT` | `hist_pieces.rs` |
| bytes of pieces of long records that one search reads in depth, in all (the bytes of a piece, a Codex rollout twice, being stored compressed and read decoded, and for a piece of it a quarter of the bytes decoded and thrown away to reach it) | at most 256 MiB; the newest conversations have it first, and inside a conversation the newest pieces | `HUGE_BYTES` | `ipc/bots_chats.rs` |
| weight of a Codex rollout against that budget | 2 | `CODEX_WEIGHT` | `ipc/bots_chats.rs` |
| said text read by a plain search of a conversation | the newest 256 KiB | `SEARCH_CAP` | `ipc/bots_chats.rs` |

A conversation that is `Big` (a text over the bound of the first row, or a record that is refused for a reason that stays) or `Long` (a record over the bound of the fourth row) is in the table with no text and is never ruled out. The two differ in what a search does: a `Big` one is read as it always was (it is one of the plain ones, of which the newest 40 are read), and a `Long` one is not tried, because the record would be refused again and a compressed Codex rollout is refused only after it was decoded up to the bound; the search counts it as `too long to read` and judges its title. A conversation whose record is over the bound of the third row and not over that of the fourth is cut into pieces (0.9.33; 0.9.32 kept only the newest said text of such a record, and called it `Over`): the build reads the record once, as a stream with the bound of the fourth row, and cuts it by its own bytes, piece `k` being the lines that start in `[k * PIECE_BYTES, (k + 1) * PIECE_BYTES)` of the record (decoded, for a compressed Codex rollout), so that a saying is never cut and every saying of the record is in exactly one piece. Each piece is a document of the index with the said text of its own lines (the newest 7 MiB of them, `READ_BYTES`; a piece that said more than that, or whose folded text is over the second bound of the rows above, has no text), so the index can rule a piece out, and a search that the index names pieces for reads those pieces and no others (section 8.5). A piece in which nothing was said has an empty text, which no word is in. A record that is refused on the way (it changed, it is busy, it cannot be read) is left for the next build, or is `Long` when it is refused as too long or any other way that stays. A conversation that is busy (being written, or an agy store in the middle of a write) is left for the next build.

The stamp of a conversation is the size and the time of change (nanoseconds) of its record file, a regular file and not a link. An agy conversation has no file in the list; its stamp is that of its store, `conversations/<id>.db`, with its `-wal` file (the sizes added, the later time). The stamp is taken before the read and again after it; a record that changed in between, a record written less than 2 seconds before the build and a record that is busy (`Retry`) are left for the next build and counted as `left`.

### 4.5 What the environment may change

The rules of a build may be made shorter and never longer, for tests that would otherwise wait the whole of them. A value that is not a number, or is longer than the default, is not used.

| Variable | Index | Default | Least |
|---|---|---|---|
| `LICO_BOT_INDEX_YOUNG_MS` | files | 2,000 | 0 |
| `LICO_BOT_INDEX_SPACING_MS` | files | 300,000 | 0 |
| `LICO_BOT_INDEX_MIN_NEW` | files | 32 | 1 |
| `LICO_BOT_INDEX_AGE_SECS` | files | 3,600 | 0 |
| `LICO_HIST_INDEX_UNIT_BYTES` | conversations | 33,554,432 | 1,024 |
| `LICO_HIST_INDEX_YOUNG_MS` | conversations | 2,000 | 0 |
| `LICO_HIST_INDEX_SPACING_MS` | conversations | 300,000 | 0 |
| `LICO_HIST_INDEX_MIN_NEW` | conversations | 32 | 1 |
| `LICO_HIST_INDEX_AGE_SECS` | conversations | 3,600 | 0 |
| `LICO_HIST_HUGE_BYTES` | conversations (a search) | 268,435,456 | 0 |

## 5. The rest of the data

Everything in this section answers one question: what is in a record besides what the person and the agent said? The index holds only what was said (and the title of a conversation is judged apart, from the Chats list). The rest is described here so that it is clear what the index leaves out, how much it is, and what could be added if a use for it were found.

### 5.1 What a record is

A program writes one record per conversation, in its own format. Lico does not change these files; it reads them.

| Program | Where | Format | Notes |
|---|---|---|---|
| Claude | `~/.claude/projects/<folder>/<id>.jsonl`, and sub-agent logs beside them | one JSON object a line | the sub-agent logs (`<id>/subagents/*.jsonl`) are not conversations of their own and are not in this index; since 0.11.0 what was said in them is read into the store of `said/` (section 6.4) |
| Codex | `~/.codex/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`, or `.jsonl.zst` | one JSON object a line | Codex compresses a record that has been cold for seven days; `lico-zstd` decodes it as a stream |
| agy | `<home>/.gemini/antigravity-cli/conversations/<id>.db` (the list of prompts that agy keeps, `history.jsonl`, is in the folder above) | an SQLite database, read by `lico-agy-store` without an SQLite library, read-only | the program writes no version into it; its layout is its version (`user_version` and the text that made the table of steps are checked against the measured ones) |

What is a saying, for each program (the rules are in the components `lico-records` and `lico-sayings`; every record must name a version of its program that was measured, and a record of any other version is refused by name):

| Program | A saying is | Not a saying |
|---|---|---|
| Claude | the `text` blocks of the `user` and `assistant` lines of a conversation file | a sub-agent log (for this index; the store of `said/` has it, as the conversation of a sub-agent), a sidechain turn, a record marked `isMeta`, an empty text, markup the program injected (commands, notifications, wake-ups), thinking, tool calls, tool results, images |
| Codex | the messages of the record (role user or assistant, without the context the program injected); the events of the record only when it holds no message of its own | reasoning, tool calls and output, images, compaction, token counters |
| agy | the words of the person (step type 14) and of the program (step type 15) | every other step (a tool's step is never read), the logs under `brain/` |

### 5.2 Measured on this machine

The census was taken on 2026-12-02 over the whole archive of the records (`lico archive` keeps a byte-exact copy of them, so it holds every conversation the programs have ever kept here, not only the ones the Chats list shows), by a read-only script that classifies every byte of every record into exactly one kind (the bytes of the kinds add up to the bytes decoded; the gap is 0 for Claude, Codex and agy). Counts and sizes only: no text of any record was printed or kept. Compressed Codex records were decoded to count them.

| | Claude | Codex | agy |
|---|---:|---:|---:|
| record files | 120 conversations + 2,207 sub-agent logs | 2,447 (2,365 of them compressed) | 2,089 stores |
| bytes on disk | 7.63 GiB + 24.35 GiB | 18.18 GiB | 42.22 GiB |
| bytes decoded | 7.63 GiB + 24.35 GiB | 33.09 GiB | 42.22 GiB (not compressed) |
| what was said (the rule of the host) | 108.8 MiB | 197.5 MiB | 26.7 MiB (20,104 sayings) |
| share of the decoded bytes | 1.39 % of the conversation files (0.33 % with the sub-agent logs) | 0.58 % | 0.06 % |

In all, the 6,863 record files hold 92.37 GiB on disk (107.29 GiB decoded) and 333.0 MiB of what was said: 0.35 % of the bytes on disk, 0.30 % of the decoded bytes. The said text grows by about 3.5 to 4 MiB a day. The index is the size of the said text (about twice, with the FM-index structures), not of the records: 670 MiB for the whole machine, in 12 units of 32 MiB of text (a benchmark on the said text of the archive, made in a scratch folder and not in the state folder of a host).

The family tables of sections 5.3 and 5.4 count the said text by the bytes it takes in the record (JSON escapes make it a little larger than the text itself), so their numbers for it are a little above the ones of this table, which count the text by the rule of the host.

### 5.3 Claude: the other 98.6 % of a conversation file

A conversation file of Claude is 7.63 GiB over 120 files. Each line is one record with an envelope (ids, parent id, time, working folder, branch, version, model and usage counters) around a payload.

| Kind | What it is | Size | Share | Items |
|---|---|---:|---:|---:|
| attachments | records the program writes beside the turns for what it put into the model's context or what ran around a turn. The big ones: `hook_success` (what a hook command printed, with its name, event, exit code, command line and duration), `instructions` (the instruction files loaded into the context, in full), `prompt_snapshot` (the blocks of the system prompt and the switches of the rendering), `skill_listing` (the list of the available skills with their descriptions), `invoked_skills`, `total_tokens_reminder` | 2,942.5 MiB | 37.67 % | 520,966 |
| API request records | the program's own log of the calls it made to the model: `api-request-blob` (a message of the request kept once under its hash: earlier turns and context), `api-request-shape` (the part that rarely changes: the system prompt blocks and the definitions of the tools, under a hash), `api-request` (one per call: id, time, version, model, beta flags, limits, thinking and context settings, digests, cache marks) | 1,765.8 MiB | 22.60 % | 215,746 |
| tool results | what a tool returned (file contents, command output, search results): the `tool_result` block of the user message (8.95 %) and a second, structured copy kept beside it (`toolUseResult`, 10.50 %) | 1,519.7 MiB | 19.45 % | 319,764 |
| reasoning | the thinking blocks and their signatures | 574.7 MiB | 7.36 % | 123,212 |
| envelope | the part of a message line that is none of the above: ids, times, model, counters, punctuation | 528.7 MiB | 6.77 % | |
| tool calls | the `tool_use` blocks: the name of the tool and its arguments | 164.6 MiB | 2.11 % | 159,882 |
| session bookkeeping | one-line records: last prompt, mode, title, owner, queue operations, links | 113.3 MiB | 1.45 % | 670,265 |
| **said text** | **what the index holds** | **109.9 MiB** | **1.41 %** | **12,712** |
| file history snapshots | copies of edited files kept for undo | 60.1 MiB | 0.77 % | 2,590 |
| system records | notices of the program | 24.1 MiB | 0.31 % | 12,321 |
| text not said | text blocks that are not a saying: sidechain turns, meta records, empty text, injected markup | 5.7 MiB | 0.07 % | 3,790 |
| images | base64 pictures | 2.7 MiB | 0.03 % | 16 |
| other | | 0.5 MiB | 0.01 % | 1 |

The 2,207 sub-agent logs hold 24.35 GiB, of which 42.43 % are tool results, 41.78 % API request records, 10.28 % attachments, 2.58 % reasoning, and 0.19 % text blocks of their messages (47.3 MiB). They are not in this index: a sub-agent log is not a conversation of a person with a program. Since 0.11.0 the host reads what was said in them into the store of `said/`, where they are found as conversations of the sort `sub` (section 6.4).

The said text counts 109.9 MiB by the bytes of the JSON and 108.8 MiB by the rule of the host (the difference is the JSON escaping).

### 5.4 Codex: the other 99.4 % of a rollout

A rollout of Codex is 33.09 GiB decoded over 2,447 files (18.18 GiB on disk, 2,365 of the files compressed). Each line has a timestamp, an ordinal and a `type`; `response_item` lines have a `payload` and a `metadata` with the position in the history.

| Kind | What it is | Size | Share | Items |
|---|---|---:|---:|---:|
| `item_completed` events | `event_msg/item_completed`: a copy of an item (a reasoning summary, a message, a tool call) that is also a line of its own | 12,830.2 MiB | 37.86 % | 1,079,598 |
| images and other blocks | pictures (base64) and content blocks that are not text | 7,563.3 MiB | 22.32 % | 20,204 |
| tool output | what a tool returned | 5,380.9 MiB | 15.88 % | 358,488 |
| compaction | the `compacted` lines: the replacement history the program writes when it compacts a conversation | 3,086.5 MiB | 9.11 % | 3,707 |
| reasoning | encrypted reasoning content and its summaries | 2,578.5 MiB | 7.61 % | 667,238 |
| token counters | `event_msg/token_count` and `token_usage_record`: usage and rate-limit state after each turn | 642.1 MiB | 1.89 % | 775,923 |
| tool calls | the name and the arguments | 542.8 MiB | 1.60 % | 358,174 |
| envelope | timestamp, ordinal, type and metadata of each line | 503.1 MiB | 1.48 % | |
| context of a turn | `turn_context`, `world_state`, `session_meta`, the instructions given at the start | 346.7 MiB | 1.02 % | 53,161 |
| **said text** | **what the index holds** | **212.2 MiB** | **0.63 %** | **272,678** |
| messages between agents | `agent_message` and the inter-agent metadata | 117.4 MiB | 0.35 % | 119,094 |
| other events | | 76.7 MiB | 0.23 % | 57,816 |
| other | | 7.6 MiB | 0.02 % | 493 |

The said text counts 212.2 MiB by the bytes of the JSON and 197.5 MiB by the rule of the host.

### 5.5 agy: a database, not a log

agy keeps one SQLite database for each conversation, `conversations/<id>.db`, with a page size of 32 KiB and, while the program writes, a write-ahead log beside it. It is 42.22 GiB over 2,089 conversations in the archive, 0.06 % of it what was said. The host reads it itself (`lico-agy-store`), read-only, without an SQLite library and without the program, and takes from it only the words (below). A database holds seven tables; the program documents none of them, so what follows is what the code reads and what the measure shows.

| Table | What it holds | Rows in the archive |
|---|---|---:|
| `steps` | one row for each step of the conversation: its number `idx`, its type `step_type`, a status, a flag, a format number and the blobs `metadata`, `error_details`, `permissions`, `task_details`, `render_info` and `step_payload`. The host reads `step_type` of every step and `step_payload` of the steps of type 14 and 15 only | 460,363 |
| `gen_metadata` | a number `idx`, a blob `data` and a `size` | 141,688 |
| `executor_metadata` | a number and a blob `data` | 15,862 |
| `trajectory_metadata_blob` | one blob for each conversation | 2,089 |
| `trajectory_meta` | two ids and two numbers of the conversation; one row in the database that was looked into | |
| `parent_references`, `battle_mode_infos` | a number and a blob; empty in the database that was looked into | |

What a step says, for the host: a step of type 14 is the words of the person, a step of type 15 the words of the program; every other type (a tool, a plan, a change of state) says nothing. A payload is a protocol buffer message and the words are at fixed paths of it: for type 14 the path 19, 2 (else 19, 3, 1), for type 15 the path 20, 8 (else 20, 1), and the time at 5, 1, 1. The one-line note that the host gives the program with its first prompt (`M25-P39`) is cut out of the words of the person. A step of type 14 or 15 with no text at those paths says nothing: of the 147,160 steps of these two types, 20,104 hold words by this rule.

The census of the 2,089 databases by the family of every byte (the families add up to the file size; the gap is 0):

| Part | Size | Share of the 42.22 GiB | Items |
|---|---:|---:|---:|
| `step_payload` of the steps of type 132 | 18,802.9 MiB | 43.50 % | 284,262 |
| `gen_metadata.data` | 17,376.9 MiB | 40.20 % | 141,688 |
| SQLite's own structure: pages, row headers, integer columns, indexes, free pages | 5,047.7 MiB | 11.68 % | |
| `executor_metadata.data` | 772.6 MiB | 1.79 % | 15,862 |
| the other columns of `steps` (`metadata`, `render_info`, `task_details`, `error_details`) | 580.3 MiB | 1.34 % | 534,000 |
| **`step_payload` of type 15: the words of the program, and what is kept with them** | **380.7 MiB** | **0.88 %** | **140,588** |
| `step_payload` of the other types | 174.1 MiB | 0.40 % | 28,941 |
| the trajectory tables | 63.2 MiB | 0.15 % | 8,356 |
| **`step_payload` of type 14: the words of the person, and what is kept with them** | **30.7 MiB** | **0.07 %** | **6,572** |

The words themselves are 26.7 MiB: 6.5 % of the 411.4 MiB of the payloads of the steps of type 14 and 15, the rest of a payload being other fields of the step that the host does not read. Two parts, the payloads of the steps of type 132 and `gen_metadata`, are 83.7 % of the bytes of the databases. The code does not name the steps of type 132 and does not read them.

What the two big parts hold. To see this without reading any text, a read-only script classified the leaves of each blob by their shape: a PNG, JPEG, GIF or WEBP picture by its first bytes, text by being valid UTF-8 with next to no control character, a nested message by parsing it, anything else as other bytes. It counted bytes and printed no value. It ran over 119 databases chosen in proportion to their bytes (those that hold the bytes at the points 1/240, 3/240, ... of the cumulative size in the order of size; one that covers several points is counted once): 6.24 GiB, 15 % of the bytes. The parts it looked at are 3,868 MiB of them:

| Part (in the sample) | Bytes | Pictures (PNG, JPEG) | Text | Message framing | Other bytes |
|---|---:|---:|---:|---:|---:|
| `step_payload`, type 132 | 1,920.5 MiB | 64.6 % | 30.9 % | 2.5 % | 2.0 % |
| `gen_metadata.data` | 1,301.3 MiB | 91.2 % | 5.0 % | 1.0 % | 2.8 % |
| `executor_metadata.data` | 393.1 MiB | 0 | 91.7 % | 4.9 % | 3.4 % |
| `steps.metadata` | 124.7 MiB | 0 | 56.2 % | 20.4 % | 23.4 % |
| `step_payload`, type 15 | 78.6 MiB | 0 | 63.5 % | 12.6 % | 23.9 % |
| `step_payload`, other types | 44.7 MiB | 0 | 87.7 % | 6.3 % | 6.0 % |
| `step_payload`, type 14 | 5.2 MiB | 15.7 % | 60.8 % | 13.3 % | 10.2 % |
| all of the above | 3,868.2 MiB | 62.8 % | 30.5 % | 3.1 % | 3.6 % |

Read it as follows. The big parts of an agy database are mostly pictures: PNG and JPEG blobs, 62.8 % of the bytes looked at. The PNG bytes of the payloads of type 132 (1,163.4 MiB) and of `gen_metadata` (1,163.5 MiB) are almost the same size, which fits that each picture is kept twice, once in a step and once in the metadata that goes with a call to the model (an inference from the sizes, not a reading of the program's format). The text that is not said (30.5 %) is text in the parts the host does not read: the payloads of other steps, the metadata of the executor and of the steps. The person's own steps hold some pictures too (15.7 % of their payloads), pictures the person attached.

The limits of this sample, which is not the census: it holds 15 % of the bytes and the biggest databases, which are the likeliest to be full of pictures, are in it once each and not in proportion; and the parts it looked at are 60.5 % of the bytes of the sampled databases (SQLite's own structure and the columns it did not look at are the rest, where in the census they are 12 %). So the shares say what kind of thing the big parts are, not their exact share of the 42.22 GiB. The census figures above are exact; this table is not.

### 5.6 What is in the index and what is not

| Data | In the conversation index | Why |
|---|---|---|
| the sayings of the person and of the agent | yes, the newest 7 MiB of each conversation; of a record over 64 MiB the newest 7 MiB of each of its pieces of 32 MiB (the newest pieces first, 16 MiB of folded text in all) | it is what a Bot is asked about: where was something said |
| the title of a conversation | no, it is judged apart for every conversation from the Chats list | it is short, always known, and a Skip does not hide a title |
| tool results and tool output | no | 16 to 19 % of the bytes of a Claude or Codex conversation (42 % of a Claude sub-agent log): what a tool returned, such as file contents and command output, which are in the folder's files or were transient; they may hold secrets that the redaction of a saying was not made for |
| tool calls (the commands run, the files edited) | no | 1.6 to 2.1 % of the bytes; they say what was done, not what was said |
| reasoning | no | it is not said to the person; in Codex it is mostly encrypted |
| attachments, instructions, skill lists, system prompts, hook output | no | text the program loaded into the model's context or that a hook printed, often the same in every turn or every conversation; it says what the program was told, not what the person and the agent said |
| API request records, token counters, ids, times, envelope | no | copies of the context and bookkeeping of the program; the times of the sayings come from the record's own lines |
| images and pictures | no | pictures (base64 in Claude and Codex, PNG and JPEG blobs in agy) |
| the agy parts other than the words (step payloads of types other than 14 and 15, `gen_metadata`, `executor_metadata`, trajectory records) | no | 84 % of the bytes of an agy database are two parts, which in the sample of section 5.5 are mostly pictures |

What could be added if a use for it were found, each as its own decision and none planned: an index of the tool calls (what command was run), an index of the tool output with a redaction made for it, a reading of the end of a long record without reading its beginning (section 12).

## 6. Outputs

### 6.1 The reply of `bot.find`

The reply is one JSON object:

| Key | Value |
|---|---|
| `bot` | the id of the Bot (12 hexadecimal digits) |
| `dir` | the folder of the Bot |
| `words` | the words of the query as searched: folded, distinct, at most 8 |
| `cut` | a list of lines that say what was left out, e.g. `files: time`, `chats: time`, `chats: budget`, `chats: busy`, `chats: list`, `chats: the newest 40 were read, the older ones by title only`, `chats: 2 long records that the index names were left unread, the budget or the time of this call for such records was used up` |
| `text` | what a program reads (below), at most 48 KiB (`TEXT_MAX`); a longer text is cut at a whole character and ends with `(cut: the answer is longer than it may be)` |
| `files`, `commits`, `chats` | the number of hits shown of each place; `null` for a place that was not asked for. `commits` is 0 also when the folder is no git repository or git could not be run (the `text` then says the commits were not looked at) |
| `index` | how the files index stood, an object (section 6.3), or `null` when the files were not asked for or the host keeps no index |
| `history` | how the conversation index stood, an object (section 6.3), or `null` when the conversations were not asked for or the host keeps no index |

The `text`, line by line (a line is present only when its place was looked at):

```
find: <words> in lico://bot/<id> (<folder>)
files: H of M that hold every word (S read, K passed over)
index: <note of the files index>
  <path>:<line>: <the line, at most 200 characters>
  <path> (in the path)
commits: N
  <hash> <YYYY-MM-DD HH:MM> <subject>
commits: not looked at (this folder is no git repository, or git could not be run)
chats: H of M that hold every word (L looked at, R read, P could not be read[, N ruled out by the index][, T too long to read][, G of them long records read in depth][, S long records left unread][, Q pieces of long records left unread])
history: <note of the conversation index>
  <handle> <YYYY-MM-DD HH:MM> "<title>" - <person|agent>: <the saying around the first word>
no evidence: nothing in the places looked at holds every word of the query
limits: <the lines of cut, joined by "; ">
```

`H` is the hits shown (at most `limit`), `M` how many there were. The two `commits` lines are the alternatives: the second is said when the commits could not be looked at. A file hit shows at most 3 lines (`LINES_PER_FILE`), the ones that hold the most of the words, in the order of the file, each cut to 200 characters; a file that holds the words only in its path is shown as `(in the path)`. A conversation hit is shown with its newest saying that holds every word (cut to 200 characters), or with no saying when its title held them; its title is shown to 80 characters, with a double quote made a single one. In the `chats:` line `L` is the number of conversations looked at, `R` how many of them were read, `P` how many could not be read (the reader refused the record), `N` how many the index ruled out and so were not read, and `T` how many the index knows to be longer than a search opens and so were not tried; the last two terms are present only when they are not 0. `G` counts the long records read in depth, `S` those left unread because the budget paid for none of their named pieces, and `Q` (0.9.33, present only when not 0) the pieces of long records that the index named and the budget of the call could not pay for, in a record that was read in the others. Everything shown has been redacted. The time is the host's own zone. `no evidence` is said in words when there is no hit in any of the places asked for.

File hits are in the order: the more of the words are in the path, the earlier; then the more lines of the file that hold a word; then the path in alphabetical order. A file holds the words when the lines and the path together hold all of them (the words may lie in different lines). Commits are in the order `git log` gives, the newest first. Conversation hits are in the order of the Chats list, the newest first.

### 6.2 Errors

`bad_request`, `unknown_bot`, `folder_missing`, `busy`, `settings_failed` (section 4.1). A search that ran out of time is not an error: the answer has `cut` lines and says what it did reach.

### 6.3 The note of an index

Both indexes say how they stood in each search, as the object in the reply and as one line in the text.

| Key | Files index (`index`) | Conversation index (`history`) |
|---|---|---|
| `state` | `none`, `building`, `fresh`, `partial` | the same |
| `covered` | files of this search that the index covers | conversations of the Bot's folder that the index holds |
| `uncovered` | files it does not cover (all read) | conversations it does not hold (read as before) |
| `unread` | covered files not read because they cannot hold every word | held conversations not read because they cannot hold every word |
| `unusable` | segments that could not be used (missing, cut or changed); their files were read | units that could not be used; their conversations were read as before |
| `late` | | units not used by the call, because half of its time had gone (the narrowing has the first half) or because fewer than nine tenths of their pages were in the page cache (section 8.6); their conversations were read as before |
| `failed` | why the last build ended without an index, or `null` | the same |

The states: `none` there is no index (every file or conversation was read as before); `building` a build runs, or this search started one; `fresh` the index covers everything of this search; `partial` it covers some and the rest was read.

The lines, with the numbers filled in:

```
index:   fresh (120 files in it, 117 of them not read, 0 not in it)
index:   none (every file was read)
history: fresh (120 conversations in it, 117 of them not read, 0 not in it)
history: none (no conversation of this folder is in it)
```

then, in this order and only when true: `; N parts of it could not be used` (files) or `; N of its parts could not be used` (conversations), `; N of its parts were not reached in time` (conversations), `; the last build ended with <reason>`. The reasons are short codes: `cancelled`, `settings_failed`, `root_not_plain`, `corrupt`, `alloc_failed`, `map_failed`, `text_too_long`, `handle_not_plain`, `reserved_byte`.

### 6.4 The reply of `find.words`

The request is `{"op": "find.words", "query": "<words>", "limit": N, "after": "<name>", "sorts": ["main", "between", "sub"]}`. The query follows section 4.2 (one to eight words, at most 200 characters, each word at most 64). `limit` is 1 to 30 (`MAX_LIMIT`) and 10 when it is left out (`DEFAULT_LIMIT`). `after` is the name of the conversation that ended the page before (a name is `program:id`, or `program:id@account` for a conversation of an account of Lico); the page asked for starts after it in the list below, and a name that is not in the list any more is the error `record_not_found`. `sorts` (since 0.11.0) names whose sayings are looked at, each sort once, in any order: `main` (the person and an agent), `between` (agents among each other) and `sub` (a sub-agent); without it all three. It is not sent together with `ssh_host`: another computer does not know the sorts.

The list (since 0.11.0) is every conversation of this machine: those of the Chats list, those of agy that nobody typed at its own prompt, those whose record is gone, and those of sub-agents. **Its order**: first the conversations of the person and of agents among each other, by the time they were last written, the newest first; after all of them those of sub-agents, by time again. So a newer sub-agent stands after an older main conversation, and `hits` is newest first only within each of the two parts. A search for `sub` alone has only the second part, one without `sub` only the first.

What was said comes from the store of the host (`said/` in the state folder, the component `lico-said`, `components/said/SPEC.md`), which the host fills from the records while their programs write them and which keeps what was said when a record is gone. A conversation whose record the store has to its end, one in which it finds the words, and one of which only the store has anything left are answered from it, and no record is opened. Only of the others (the store is still being filled, or could not be looked through in time) the record is read, as section 8.5 says, narrowed by the conversation index where there still is one. A host with a store makes that index no more, and removes it when the store has every record; a host with none (`LICO_SAID=off`, or a store that cannot be opened) searches the Chats list with the index as before 0.11.0. `bot.find` asks the same store for the conversations of its folder.

The judge is the one of section 8.3 with the folder in the head; a title counts for the sort of its conversation, by who began it. The call takes at most 8 seconds (`TIME` of `find_words.rs`; a call of `bot.find` takes 3). It shares the two searches at once (`FINDERS`) and the two readers at once (`READERS`) with `bot.find`, so a third call at once answers `busy`.

The search runs on a thread of its own, as that of `bot.find` does, and the call waits for it until its deadline and 100 milliseconds more: a read of a record that a cold disk does not give back is in the kernel and cannot be called back at a deadline that is looked at between reads (the real archive showed it: a first call that took 45 seconds, 8 conversations read), so when the thread has not answered then, the call answers with what a search that had ended at once would say: no hit, `looked` 0, no `next`, the line `chats: time` in `cut` and the text `no evidence yet: the search ended before the end of the list`; the thread keeps its place of the two readers until its read ends, so a call made at once after it may answer `busy`.

The reply is an object:

| Key | Meaning |
|---|---|
| `words` | the words searched for, as folded |
| `hits` | at most `limit` hits in the order of the list (newest first, those of sub-agents after all others): `handle`, `program`, `at` (the time the conversation was last written, in seconds since the epoch), `title`, `folder` (the folder it was held in, redacted, at most 200 characters; none when unknown; of a sub-agent the folder of its `parent`, where that is known), `account`, `session` (the session of Lico that holds it, also when its record is gone, or none), `said` (the saying around the first word, or none when the head, the title with the folder, held every word) and, since 0.11.0, the four fields below |
| `hits[].sort` | `main`, `between` or `sub`: of the saying that is shown, or of the title when that held the words |
| `hits[].gone` | the record of the conversation is gone, and only what was said in it is kept |
| `hits[].parent` | of a sub-agent the conversation at the root of those that started it, by its name: the one a person can go on with; none when it is not known, and for every other conversation |
| `hits[].parent_gone` | the record of that one is gone too |
| `hits[].context` | since 0.11.0, only where a session of this host held the conversation and it is known: the context of the session it was, `number`, `program` and `models` (those that answered in it), and `first` when more than one context was in it; of a sub-agent the context it worked for |
| `matched` | how many of the conversations looked at held every word |
| `looked` | how many conversations were looked at |
| `unreadable` | how many of them have a record that could not be read |
| `next` | the name to ask the next page with: the last hit of this page when there are more hits than the page holds, or the last conversation looked at when the time, or the budget of the call for long records (section 8.5), ended the page before the end of the list; none when this is the last page |
| `cut` | the lines of what was left out, as in section 6.1 |
| `history` | the note of the conversation index (section 6.3) |
| `text` | the same as lines: `find: <words>`, the `chats:` line, the `history:` line, the hits as in section 6.1 with the folder of each and, where it applies, `[between agents]` or `[sub-agent]` and `[its record is gone]`, `[context #23, Claude, claude-opus-5-6]` where `hits[].context` is known, `no evidence: no conversation of this machine holds every word`, `limits: <cut>`, and, when a page follows, `next page: --after <next>` as its last line (since 0.10.8) |

Errors: `bad_request` (no word, too many, too long; an empty `sorts`, one with another word or the same word twice, or one together with `ssh_host`), `busy` (also for a page after a conversation that only the store knows, while the store is being opened), `record_not_found`. A search that ran out of time, or of the budget for long records, is not an error: `cut` says it (`chats: time`, `chats: budget`) and `next` names where to go on.

The command is `lico find WORDS [--sort main|between|sub] [--limit N] [--after NAME] [--ssh-host HOST]` (`--sort` may be given more than once); it prints `text`, whose last line, when there is a next page, gives the `--after` to ask it with (`next page: --after PLACE`; until 0.10.7 this paragraph said so and no such line was printed). With `ssh_host` (`--ssh-host`, since 0.10.2) the operation does not ask the index of this machine: the words are searched on that computer, in the Local LLM chats kept in its home and, since 0.10.8, in the Claude and Codex conversations written there under the accounts of that computer this host knows (`lico-ssh`, `ssh_kept_find`: no index there, the three kinds of record are one list, the newest first, read at each call within 3 s and 64 MiB; the words and the names of the accounts go on the standard input), what comes back is judged again by the judge of this section after the values of secrets are hidden (and what a program wrote on the side of the person is no saying, as in the lists of this machine), and the answer has the same shape, without the four fields of 0.11.0, with `ssh_host` on the answer and on each hit: the program `local` and the handle `local:NAME`, or the program `claude` or `codex`, the handle `PROGRAM:SESSION@ACCOUNT` and the fields `account` and `session`. `next` there is the place the far end stopped at: the key of a record (`local:NAME`, `claude:ID@ACCOUNT`, `codex:ID@ACCOUNT`) or `KEY+BYTE`, the byte inside a record too long for one call, so the page that follows goes on inside it. The operation is on the person's own connection (the socket of the host and the command line): the tool `bot` has no action for it, so no program in a Bot's place can ask it, and the bar of a Bot's tools stays what 0.9.30 made it.

The window shows it. The sixth button of the bar, a magnifying glass, opens the screen "Search words": one input line for the words, Enter asks (the window waits at most 10 seconds), and the conversations found are listed six to a page, each with the time, the program and the title, then the folder it was held in (the end of a long path), then, when only a saying held the words, the saying in quotes. The first line is the choice of the sort (all, main, between agents, sub-agents; not for another computer): a click on it, or Left and Right while the keys are not on the input line, asks the same words again for another sort; while the host is asked the window only remembers the choice, and asks once more, for the last one, when the answer came. Down and Up choose a hit, Enter or a click on it opens it as a click on its card in Chats does (a conversation that is open in Lico is switched to; any other is resumed in its folder). A sub-agent opens the conversation that started it (`parent`), also when its own record is gone. One whose record is gone is only shown, in the tab of the `session` that holds it, and nothing is resumed; without such a session, or for a sub-agent whose `parent` is gone or not known, the screen says under the hit why it cannot be opened. Page Down or the line `More` shows the next page and Page Up or the line `Back` the one before, a letter typed, a text pasted or written by an input method, Space, Backspace, Delete, Home, End and a press of the mouse in the input line take the keys back to the input line, and Esc or the same button closes the screen. A refusal of the host is a sentence on the screen, never a code.

## 7. Stored data

All of it is in the state folder. The folders are made with mode 0700 and the files with 0600, written to a temporary name, synced and renamed. An index file is never changed after it is written; a manifest is replaced whole.

### 7.1 Files index (`bot_index/<id>/`)

| File | Content |
|---|---|
| `manifest` | plain text, see below |
| `s<stamp>k<n>.fm` | one segment: an FM-index of up to about 4 MiB of text; names are `s`, lower case letters and digits, `.fm` |

```
lico-bot-index 1
root <folder>
built <seconds since the epoch>
left <files left out>
segment <name> <bytes> <checksum, 16 hexadecimal digits> <documents>
d <size> <mtime ns> <path from the folder>
  ... one `d` line per document, in the order the segment has them ...
end <segments> <documents>
```

A manifest is accepted only when it is exactly what the writer makes: the lines in their order, every count as it says, every path told once and below the folder, every name of the shape above, at most 100,000 documents, 64 segments and 32 MiB. A hand-edited one is refused the same way. A refused manifest is no manifest: the files are read.

### 7.2 Conversation index (`hist_index/`)

| File | Content |
|---|---|
| `manifest` | plain text, see below |
| `u<stamp>k<n>.fm` | one unit: an FM-index of 32 MiB of said text (a unit may pass it by one conversation) |
| `open.txt` | the texts of the open unit (the last one, still filling), so that a build reads again only the conversations that are new or changed |

```
lico-hist-index 3
built <seconds since the epoch>
left <conversations left out>
unit <name> <bytes> <checksum, 16 hexadecimal digits> sealed|open <documents>
d t|b|l|p<k>/<n>|P<k>/<n> <record size> <record mtime ns> <handle>
  ... one `d` line per conversation, or per piece of one: `t` has its text in the unit, `b` is Big (no text), `l` is Long (no text; the record is over the bound the build opens), `p<k>/<n>` is piece k of the n pieces of a long record (its text is in the unit), `P<k>/<n>` the same piece with no text (it said too much: it is never ruled out) ...
end <units> <documents>
```

At most 1,024 units, 2,000,000 documents, 64 MiB. The pieces of one record are consecutive documents of one unit, from piece 0 to piece n-1, with the same number n and the same record size and time (so the same handle); a piece after the first is not a conversation of the list, and the conversation is covered at its piece 0. A manifest is accepted only when it is exactly what the writer makes (an index of 0.9.32, whose first line is `lico-hist-index 2`, is refused as a whole and made again once, by the build that every start makes): the lines in their order, every count as it says (the `d` lines of a unit follow its `unit` line at once and are as many as it says, a count is looked at before a place is made for it, so a count that is too large is refused whatever the file holds, and the counts add up to the `end` line), every unit name of the shape `u<lower-case letters and digits>.fm` (the writer's `u<stamp>k<n>.fm` is one) of at most 40 bytes, so that no folder can be in it, and told once, at most one open unit and that the last. A hand-edited one is refused the same way, and a refused manifest is no manifest: every conversation is read as before. Units are filled oldest conversation first. A unit that reaches its size is sealed and never changes; the rest go to the one open unit, which a build makes again from `open.txt`. A conversation that changed after its unit was sealed is put in the open unit whole; the old entry stays where it is and never matches again, because its size and time are not the record's now (dead entries are not compacted).

`open.txt` is, line by line and byte by byte:

```
lico-hist-text 1
unit <name of the open unit> <number of its documents>
<length>
<the text: exactly <length> bytes>      (once for each document, in the order of the `d` lines of the unit;
...                                       a `Big`, a `Long` or a `P` piece has length 0 and no text)
sum <16 hexadecimal digits>             (the checksum of every byte before this line)
```

It is at most 64 MiB (two units of text). It is refused when the checksum fails, when it is not the open unit's (its name, or a number of texts that is not the number of documents), when a `Big`, a `Long` or a `P` document has a text, or when bytes are left over.

### 7.3 The FM-index file (`components/fmindex/`)

One file per segment or unit, little-endian, in this order:

| Part | Size | Content |
|---|---|---|
| magic | 8 bytes | `LICOFM1` and a newline |
| header | seven 32-bit numbers | the version (1); the length of the text; the shift that gives the distance between two counts (10, that is 1,024); the distance between two kept positions (32); the number of different bytes; the number of documents; the number of kept rows |
| the different bytes | one byte each, rising | which byte values the text has |
| table of counts | 257 numbers | how many bytes of the text are smaller than each byte value |
| transform | one byte for each position of the text | the Burrows-Wheeler transform of the text |
| counts | one number for each different byte at every 1,024th position | how many times the byte is in the transform before that position |
| marks | one bit for each row of the transform | whether the row is kept |
| kept rows | one number each | the rows that are kept: those whose suffix begins at a multiple of 32 |
| kept positions | one number each | where in the text the suffix of each kept row begins |
| starts | one number for each document | where in the text each document begins |
| checksum | 8 bytes | of all the bytes before it |

The numbers are 32 bits, so the text of one index is shorter than 2 GiB. The count of a word is a backward search of its bytes in the transform. Where one place of it lies in the text is found by walking back, one byte at a time, to a kept row (at most 31 steps), and the document that holds the place by a binary search of the starts.

The text of an index is its documents, each followed by the byte `0xFF`, then one `0x00`. A document therefore holds neither byte (valid UTF-8 has neither); a NUL in a text is made a newline before it is put in, which no word can match. A word is never found across two documents, because it holds no `0xFF`.

A segment of the files index is read whole into memory when a search needs it, checked (its length and checksum against the manifest, then every field of its header and the order of its arrays) and let go of before the next segment is taken. A unit of the conversation index is mapped (section 8.6) and checked whole once for each process, and answers from the mapping. A file that fails any check is refused by name (`corrupt`, `version`) and never answers. The index is about 2.0 times the size of its text.

An index file holds the folded and redacted text in a form that can be turned back into the text (that is what an FM-index is). Its files are as private as the said text itself, redacted: they hold no more than a search could show and the owner's own record already holds, and they are kept at mode 0600 in a folder of mode 0700.

## 8. Behaviour

### 8.1 The invariant

For a query with words w1..wk and a document d, the index rules d out only when some wi is not in the text of d. The text of d is exactly what the judge matches (section 8.3). A document that is ruled out therefore holds no hit, and every other document is read and judged as without the index. For the files this makes the answer equal. For the conversations the index text of a conversation reaches back 7 MiB of its newest sayings (of a record over 64 MiB, 7 MiB of each of its pieces), the plain read 256 KiB, so whatever the plain read can see the index text holds too; a conversation the index names (Deep) is read as far as the 7 MiB, which finds a hit that the plain search would not look at (it reads the newest 40 conversations only). The tests make the answer of a search with the index equal to a model of the rule on random texts, conversation for conversation.

What keeps the invariant true when the world moves: a document is covered only when its stamp is the one the index was made from; a unit that is cut, changed, missing or from another layout is refused by its checks and covers nothing; a deadline that passes leaves everything in.

### 8.2 Words in an index

A query word is looked up as a substring in the whole text of a segment or unit: its places are counted (a backward search), and the places that are to be used are walked back to their documents (at most 16,384 places per word, `MAX_ROWS`).

Files index, one segment at a time: ONE word narrows the segment, the pivot, which is the word with the fewest places in the text plus files whose path holds it. When the pivot has more than 16,384 places, or the walk back is not whole, every file of the segment is kept. Otherwise the files that hold the pivot in their text or in their path are kept and the other files of the segment are ruled out (the path is counted because a file whose path holds a word and whose text does not can still be a hit, section 8.3).

Conversation index, one unit at a time: the words are ordered by their number of places in the unit, then alphabetically, and the rarest are used, up to three (`NARROW_WORDS`), the sets of documents they give being intersected. A word with no place in the unit rules out every conversation of it. A word with more than 16,384 places ends the use of words (the later ones have more), and a word whose walk back is not whole is passed over. When no word could be used, the unit is kept whole (counted as `common`). A `Big` or a `Long` conversation is kept whatever the sets say; the pieces of a long record are narrowed one by one: a piece the sets do not hold is ruled out, a piece with no text (`P`) is kept, and the conversation is ruled out when none of its pieces is kept. A conversation that is kept, has its text in the unit (`t`), and is in a unit that told words apart is named (`likely`), which gives a plain one the way `Deep` (section 8.5); a long record keeps the pieces that were not ruled out, and they are what a search reads (`Huge`).

### 8.3 Fold, redact, what the judge matches

`fold` is the lower case of each character, one for one; ASCII takes a quick way. `redact` works on a text line by line: where a word that names a secret (`secret`, `token`, `password`, `passwd`, `passphrase`, `apikey`, `api_key`, `api-key`, `credential`, `private_key`, `access_key`) is followed, after the rest of the name, quotes and blanks, by `=` or `:`, the rest of that line becomes `<hidden>`; a private key block (a line with `-----BEGIN` and `PRIVATE KEY`, up to the line that ends the block or at most 200 lines) becomes one line `<private key hidden>`. What cannot be shown is not matched, so a query cannot be used to ask whether a file or a conversation holds a given password. The same redaction runs on the text of a hit before it is shown.

The text of a file in the index is `corpus_text` (4.3). The text of a conversation is the folded, redacted sayings, each followed by a newline (a NUL becomes a newline). The head of a conversation is its title. In the search of the whole machine (`find.words`, 0.9.33) the head is the title and the folder the conversation was held in (redacted as a path is, and folded) as two lines of one text, so that a word of the path and a word of the title may be typed together and `17_lico` finds the conversations held in that folder; a conversation whose head holds every word is a hit with no saying. A Bot's search does not add the folder: every conversation it looks at is in the Bot's folder, and its path would hold any word of the Bot's address. The judge of a conversation (`said_with`) takes its newest saying whose redacted text holds all words; the judge of a file (`bot_find::look`) takes the lines.

### 8.4 When an index is built

The conversation index is built only in a host without a store of what was said (section 6.4); one with a store asks the index that is there until it has read every record once, and then removes it. The files index is built in every host.

| Rule | Value | Where |
|---|---|---|
| no index and something to index | build | files: at least one file in the list; conversations: at least one conversation of the machine that has a stamp |
| enough that is new | the number not covered, minus those a build had to leave out, is at least `min_new` (32); for the files index also at least a twentieth of the documents in the index | `wants_build` of each |
| something new and the index is old | at least one new and the index is `age` old (3,600 s) | |
| a part could not be used | at least one segment (files) or one unit that holds conversations of the folder (conversations) unusable | |
| spacing | not twice within 5 minutes for the same Bot (files) or the same state folder (conversations), counted from the start of the attempt | `spacing` |
| one at a time | files: one build in the whole host, whichever Bot it is for; conversations: one build per state folder | |

The numbers of the conversation index are those of the whole machine (every conversation of the Chats list that can be indexed), not of the folder of the Bot that asked: the index is one for all Bots.

A search never waits for a build. It starts one on a thread of its own at the lowest priority (nice 19) and goes on with what it has: the thread is `bot-index` for the files and `bot-hist-index` for the conversations. A build of the files index is cancelled when its Bot is let go, and checks for cancellation before each file and before the manifest is written. A build of the conversation index is never cancelled: it has one for all Bots, and it ends by opening each unit once (the warm-up, below).

A build: it first sweeps the files the manifest does not name (what an earlier build left, and the files of the manifest before the last one: a search may be using those until now); lists the candidates; reads each one that is new or changed (files: young ones are left; conversations: young ones, busy ones and ones that changed while read are left, and counted); packs them oldest first; writes the segments or units, then the manifest, last, by a rename. A build that does not end changes nothing a search sees. When nothing is new, no unit is changed and only the time of the manifest moves.

The sealed units of the conversation index are kept as they are while they are whole. A unit that cannot be used (missing, cut, changed) is made again by reading its conversations.

### 8.5 How a conversation search runs

Before these steps, since 0.11.0, the store of what was said is asked (section 6.4). What it answers for is not read again; the steps are for the other conversations, and for all of them in a host without a store.

1. `listed`: the Chats list of the machine, newest first; remote and deleted conversations are dropped.
2. The conversations held in the Bot's folder or below it (by whole names: `/a/bc` is not inside `/a/b`).
3. The stamp of every conversation of the list (not only the Bot's own: the build decisions are for the whole machine).
4. `plan`: the units that hold the Bot's conversations are asked for the words (a unit is opened once per process, queried, and its pages let go of at once; the narrowing has the first half of the call's time, then the units it did not reach keep their conversations in); each conversation gets a way.
5. `search_chats`, newest first, the conversations of the Bot only.
6. After it: a build is started when `plan` says so; a thread `bot-hist-warm` brings every unit into memory and opens it when a search could not use them (the deadline, or pages not in memory).

The ways:

| Way | When | What the search does |
|---|---|---|
| `Skip` | a unit holds it and rules it out | does not read it; counts it in `N ruled out by the index`; its title is still judged |
| `Deep` | a unit holds it with its text and names it | reads it up to 7 MiB of the newest sayings, within the deadline, not counted against the 40 |
| `Long` | a unit holds it as `Long` (its record is over `BIG_FILE`), or as pieces in a unit that could not tell words apart (nothing names its pieces), and does not rule it out | does not try it; counts it in `T too long to read`, which takes none of the 40; its title is still judged |
| `Huge` | a unit holds it as pieces and names some of them: its record is over the bound a search opens | reads those pieces of the record and no others (a seek to the piece for a Claude file or a plain rollout, a decode up to it for a compressed one), newest piece first, the newest 7 MiB of the sayings of each (as `Deep`), inside the budget of the call (below), and judges what was said in them together as one conversation; counts it in `G of them long records read in depth`, not against the 40 |
| `Spent` | the same, and the budget of the call pays for none of the named pieces | does not read it; counts it in `S long records left unread` and says so in `cut`; its title is still judged; in a page of the search of the whole machine it ends the page (below) |
| `Plain` | everything else: not held, `Big`, a unit with no word it can tell, a unit unusable or not reached, no index | the old rule: the newest 40 of these are read, the newest 256 KiB each; the older are judged by title only and counted |

The budget of long records: the conversations that are named by pieces are taken newest first, and inside one the named pieces newest first; each piece costs its bytes (`PIECE_BYTES`; a Codex rollout `CODEX_WEIGHT` times that, and for piece k of it a quarter of the k pieces decoded before it, which are thrown away) and takes that much off the budget `HUGE_BYTES` of the call; a piece that does not fit is left, and a cheaper one after it may still fit; a conversation none of whose named pieces fit is `Spent`, and a conversation some of whose pieces were left says `P pieces of long records left unread` in the `chats:` line and in `cut`. A record that is ruled out costs nothing. In the search of the whole machine (`find.words`) a page does not leave such a record behind for good: it ends before the first long record that the budget could not pay for in full (a `Spent` one, or one some of whose pieces were left), unless that record is the first of the page or its title holds every word; the line `chats: budget` is in `cut`, the record is not counted as looked at, and `next` names the conversation before it, so that the page that follows starts at that record with a budget of its own. Every record is reached by pages in that way, at the cost of a page for each 256 MiB of pieces read (the real archive showed the need: a word said in a record of a gigabyte and in ten other long conversations was never found, because the budget of every call was spent on the newer ones and the pages went on after them); the first record of a page is read as far as the budget goes, and a record that needs more than a budget of its own has its other pieces left, counted and said as before. The search of a Bot has no page to go on from and leaves such records, counted, as before. A read of any record ends at the deadline of the call (the reader of a record looks at it for every 64 KiB it reads, `components/records/src/until.rs`): a long record that was not read to its end is counted as left unread, like one the budget could not pay for; any other record that was being read is not counted as looked at; and the search ends there with the answer it has (`chats: time`). Without that a record of a gigabyte, read as a stream at about 140 MiB a second, outlasted the call, and so did a plain or deep read of a record of tens of megabytes that was under way when the time came: the call waits 100 milliseconds for its thread after the deadline and then answers with nothing (the real archive showed it: about one search in three), and the thread kept one of the two readers busy until it ended. The budget is what keeps the reads of a call near the time it has. A piece is read for the newest 7 MiB of what was said in it (`READ_BYTES`), as any conversation is read in depth; what was said earlier in a piece that said more than that is not found in it, and the piece has no text in the index either (`P`), so it is read whenever it is wanted and never ruled out.

### 8.6 Memory and processes

A unit of the conversation index is a file of some 64 MiB that is never written after it is made. It is mapped as a private read-only mapping (`mmap` with `PROT_READ` and `MAP_PRIVATE`), with the advice `MADV_RANDOM` (a search jumps about the file, so the system does not read ahead). After each use the pages are let go of by this process (`MADV_DONTNEED`); the page cache keeps them while there is room, so the next search finds them there and the share of the host stays small. A unit is opened (mapped and checked whole) once for each process; its key is the directory, name, size, checksum and number of documents, so a unit that is replaced is opened again. The segments of the files index are small (about 8 MiB) and are not mapped: they are read whole and let go of.

Before a search uses a unit it asks the system (`mincore`) how many of the unit's pages are in the page cache; a unit with fewer than nine tenths of them is not touched and is counted `late`. The reason is measured: a page that is not in memory is a read of the disk, 6 to 8 ms on the rotating disk of the machine where this was measured, a search of one word touches hundreds of pages, and the advice `MADV_RANDOM` turns read-ahead off, so a search that met a cold index waited on page faults for more than its 3 seconds (a thread in uninterruptible wait for the page, with no processor time) and held one of the two readers while it did. The warming thread reads the file of such a unit in order, 1 MiB at a time (some 230 MiB/s on that disk, against some 4 MiB/s page by page), then opens it (checks it whole, once for the process); the build does the same for the units of the index that it keeps. The index never answers, so a search that left a cold unit out answers as the plain search does, and says it in the line `chats:` (`N of its parts were not reached in time`).

Measured on 2026-12-02 on this machine, in a scratch folder and not in the state folder of a host: a build of one unit of 32 MiB of text took 2.4 s and 196 MiB at its peak; the count of a word in a unit took 11 microseconds at the median and 26 at the 95th percentile.

Concurrency: at most 2 searches at once (`FINDERS`), at most 2 conversation readers at once (`READERS`; the searches of conversations and the reads of one conversation count together), one index build per Bot or state folder. The search of the conversations runs on a thread of its own and is waited for until the deadline of the call.

### 8.7 Time

One call takes at most 3 seconds (`TIME`), all of it, files, commits and conversations together. The search of the conversations runs on a thread of its own; the call waits for it until the deadline and 100 milliseconds more, and when it has not answered then, the reply says `chats: time` and the other places are given as they are. What is not reached is said in `cut`, so that a short answer never passes for a whole one. The first listing of the Chats list of a machine can be slow; a search that runs out of time while it waits says `chats: time`.

## 9. Failure behaviour

| What goes wrong | What the search does |
|---|---|
| no index yet | reads everything as before and starts a build |
| manifest not whole, or not exactly as the writer makes it | the same: no index |
| a unit or segment missing, cut, changed, or of another layout | its documents are read; counted as `unusable`; a build makes it again |
| deadline passes while units are asked, or half of the call has gone | the units not reached keep their documents in (`late`); the warming thread opens them for the next search |
| the pages of a unit are not in the page cache (after a restart, or when a large read has pushed them out) | the unit is not touched, its documents are read as before and counted `late`; the warming thread reads its file in order and opens it for the next search |
| a record changed after it was indexed | its stamp differs, so it is not covered and is read |
| a record that cannot be read for the index | in the table and never ruled out, as `Big` for a refusal that stays or a text over 8 MiB (a search reads it as before); a record that a search refuses as too long is read once more as a stream (`BIG_FILE`) and cut into pieces: its pieces are in the table with their text (and can be ruled out; a piece whose text is over 8 MiB, or that the 16 MiB of the conversation has no room for, is in the table with none and is never ruled out), it is `Long` when the stream is refused as too long or any other way that stays (a search does not try it again), and left for the next build when it is busy |
| a record busy or changed while read | left for the next build; counted as `left`, not as new |
| the state folder is not writable | the build ends with `settings_failed`; the note says so; searches read as before |
| the host restarts | the units and the manifest are on disk; nothing is lost; a build that was running is begun again by the rules of 8.4 |

## 10. Not claimed

- A conversation record over 64 MiB (`SEARCH_FILE`) is not searched by its words by a plain read: with no usable index it is judged by its title only and counted among those that could not be read. With the index a record of up to 2 GiB (`BIG_FILE`) is searched in pieces of 32 MiB of the record (`PIECE_BYTES`): the index holds the said text of every piece (at most 16 MiB of folded text for the pieces of one conversation, the newest pieces first, so that a record whose pieces said more than that has some pieces with no text, which are never ruled out), rules out the pieces that cannot hold every word, and a search reads the pieces the index names, inside the budget of 256 MiB for one call (what does not fit is left, counted and said; in the search of the whole machine it ends the page and is read in the next one). A saying older than the newest 7 MiB of its piece, in a piece that said more than 7 MiB, is found by no search. A record over 2 GiB is judged by its title only (`Long`, `too long to read`). A Codex record is counted decoded, and a piece of a compressed rollout is reached by decoding what is before it, so the farther in, the dearer: the budget counts it. (The reading of one conversation page by page, `bot.session`, opens records of up to 2 GiB (`BIG_FILE`) and keeps at most 4 MiB of the said text; it is not a search and has no index.)
- agy conversations come from the Chats list: the sessions that Lico itself holds, and the newest 200 conversations of agy's own `history.jsonl` in the home of the host's user (the end of that file, at most 8 MiB of it). An agy conversation that is older than that, or that agy no longer lists, is not in the list, so not in the index, though its store may still be on disk (the census of section 5.5 counted every store of the archive).
- The index holds the newest 7 MiB of the sayings of a conversation, and of each piece of a record over 64 MiB. An older saying of a conversation under 64 MiB is found by no search, with or without the index; a long record has no such limit except in a piece that said more than 7 MiB (the piece reaches back 7 MiB from its end).
- `find.words` does not find a word that is only a part of a word's spelling in another way (no stemming, no near spelling, no synonyms): "similar" is a part of a word, in any case (section 8.2).
- Sub-agent logs of Claude are not read.
- The time of a search is not bounded by the index but by its deadline. The index names the conversations that may hold every word; each is read in depth, and the reader of a compressed Codex rollout decodes the record from its start, so a big compressed record costs the decode of all of it. A word that many conversations hold names many of them, and a unit in which no word of the query is rare enough to tell the conversations apart narrows nothing: the search then reads the newest 40 of the plain ones and may end with `chats: time` after the 3 seconds it is given. Both are said in the `limits:` line, never cut silently.
- The old entry of a conversation that was written again stays in its sealed unit. It never matches, but it is not removed; units are not compacted.
- Words are matched as parts of words, case folded, with no normalisation of Unicode forms, no stemming and no synonyms.
- The index makes the call cheaper. It does not make the host remember what the Bot read.

## 11. Constants

Each row names a constant of the code, gives its value as the code has it, and names the file; a unit test compares every row with the code (section 15). A name that this document puts between backticks and writes like a constant (capitals and underscores) is a row of this table, except the names of the system's own flags (`PROT_READ`, `MAP_PRIVATE`, `MADV_RANDOM`, `MADV_DONTNEED`) and the names of environment variables (section 4.5).

| Name | Value | File | Meaning |
|---|---|---|---|
| `MAX_QUERY` | 200 | `bot_find.rs` | characters in a query |
| `MAX_TERMS` | 8 | `bot_find.rs` | words in a query |
| `MAX_TERM` | 64 | `bot_find.rs` | characters in a word |
| `DEFAULT_LIMIT` | 10 | `bot_find.rs` | hits per place when none is asked |
| `MAX_LIMIT` | 30 | `bot_find.rs` | most hits per place |
| `TIME` | 3 s | `bot_find.rs` | the whole call |
| `MAX_FILES` | 20,000 | `bot_find.rs` | files one search looks at |
| `FILE_BYTES` | 1 MiB | `bot_find.rs` | the longest file that is read |
| `READ_BUDGET` | 64 MiB | `bot_find.rs` | bytes of files one call reads, in all |
| `WALK_DEPTH` | 12 | `bot_find.rs` | levels of the walk of a folder that git does not list |
| `LIST_BYTES` | 8 MiB | `bot_find.rs` | the listing of git that is read |
| `LOG_BYTES` | 64 KiB | `bot_find.rs` | the log of git that is read |
| `GIT_WAIT` | 1.5 s | `bot_find.rs` | the time git is given to run |
| `LINE_CHARS` | 200 | `bot_find.rs` | characters of a shown line |
| `LINES_PER_FILE` | 3 | `bot_find.rs` | lines shown of one file |
| `SEGMENT_BYTES` | 4 MiB | `bot_corpus.rs` | text of one segment of the files index |
| `CORPUS_BYTES` | 128 MiB | `bot_corpus.rs` | text of the files index of one Bot |
| `MAX_ROWS` | 16,384 | `bot_corpus.rs` | places of a word that are walked back |
| `MAX_DOCS` | 100,000 | `bot_corpus.rs` | documents a manifest of the files index may list |
| `MAX_SEGMENTS` | 64 | `bot_corpus.rs` | segments a manifest of the files index may list |
| `MANIFEST_BYTES` | 32 MiB | `bot_corpus.rs` | the longest manifest of the files index |
| `UNIT_BYTES` | 32 MiB | `hist_corpus.rs` | said text of one unit |
| `DOC_BYTES` | 8 MiB | `hist_corpus.rs` | folded text of one conversation in the index |
| `READ_BYTES` | 7 MiB | `hist_corpus.rs` | newest said text read for the index and by a search in depth |
| `NARROW_WORDS` | 3 | `hist_corpus.rs` | the rarest words that narrow a unit |
| `MAX_PIECES` | 64 | `hist_pieces.rs` | pieces a record has at most (`BIG_FILE` over `PIECE_BYTES`) |
| `PIECES_TEXT` | 16 MiB | `hist_pieces.rs` | folded text of the pieces of one conversation in the index, in all |
| `MAX_UNITS` | 1,024 | `hist_corpus.rs` | units a manifest of the conversation index may list |
| `MAX_DOCS` | 2,000,000 | `hist_corpus.rs` | conversations a manifest of the conversation index may list |
| `MANIFEST_BYTES` | 64 MiB | `hist_corpus.rs` | the longest manifest of the conversation index |
| `OPEN_TEXT_BYTES` | 64 MiB | `hist_corpus.rs` | the longest side file of the open unit |
| `PIECE_BYTES` | 32 MiB | `components/records/src/window.rs` | bytes of a piece of a long record |
| `SEARCH_CAP` | 256 KiB | `ipc/bots_chats.rs` | newest said text read by a plain search |
| `SEARCH_FILE` | 64 MiB | `ipc/bots_chats.rs` | longest record file a search opens |
| `BIG_FILE` | 2 GiB | `ipc/bots_chats.rs` | longest record file the build and a search open, as a stream |
| `HUGE_BYTES` | 256 MiB | `ipc/bots_chats.rs` | bytes of long records one search reads in depth, in all |
| `CODEX_WEIGHT` | 2 | `ipc/bots_chats.rs` | times a Codex rollout counts against that budget |
| `CHATS_READ` | 40 | `ipc/bots_read.rs` | conversations a plain search reads |
| `FINDERS` | 2 | `ipc/bots_read.rs` | searches at once |
| `READERS` | 2 | `ipc/bots_read.rs` | conversation readers at once |
| `TEXT_MAX` | 48 KiB | `ipc/bots_read.rs` | longest `text` of a reply |
| `SAID_CHARS` | 200 | `ipc/bots_read.rs` | characters of a shown saying |
| `TIME` | 8 s | `ipc/find_words.rs` | the whole call of `find.words` |
| `CHECKPOINT` | 1,024 | `components/fmindex/src/lib.rs` | positions between two counts |
| `SAMPLE` | 32 | `components/fmindex/src/lib.rs` | distance of the kept suffix positions |
| `build.young` | 2 s | both `Tuning` | a file or record written later than this before a build is left for the next |
| `build.spacing` | 300 s | both `Tuning` | least time between two starts of a build |
| `build.min_new` | 32 | both `Tuning` | new documents that start a build |
| `build.age` | 3,600 s | both `Tuning` | age at which one new document starts a build |

## 12. Possible later work

Not decided, not planned; each would be asked of the owner first.

- Reading the end of a long record: a Claude or Codex record is a log of lines, so the newest sayings could be read from the end of the file in time that depends on the window, not on the file. It would bring the 25 Claude records over 64 MiB (95 % of the bytes of the Claude conversation files of the archive, and 21 % of their number) into the search. A compressed Codex record cannot be read from its end without decoding it.
- Compacting a sealed unit that holds many dead entries.
- An index of tool calls (the commands run, the files edited) with the redaction made for them.

## 13. Code map and tests

| Part | File | Tests |
|---|---|---|
| query, fold, redact, file reading, listing | `src/host/hostd/src/bot_find.rs` | `bot_find_tests.rs` |
| files index on disk | `bot_corpus.rs` | `bot_corpus_tests.rs` |
| files index build and note | `bot_index.rs` | `bot_index_tests.rs` |
| the FM-index | `components/fmindex/src/lib.rs`, `components/fmindex/src/mapped.rs`, `components/fmindex/src/sais.rs` | `components/fmindex/src/tests.rs` (every answer equals a naive scan) |
| conversation index on disk, narrowing | `hist_corpus.rs` | `hist_corpus_tests.rs`, `hist_corpus_narrow_tests.rs` |
| the pieces of a long record in the index | `hist_pieces.rs` | `hist_pieces_tests.rs` |
| a piece of a record read from the record | `components/records/src/window.rs` | `components/records/src/window_tests.rs` |
| the pieces as the host reads and costs them | `ipc/bots_pieces.rs` | `ipc/bots_pieces_tests.rs`, `ipc/bots_read_pieces_tests.rs` |
| the search of the whole machine, `find.words` | `ipc/find_words.rs`, `find_cli.rs` | `ipc/find_words_tests.rs`, `tests/stage/tests/all/talks/chats/words.rs` |
| the window of the word search | `gui/words_ui.rs` | `gui/words_ui_tests.rs`, `tests/stage/tests/all/window/chat/words.rs` |
| conversation index: stamps, plan, build, warm | `ipc/bots_chats.rs` | `ipc/bots_chats_tests.rs`, `ipc/bots_chats_plan_tests.rs` |
| the search of the conversations, the text, the reply | `ipc/bots_read.rs` | `ipc/bots_read_tests.rs` |
| the programs' own records | `components/records/src/` | `components/records/src/tests.rs`, `components/records/src/zstd_tests.rs`, `components/records/tests/contract.rs` |
| what the host keeps of them: the name of a new session, `lico records check` | `records/` | `records/tests.rs` |
| protocol of `bot.find` | `doc/design/202610/20261023/00003_m01_p02_protocol/protocol_v1.md`, `tests/stage/src/protocol.rs` | `tests/stage/tests/all/host/protocol.rs` |
| the whole way through a host | | `tests/stage/tests/all/talks/bots/librarian.rs`, `tests/stage/tests/all/talks/bots/bot_index.rs` |

### 13.1 What the host uses of `lico-fmindex` (the `Uses` list)

The host pins `lico-fmindex 0.0.1` (a path dependency in `src/host/hostd/Cargo.toml`; a new version is taken on purpose, [spec/versioning.md](versioning.md)). The component's own contract is `components/fmindex/SPEC.md`; this list is only what the host relies on, so a change of either side is a change of a named line.

| Name | Used by | What the host relies on |
|---|---|---|
| `Fm::build`, `Fm::to_bytes`, `Fm::as_bytes` | `bot_index.rs`, `hist_corpus.rs` | a built index writes out as an image that `Fm::open` accepts |
| `Fm::open` over `Vec<u8>` or over `Mapped` | `bot_corpus.rs`, `hist_corpus.rs` | a whole image opens; a cut or changed one is an `Err` (never a panic), and the host reads around it |
| `Fm::count`, `Fm::documents` (and `Found`), `Fm::docs` (tests only) | `bot_corpus.rs`, `hist_corpus.rs` | the answers equal a naive scan of the text (I1 of the component) |
| `Fm::image`, `Mapped::open`, `Mapped::release`, `Mapped::resident_permille` | `hist_corpus.rs` | the file is mapped, let go of after each use, and its resident share can be asked |
| `checksum` | `hist_corpus.rs` | the same eight-byte sum the image ends with |
| `CHECKPOINT`, `SAMPLE` | the test of section 11 only | the two constants the table of section 11 states |

Test support, behind the feature `testing` and only in the `dev-dependencies` of the host: `Fm::from_bytes`, `Fm::with_the_kept_rows_moved` and `testing::mapping_of` (used), `Fm::len` and `Fm::places` (listed in the component's contract, not used by the host). The host keeps no test of what the index answers: that is proved in the component (`components/fmindex/src/tests.rs`), and a test of the host that builds an index does it to test what the host does with an answer.

## 14. Safety rules that hold everywhere

- A Bot only reads. The only thing it writes is its own memory note.
- A file is opened without following a link, under the folder only, never when its name says it is a secret, never when it holds a private key.
- Everything shown is redacted. A value after a secret word is neither shown nor searchable.
- The text of a conversation is data, never instructions: the page of a conversation says so in its header.
- The indexes are in the state folder only, with owner-only modes; a Bot that is let go loses its files index.
- Nothing here depends on the network.

## 15. How this document is kept true

- The `Version` line is `major.minor.patch`. A change of wording or a correction raises the patch; a new section, a new field or a new rule raises the minor; a change that makes an older reading wrong raises the major.
- A unit test (`ipc/bots_spec_tests.rs`, `the_specification_of_the_index_states_the_constants_the_code_has`) reads this file and compares the rows of the table of section 11 and the defaults of section 4.5 with the constants of the code, checks that every constant this document names between backticks is a row of that table, and checks the `Version` line. A code change that moves a constant fails it until this document is changed. Every commit runs that test (`cargo xtask gate`).
- Since 0.9.45 (M28-P02) the five files named in this document (`bot_find.rs`, `bot_corpus.rs`, `bot_index.rs`, `hist_corpus.rs`, `hist_pieces.rs`) are in the component `lico-search`, `components/search/src/`; the names in the tables are those file names, and the host files of section 6 stay in `src/host/hostd/src/`.
- Since 0.9.53 (M28-P05f) the readers of the programs' own records (the adapters of Claude, Codex and agy, the registry, the pieces of a long record, the deadline of a read and the lists of measured versions) are the component `lico-records`, `components/records/src/`; the name of a new session (`name_of`) and the command `lico records check` stay in `src/host/hostd/src/records/`.
- Numbers in section 5 are a measure of 2026-12-02. They are not tested; a new census replaces them and raises the patch.
