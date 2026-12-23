# M30-P09 Plan: The word search on another computer also reads the Claude and Codex conversations there, and goes on inside a long record

- Status: done
- Version: 1.1.0
- Branch: `phase/M30-P09-words-of-programs-there`
- Base: `main` (`54bd948`, `lico 0.10.7`)
- Target release: `0.10.8`
- Approved: the owner's word of 2026-12-23 after the close of M30 (go on as recommended, improve what was not done and the limits, then go to the next step). The design is his word of the same day on the card OD-239: the conversations of a computer are kept in its home and are searched there, over ssh.

## Problem

While the left side shows a folder of another computer, the magnifier (and `lico find WORDS --ssh-host HOST`) asks that computer for the words. M30-P03 built it for the Local LLM chats kept there, and its report names what it does not read:

1. **The conversations of Claude and Codex of that computer.** The Chats tab lists them (they are the programs' own records, under the account folders that Lico keeps there), but a word said in one of them is not found. A person who remembers what was said to Claude on the shared server finds nothing.
2. **The rest of a long record.** The far end reads for 3 s a call. A record that cannot be read in that time as the first of a call is passed with what was read of it: a word in its later part is never found. Measured on this machine (`read_speed_1.log`): the far end's way of reading does 160 to 190 MiB a second, so a record over about 500 MiB is affected. Records of that size exist (three of 800 to 1,100 MiB on this machine).

## What is built

1. **One search there, three kinds of record.** The far end of the word search lists the Local LLM records kept there and the records of Claude and Codex under the accounts of Lico that the host names (the accounts of that computer only), the newest first across all of them, and reads them within the bounds that were there (3 s, 64 MiB a call, then "More"). One call over ssh a page, as before.
2. **What a saying is.** Of a Claude record: the text of a line of the person or of the agent, not a line of a helper agent (`isSidechain`), not a line the program wrote for itself (`isMeta`), not the result of a tool. Of a Codex record: the text of a message of the person or of the agent. The far end takes the text out of the line; **this computer judges it again with the one rule it has** (`lico-sayings`): what a program put in the person's place (the markup of a command, a notice of a background task, the instructions Codex writes for itself) is no saying, the values of secrets are hidden, and a conversation whose words were only in what is dropped or hidden is no hit.
3. **A hit is the card of the Chats tab.** It names the program, the account and the computer, and opens as the card of that conversation opens today.
4. **A long record is read to its end.** When the time ends inside a record, the page says where it stopped, and the page that follows goes on there, in the same record. This holds for the Local LLM records too.
5. **The words stay off the command line**, and so do the names of the accounts: both go on the standard input of the far end, as the words do today.

## Personal data and security

- Nothing is written on the other computer: the far end opens files for reading only, never through a link, and only regular files of that user. The account folders it reads are the ones Lico made there. A record of a program is read with the mode that program gave it (measured on this machine: Codex writes its records readable by its group, so "closed to everybody else" cannot be asked of them as it is of the records Lico keeps); a folder or a file that is a link, or that is another user's, is not read.
- Only the accounts that the host has for that computer are read: the host names them, and the far end reads no other folder.
- Of a record that does not hold the words nothing leaves that computer. Of one that does, the parts of at most two sayings (2,000 characters each), its folder and the first words of the person come back, into memory; no file of this computer is written (the owner's answer B to the card OD-240).
- What comes back is judged again here with the values of secrets hidden, as for the search of this machine.
- The card OD-239 is kept: where Claude and Codex write their conversations is not changed, and no record is copied to this computer.

## What differs from the first design (1.1.0)

- **Where the judge is.** The first design put the second judging of what came back into the component of the Chats list. Measured before any code: a change of that component selects 192 of the 209 files of the test suite. The judge is in the host's file of the far search (6 files), `lico-sayings` gets one function (`injected::written_by_a_program`, the rule of the start of a text by itself), and the component of the Chats list is not touched.
- **A text is judged block by block.** A line of the person can hold a block a program wrote and a block the person typed; the far end sends each block by itself, and the beginning of a long one with the part that holds the words.
- **The mode of a program's record** (see "Personal data and security").
- **Found by the real measure and repaired here**: `lico find` did not print where the next page starts, although the specification said so; after a page that ended at the time with no hit a person at a terminal could not go on. The last line of the text is `next page: --after PLACE` now, for both searches.
- **The word search left the host's door to ssh** (`ssh_port`): the door lost a name the search no longer used, so it had to change once, and it selects 129 files; the three names of the word search were taken out of it, so the next change of the search does not pass through it.
- **Not built**: the window does not press More by itself (the same as the search of this computer when a call ends at the time).

## Out of scope

- Compressed records of Codex (`.jsonl.zst`): the far end has only what `python3` brings, and the list of the Chats tab does not name them there either. Said in the report.
- An index on the other computer: the records are read at each search.
- One list for both computers: the magnifier looks where the left side is.
- The conversations of `agy` there (its store is not listed there either).

## Checked by

| Criterion | Checked by |
|---|---|
| A word said by the person or by the agent in a Claude or Codex record there is found; a line of a helper, a line the program wrote for itself and the result of a tool are not sayings | tests of `lico-ssh` (`ssh_kept_find`) |
| Only the accounts named are read; a link, a file of another user's kind and an account folder open to others are not | tests of `lico-ssh` |
| The three kinds are one list, the newest first, and a page goes on after the last one named | tests of `lico-ssh` |
| The time ending inside a record: the page that follows goes on in it, and a word in its later part is found | tests of `lico-ssh` |
| The words and the accounts are on the standard input, never on the command line | test of `lico-ssh` |
| A hit is judged again here: a notice of a program in the person's place is no saying, a secret is hidden, the hit has the handle, the account and the computer of its card | tests of the host (`find_words_there`) |
| The same sayings as the rule of this computer gives for the same record | a test of the host that reads one Claude and one Codex record both ways, 24 marked lines |
| `lico find` prints the place of the next page | tests of the host (both searches) and the real measure |
| The real computer: a Claude and a Codex record in a scratch account folder there are found by a word, a record of several hundred MiB is read to its end over pages, and nothing is left there | `measure_p09.py` in the scratch folder |
| Red runs: each rule taken away fails its test | kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

The screen of the magnifier while the left side shows a folder of another computer: what it says it looks in, and a hit of Claude there (pictures of the real window in the scratch folder).

## Progress

- [x] S1 the far end: the records of Claude and Codex under the accounts, one list, the pointer that goes on inside a record
- [x] S2 the host: the accounts of that computer, the judge of this computer, the hit as its card
- [x] S3 the words of the window, of `lico find` and of the manual
- [x] S4 tests, red runs
- [x] S5 the real measure
- [x] S6 the changelog, the milestone note, `PLAN.md`, version `0.10.8`, gate, report
