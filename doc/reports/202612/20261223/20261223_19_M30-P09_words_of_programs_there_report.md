# M30-P09 Report: The word search on another computer also reads the Claude and Codex conversations there, and goes on inside a long record

- Status: done (2026-12-23, `lico 0.10.8`)
- Version: 1.0.0
- Plan: [M30-P09 plan](../../../plans/202612/20261223/20261223_18_M30-P09_words_of_programs_there_plan.md) (1.1.0)
- Branch: `phase/M30-P09-words-of-programs-there`
- Base: `main` (`54bd948`, `lico 0.10.7`)
- Asked by: the owner's word of 2026-12-23 after the close of M30 (improve what was not done and the limits, then go on); the report of M30-P03 named both limits.

## What a person sees

With another computer chosen on the left, the magnifier says `It looks in the chats kept on HOST (Local LLM, Claude, Codex), in every folder there: in the title, the folder and what was said.` A word you or the program said in a Claude or Codex conversation of your accounts on that computer is found: the line shows the program, the first words, the folder there and the saying. **More** goes on, also inside one very long conversation. On the command line `lico find WORDS --ssh-host HOST` prints the same and, as its last line, where the next page starts.

Pictures of the real window (a stand-in for `ssh`, records made by the test): `screens/words_there_1_the_screen_says_where_it_looks.png` and `screens/words_there_5_a_conversation_of_claude_found_there.png` in the scratch folder.

## What was built

| Where | What |
|---|---|
| `lico-ssh` 0.0.8, `ssh_kept_find_far` (new) | The script that is sent to the other computer each time. One list of three kinds of record, the newest first: the chats Lico keeps there, the conversations of Claude Code and of Codex under the accounts that are named. A record of a program is a regular file of that user with the mode the program gave it; no link is followed. The pointer of a page is the name of a record, or that name and a byte: the place inside a record where the time ended. |
| `lico-ssh`, `ssh_kept_find` | `find(shared, host, kind, &Ask)`: the words, the accounts (name and program), the limit and the place. `Found` is a kept chat or a conversation of a program (`Source`). `valid_place`, `searched`. What the far end names is believed only for an account that was asked for, with an id and a folder of a valid shape. |
| `lico-ssh`, `testing` | A clock that goes one second a read, for the tests of the time that ends inside a record (no test waits for real time). |
| `lico-sayings` 0.0.2 | `injected::written_by_a_program`: the rule of the start of a text by itself, for a part of a long saying whose beginning is all that came back. What counts as a saying did not change. |
| Host, `ipc/find_words_there` | Asks with the accounts this host has for that computer (Claude and Codex; at most 64 in one search, said when there were more). Judges what came back again: what a program wrote on the side of the person is no saying, the values of secrets are hidden, every word must still be there. A hit of a program is named `PROGRAM:SESSION@ACCOUNT` and carries its account, its folder there and the session of this host that holds it, if one does. |
| Host, `ipc/find_words` | `next_line`: the last line of the text, `next page: --after PLACE`, for both searches. |
| Host, `ssh_port` | Lost the three names of the word search: the search names its part of the ssh component itself. |
| Window, `words_ui` | The sentence of the screen. The request that opens a hit was there: a hit of Claude or Codex on another computer gives the same request as its card in Chats (pinned by a test). |
| `lico-cli` 0.0.6 | The usage text of `find --ssh-host`. |
| `README.md`, the manual, `spec/bot-index.md`, the specifications of the three components | Say what is searched there, the place `KEY+BYTE`, the last line of `lico find`, and the limits. |

Not changed: where Claude and Codex write their conversations; nothing is written on the other computer; no record is copied to this one (cards OD-239, OD-240).

## Verification

| What | Result | Where (scratch folder `00020_m30_p09_words_of_programs_there`) |
|---|---|---|
| Unit tests of `lico-ssh`, the search there | 13 passed (6 of M30-P03 adapted, 7 new) | `host_test_6.log`, `ssh_test_1.log` |
| Unit tests of the host, both searches | 17 passed (4 new: a hit with its account, what a program wrote for the person, a long record gone on with, one record read both ways with 24 marked lines; the next-page line is pinned in two tests that were there) | `host_test_6.log` |
| Unit tests of `lico-sayings`, `lico-cli`, the window's word screen | 9 and 8, 39 and 3, 48 passed | `unit_rest_1.log` |
| The real window, with a conversation of Claude made on the "other computer" of the test | 3 tests passed, 7.1 s; the hit names Claude, the folder and the saying; a record under an account Lico does not know is not found | `window_test_3.log`, the two pictures |
| Red runs: a rule broken once in the source, the tests must fail, the source put back | 7 of 7 noticed | `red.py`, `red_1.log` |
| The real shared server | see the next table | `measure_p09.py`, `measure_p09_2.log` (first run `measure_p09_1.log`) |
| The module graph | 98 modules, cycles 0, two-way pairs 0 | `checks_1.log` |
| Fan-out of the host's source files | over 100 suite files: 7 of 60; 21 to 100: 28; 20 or fewer: 25: as after M30-P08 | `fanout_after_1.log` |
| The gate (`suite run --changed --receipts`) | 850 tests in 191 files on 5 workers, 850 passed, 7 files skipped by receipt, with the component tests and `cargo xtask verify`; 178.4 s and the build of 45.9 s (26.5 s more for the test build); peak 1,229.2 MiB of 1,536 MiB | `gate_1.log` |

