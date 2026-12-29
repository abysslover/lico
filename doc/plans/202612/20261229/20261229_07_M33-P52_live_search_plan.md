# M33-P52 Plan: What Is Said Is Found At Once And Never Lost: One Store Of Sayings And A Live FM-index

- Status: in_progress
- Date: 2026-12-29
- Approval: card 52 of the Dashboard, answer A (11:01): the full-text index first, then the search by meaning with a model of this computer. Card 53, answer C, and the owner's words after it (about 12:30): every conversation is searched, an index flag tells whether it is a main one, one of a sub-agent or one between agents, and nothing is lost when a program deletes its record after 30 days. Not approved with it: changing or deleting a record of a program, sending conversations to an outside service, publishing on GitHub, merging into `main`.
- The owner's words (2026-12-29): a conversation is indexed in the background while it is typed; what is typed and what comes from outside both go into the index, with a small delay; the search is fast; the design is settled before the building; experiments that were done are not done again.

## What is known already (not measured again)

| Question | Answer | Where |
|---|---|---|
| Is asking the FM-index slow? | No: a rare word in all units of 333 MiB takes microseconds, a common one with its places 9 to 10 ms | `20261201_08_M25-P28c_librarian_plan.md`, study of the unit size |
| What does a unit cost? | 4 MiB of text 0.18 s, 32 MiB 2.4 s and 196 MiB of memory; the index is about twice the text | the same |
| FM-index or SQLite FTS5? | 143,501 documents, 138 MB: FM p95 at most 0.9 ms for every length, one letter too; FTS5 trigram 7.8 ms for the first 20, 62.5 ms for phrases, nothing under three letters, build 253 s against about 40 s | an earlier project of the owner, P4-S0 (2026-11-17) |
| Can it be updated? | A small extra segment for the new documents: 100 documents in 63 to 115 ms, the answers equal a plain scan, 16 segments p95 under 1 ms for a count | an earlier project of the owner, FMCorpus (2026-11-18) |
| Misspelled words? | One or two letters by the pieces of the word (k + 1 pieces, one of them is exact), checked on the line | an earlier project of the owner, `fm_find` (2026-11-18) |
| Where are the records that programs deleted? | In the byte-exact copy of `lico archive` (M25-P29): 209 of agy, 6 of Claude and 2 of Codex are only there | manifest, 2026-12-29 |

The search before this took 0.6 to 4.1 s on this computer (2026-12-29). It opened the original records again after the index had narrowed, and new text entered the index only when a search asked for it.

## Design

One folder `said/` in the state folder (0700, files 0600), owned by one component, `lico-said`; its contract is `components/said/SPEC.md`.

1. **The source is the record each program keeps** of its own conversation (Claude, Codex, agy), not the log of Lico: what the person typed, what another session sent and what was answered are all in it, and a conversation outside Lico is the same thing as one inside. `lico_records::After` reads a record on from the place where the last reading ended.
2. **Every record, not only those of a list**: the Chats list has the conversations a person can open. `lico_records::every` walks the folders of the programs and names all of them: the sub-agents of Claude (files beside the conversation), those of Codex (threads that name the one that started them), and every store of agy with its parent (`conversation_summaries.db`, read only). The folders are those of the person, of each account, and of the archive: what a program deleted is read from the copy.
3. **The store**: one SQLite file for all conversations. `talk` (handle, how far it was read, and what it is: main or sub-agent, of which conversation, title, folder, time, whether its record is gone), `line` (number, conversation, saying, place, time, side, whether another session began the turn, text) and `unit` (the runs of lines the index has). It is asked only by number, or for the newest rows. Text, progress and units change in one transaction.
4. **The flag.** Each saying is of one of three sorts: **sub** (its conversation is that of a sub-agent), **between** (another session sent it, or it answers what another session sent), else **main** (the person and the agent). A search asks for all three or for some.
5. **The index**: `lico-fmindex` as it is. A document is a line; a unit holds a run of numbers. Rows newer than the last unit are the **tail**, about 256 KiB, which a search reads as it is. A full tail becomes a small unit; small units are merged into larger ones of 20 to 40 MiB, in the background at the lowest priority.
6. **A search**: in each unit, newest first, the rarest word gives the lines, and the plain rule (`bot_find::Terms`) judges the whole saying each is in: the index never answers. A word that is too common to narrow is found by reading the rows backwards. No original record is opened. Main conversations and those between agents come first, the newest first; the sub-agents after them.
7. **Following** (`src/host/hostd/src/ipc/said_live.rs`): the size and the time of the records in use are looked at twice a second; the list of the conversations every 15 s, and after a second when a session of Lico has one that is not in it (then after 2, 4, 8 s while nothing changes). Old records are read once, the newest first, at the lowest priority. Four threads do it (`said-live` looks, `said-list` lists, `said-past` reads the old ones, `said-units` makes the index), so a list that takes long holds no saying up.
8. **Meaning (P53)**: a vector belongs to the number of a line, in the same store. Nothing of the above changes for it.

