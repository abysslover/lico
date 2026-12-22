# M30-P03 Plan: The word search reads the chats kept on the computer the person is connected to

- Status: done (2026-12-23, `0.10.2`; [report](../../../reports/202612/20261223/20261223_07_M30-P03_words_kept_there_report.md))
- Version: 1.0.1
- Branch: `phase/M30-P03-words-kept-there`
- Base: `main` (`cdd4685`, `lico 0.10.1`)
- Target release: `0.10.2`
- Approved: OD-239 = A (2026-12-23), the milestone M30; this is its third phase

## Problem

Since M30-P02 the Local LLM chats kept in the home of another computer are cards of the Chats tab, found by their title. The word search (the magnifier of the toolbar, `lico find`) reads the conversations of this computer only, so a word said in such a chat is found nowhere: the record is not here (that is the point of the milestone), and nothing searches where it is. The owner's words of 2026-12-22 were that the conversations of a computer reached over ssh are managed by searching there.

## What is built

1. **`lico-ssh` 0.0.6.** A new bounded call, `ssh_kept_find::find`: the far end (a short `python3` script sent each time, as the list is) reads the records of `<state>/lico/kept/local` of that user, newest first, and names the ones whose title and folder (from the note beside the record, or else the first words) or one saying of the person or of the model holds every word. The search runs there: only the hits come back (the note, and at most two sayings of each hit, a part of 2,000 characters around the first word). The words are given on the standard input of the script and never on its command line, which the other users of a shared computer can read in the list of processes.
2. **The judge is the one of this computer.** The far end folds letters the way `lico-search` does (one character for one), and what comes back is judged again here after the values of secrets were hidden (`bot_find::redact`), so a word that is only in a hidden value finds nothing, as on this computer.
3. **The host.** `find.words` takes `ssh_host`: the words are searched in the chats kept on that computer, and each hit says the computer. The answer has the shape of the search of this computer (hits, how many matched, how many were looked at, the page that follows, what cut it short).
4. **The window.** While the left side shows a folder of another computer the word search asks that computer, and says so on its screen. A hit opens as a card of the Chats tab does (M30-P02): the tab of the chat when this host has one, else the chat is opened from its record.
5. **The command line.** `lico find WORDS --ssh-host HOST`.

## Personal data and security

- Nothing of a record that is no hit leaves the other computer. Of a hit come back its note and at most two parts of 2,000 characters; they are shown, not stored.
- The words reach the far end on standard input. Its command line holds the script, a kind name and numbers.
- Only regular files of that user that are closed to everybody else are read, never through a link, in the one folder; a record folder open to others is refused whole (`record_refused`).
- Bounds: 3 s of reading there, 64 MiB of records per call (a first record of a page is read whatever its size, for the time there is), 4 MiB a line, 30 hits, 4 MiB of answer, 7 s for the whole call; the host answers its caller at 8 s.
- Attacker's view: the names that come back are checked on this side (the shape of a session number) before they are used; the page pointer of a request is checked the same way before it is sent; what a hit says is cleaned to one line and bounded before it is shown.

## Out of scope

- The conversations Claude and Codex keep on that computer: they are listed in Chats and are not searched by words (their records are the programs' own files, and a search of them there needs an index there).
- A search of this computer and of the other one in one list.
- An index on the other computer: the records are read as they are at each search.

## Checked by

| Criterion | Checked by |
|---|---|
| The far end finds a word in a saying of the person or of the model and not in a tool line; every word must be in one saying, or all in the title and folder; Korean words; the newest first; pages by `after`; a page that is gone; the budget and the time end a page where the next goes on; a link and a loose file are not read | `components/ssh/src/ssh_kept_find_tests.rs` with the stand-in `ssh` |
| The words are not in the command line of the far end | the same tests (the stand-in keeps what it was started with) |
| The host's answer: the hit with its computer, the session of this host that holds it named, a word that is only in a hidden value finds nothing, the page pointer, the refusals | `src/host/hostd/src/ipc/find_words_there_tests.rs` |
| The window asks the computer of the left side, says where it looked, and a hit opens the chat | `src/host/gui/src/gui/words_ui_tests.rs`, `tests/test_words_window.py` with a real host and window, pictures kept |
| `lico find --ssh-host` | `components/cli` tests, and the window test asks it of the window's host |
| Red runs: each new rule taken away fails its test | kept in the scratch folder |
| The real shared server: a chat made there is found by a word of it from a second private host, with times | real measure, kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

What the owner can look at after this version: with a folder of the other computer on the left side, the magnifier finds a word that was said in a Local LLM chat kept there, and a click on the hit opens the chat. The pictures of the window test are kept in the scratch folder of this phase.

## Progress

- [x] S0 the reading of the word search of this computer; the far script tried on made-up records (46 MiB record read in 0.3 to 0.4 s)
- [x] S1 `lico-ssh`: `ssh_kept_find` (6 tests with the stand-in)
- [x] S2 the host: `find.words` with `ssh_host`; the protocol (4 tests; `lico-chats` `kept::found`, 1 test)
- [x] S3 the window and the command line (2 window unit tests, the command line's cases)
- [x] S4 a test with a real host and window (in `tests/test_words_window.py`, 4 pictures), 15 red runs, the real measure on the shared server
- [x] S5 version `0.10.2`, documents, receipts, gate, report

## What changed against this plan

- The reading bound there is 3 s (the first draft of this plan said 4 s): with the 7 s of the whole call and the 8 s of the host's answer it leaves the time a slow connection needs.
- The window test is in the file of the word search window (`tests/test_words_window.py`), not in `tests/test_local_ssh_window.py`. A file of its own raised six of the downward bounds of the test selection (`tests/test_selection.py`), which are never raised. So the stand-in for `ssh`, the double of the model server and the first Lico that makes the chat moved out of `tests/test_local_ssh_window.py` (725 lines, now 576) into a helper module that holds no test (`tests/ssh_rig_helpers.py`), and the host reaches the search of the ssh component through its one door to it (`ssh_port`), as the socket surface does since M29-P16: a change of another part of the component selects the ssh tests and not every search test. A change of `ssh_kept_find` itself selects the window test by a line of the test map.
- Seen in the first picture of the window: the word `Local LLM` was cut to `Local L` in the narrow first cell of a drawn hit line. The cell says `Local` now; the text of the line still says `Local LLM`.
- A page that the bound ended before a hit says where it looked too (`Nothing so far has all of ... in the chats kept on HOST`).