Red runs:

| Broken | What failed |
|---|---|
| The page that follows starts the long record again at its first byte | the test of the long record (1) |
| The time that ends inside a record names the record, not the byte | the same (1) |
| A folder that is a link is read through | 2 tests (the kept chats and the accounts) |
| A record of an account that was not named is believed | 1 test |
| Every account folder there is read, named or not | 1 test |
| What a program wrote on the side of the person counts as a saying | 1 test of the host |
| The blocks Codex writes for itself count as sayings | 1 test of the host |

The real measure (a host of its own here, a real `ssh` to the shared server; no Claude, no Codex and no model started there; the records are made by the script in the shape the programs write, under two accounts the private host had just made and under a name it does not know):

| Asked | Result |
|---|---|
| Two words Claude and Codex said | 2 of 2 found in 0.30 s, each with its program, its folder and the saying |
| A word the person said to both | 2 of 2, by the title |
| A word of the folder of the Codex conversation | 1 of 1 |
| A word only in a helper's line / a tool's result / a command of the program / Codex's own block | 0, four times |
| A word only in the record of the account Lico does not know | 0 |
| The same search five times | 0.29 to 0.30 s |
| `lico find quokka --limit 1 --ssh-host` | one hit and `next page: --after claude:ID@ACCOUNT`; the page asked with it gives the second |
| A place that names the stranger's account, a byte of `0`, a byte that is no number, a name with `..` | `record_not_found`, then `bad_request` three times (0.00 s: refused here) |
| A record of 96 MiB, the word in its last line | read in 0.89 s (about 160 MiB a second there) |
| A record of 1,272 MiB, the word in its last line | page 1: 3.29 s, nothing, next at byte 497,240,043; page 2: 3.29 s, next at byte 992,531,371; page 3: 2.32 s, found. The list goes on after it (two more pages to its end). |
| What was left there | nothing: `{"left": [], "lico": false, "accounts": false}` |

## What the measures corrected

1. **`lico find` did not print the place of the next page.** The specification (`spec/bot-index.md`) and the manual said that it does. The first run of the real measure showed `limits: chats: time` as the last line and no place: a person at a terminal could not go on after a page with no hit. This was so since `0.9.33` for the search of this computer and since `0.10.2` for the other. Repaired for both, pinned by two tests, shown by the second run.
2. **The first design would have retested nearly everything, twice.** It put the second judging into the component of the Chats list (192 of 209 suite files a change). Measured before the code was written; the judge is in the host's file of the far search (6 files).
3. **"Closed to everybody else" cannot be asked of a program's record.** Codex writes its records readable by its group on this machine. The rule is: a regular file of that user, never through a link.
4. **My expectation in the both-ways test was wrong in one line**: a command the person typed is a saying with its name and its words by the rule of this computer; the far search gave the same, and my list had left the name out.

## Limits

- **You press More yourself.** A record of 1,272 MiB needs three presses. The window does not go on alone; the search of this computer does not either when a call ends at the time.
- **The gate of this phase ran the whole suite** (191 files, 178.4 s), for two reasons. The host's door to ssh (`ssh_port`) lost a name the search no longer used and selects 129 files; its three names of the word search were taken out, so the next change of the search does not pass through it. And the version line of the manifest of `lico-cli` selects 192 files, while its usage text, the only thing that changed in it, selects 19. That is a fault of the selection, not of this change: planned as M30-P12.
- A conversation that is written to between two pages can be named twice or missed once (the list is ordered by the time of the last change, and the place of a page is a name).
- One search lists at most 20,000 conversations there and says when there were more; one search names at most 64 accounts and says when there were more.
- Not searched there: the conversations Codex compressed itself (`.jsonl.zst`), the conversations of agy, and a Codex record that holds only events and no message line (opening such a record on this computer reads its events).
- The two computers are not searched in one list: the magnifier looks where the left side is.
- **Opening a hit of Claude or Codex there was not done for real.** It would start the program on the shared server, which costs. That the hit gives the same request as its card in Chats is pinned by a test of the window; the card's own opening is what M29 built and tested.
- No account of the owner exists on the shared server yet (the measure found no folder of Lico there), so the measure read only what it made.
- The unit test of the long record uses a clock that goes one second a read; the real time is shown by the real measure only.

## Next

M30-P10 (`0.10.9`): what a person is told before a chat that another computer also opened is deleted. M30-P11 (`0.10.10`): every stand-in program of a test is written through a child, with a rule. M30-P12 (`0.10.11`): the version line of a component's manifest selects the tests its sources select.