Rules:

- **Nothing that was said is forgotten.** A record that is gone leaves its rows; the conversation is found and says that its record is gone. A record that was written anew, or is another one than it was, sets the old rows aside; when the new one was read to its end, the sayings that are in both are kept once.
- A store that is damaged is put aside, also while the host runs, and made again: what can still be read of it is taken back first (a conversation whose record is gone may be nowhere else), then the records and the archive are read. Of those from which not everything was taken back the oldest three and the newest are kept, of the others the newest two. After three new stores in one host the search reads the records until the host starts again.
- The names of folders are stored as they are, for the window opens a conversation by them; what looks like a secret in one is hidden where it is shown.
- A sub-agent names the conversation at the root of those that started it: that is the one a person can go on with. When the record of that one is gone too, the result says so.
- When an account is removed in Lico, what was said in its conversations stays and is still found (card 54, answer A, 13:24); the window says so before the account is removed.
- The records of the programs, and the archive, are never changed.
- The text of the tools is not indexed (as before); a secret is redacted before it is stored.
- A conversation of another computer, which Lico keeps in memory only, is not written to the disk.
- The store answers for a conversation when it found the words in it, or when it has the record as it is now to its end and was looked through in time. Of every other of the Chats list the record is read: nothing is passed over in silence.
- A saying agy is still writing is waited for two minutes, then taken as it is; when it is written on after all, the record is read from its start.
- When every record was read once, the index of the records (`hist_index`, with its plain text) is removed.
- A conversation the store does not have in full yet, or whose record cannot be read, is searched as before. The index of the records (`hist_corpus`) is made no more while there is a store; a host that cannot open its store, or is told `LICO_SAID=off`, works as before.

## Steps

| Step | What | Accepted when |
|---|---|---|
| P52a | The component, the following of every record with its sort, `find.words`, the window of the word search and `lico find` with the choice of the sorts | a word is found within 1 s after it was typed, sent by another session or answered; also with one and two Korean letters, after a restart, in a sub-agent, and after the record was deleted; no record is opened by a search |
| P52b | The whole text of a conversation whose record is gone, shown from the store | the window shows what was said, page by page |
| P52c | Misspelled words, shown apart below the exact ones | equal to a plain scan on random text |

## Tests

- `components/said`: the answers against a plain scan while lines come, conversations are read anew and sorts are asked for; units, merges, damage. `components/records`: pages of any size and a record that grows give each saying once; every record of the three programs is named with its parent.
- `said_live_tests.rs`: the three programs, a line not ended, a record written anew, a record that is gone, a sub-agent, a copy of the archive, a turn of another session, a new host, a secret, a record that cannot be read, more than a page.
- `tests/stage/tests/all/tools/said_at_once.rs`: the same through the real host and `find.words`, with the times.
- `measure_a_real_archive` (ignored): the first filling, the size and the searches on the archive of this computer.

## Measured

On the records of this computer, read only, by `measure_a_real_archive` with the build after the first review (2026-12-29, about 13:45, lowest priority, the disk busy with other work; the build before it took 625 s for the first filling and had the same times for searches, within the noise):

| What | Value |
|---|---|
| Records | 9,130 of 125.2 GiB, 4,608 of them named as sub-agents by their place; listed in 0.2 s |
| First filling | 721 s; the slowest record 22.6 s; 939 MB of memory at the most, the pages of the files that the system may take back included |
| The store | 9,130 conversations (5,415 of sub-agents), 2,394,540 lines, 25 units, 1,507 MiB |
| Read to their end | 9,129; one compressed Codex record was refused, for it is longer than the bound when it is decoded. With the bound raised for this reading alone, the longest of this computer (1,144 MiB compressed, 30,171 lines said) is read to its end in 27 s with 64 MB of memory |
| A list that brings nothing new | 10 ms |
| A search again, all three sorts | a rare word 12 to 32 ms; one in 396 conversations 0.72 s; one in 885 0.34 s; one letter in 2,654 conversations 1.1 s |
| The first search of a word | a rare one 10 to 467 ms; a common one 2.7 to 4.2 s |
