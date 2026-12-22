# M29-P21 Report: No middle dot anywhere

- Status: done
- Version: 1.0.0
- Plan: [20261222_06_M29-P21_no_middle_dot_plan.md](../../../plans/202612/20261222/20261222_06_M29-P21_no_middle_dot_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P21-no-middle-dot`
- Base: `main` (`30529f9`, `lico 0.9.96`)
- Program version: `0.9.97` (`lico-calls 0.0.6`, `lico-gui-transcript 0.0.5`, `lico-vt 0.1.1`)

The owner's answer of 2026-12-22 to the card OD-236, option A: the middle dot (U+00B7) of older code is replaced by a slash in every place, the tests are brought along, and a rule test refuses the character from then on.

## What the person sees

| Where | Before | Now |
|---|---|---|
| The title of a tab | the letter of its kind, the dot, the name | `C/name`, `X/name`, `L/name`, `B/name` |
| The tab of a Call Room | the two names joined by the dot | `⇄ A/B` |
| The line of a Chats card and the bottom row | parts joined by the dot | `one / just now / open / work/repo / #58b071d8` |
| The telemetry line, the quota words | parts joined by the dot | `7d 68% left / 5h 91% left` |
| The folded line of a tool call | head, dot, count | `[tool] name  / 3 lines`, `/ error (3 lines)` |
| The list after the at sign | provider, dot, state | `codex / idle`; its hint says `Tab or click to insert` |
| The title of the approval window, of the Local LLM search, the mark of a local browser tab | the dot | a slash |
| A terminal program that asks for the centred dot of the DEC graphics set | U+00B7 | the bullet U+2022 |

## How

One script replaced the character by a slash in every tracked text file, in the written form and in the escaped forms, and kept the spaces around it (`sweep.py` in the scratch folder of this phase): 169 places in 57 files. Two places of the terminal component were changed by hand, since they are no separator: the DEC graphics table and the list of characters of width one in its contract test. Two more lines were changed by hand: the hint of the mention list, which already held a slash, and a pattern of `tests/test_chat_card_state.py`, which now looks for the letter of a kind as a word of its own so that a folder ending in that letter is not taken for it.

The rule lives in `tests/test_no_hidden_characters.py`, the file that already reads every tracked text file on every commit. It refuses the character written and the character spelled as an escape, names the file and the line, and has no allowlist. A file that has to speak of the character names it (`U+00B7`, `chr(0xB7)`), as the rule test itself does.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| The rule on the tree of `main` (`30529f9`), `rule_on_main.log` | every text file of that tree | **171 places in 59 files named**: the rule is red without the change | under 1 s |
| `tests/test_no_hidden_characters.py` on the changed tree | 4 tests | all passed | 0.74 s |
| `cargo test -p lico-gui --lib` | 733 tests | all passed | 5.87 s |
| The 11 test files that read the changed words, with a real host and a real window on a private display, pictures kept (`20261222-170906`) | 31 tests | **31 passed** | 11.3 s, 1,129.8 MiB |
| `cargo xtask test NAME --record` for the 6 components whose inputs changed (`lico-calls`, `lico-cli`, `lico-gui-terminal`, `lico-gui-transcript`, `lico-terminal`, `lico-vt`), `cargo xtask verify`, `cargo check --workspace --all-targets` | 6 components, every receipt, every target | **6 ok; every receipt matches its inputs; no warning** | - |
| `20261222-171212` (`suite run --changed --receipts`), the tree of the commit | 730 tests, 166 files, 5 files left out by receipt | **730 passed, no guard raised** | 157.3 s, 1,146.8 MiB of 1,536 MiB |

The picture `screens/reopened_3_back_as_the_last_tab.png` of that run shows the real window: the tabs read `C/two`, `C/three`, `C/one`, and the bottom row reads `one / just now / open / work/repo / #58b071d8`.

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `tests/test_no_hidden_characters.py`: `test_no_tracked_text_file_holds_a_middle_dot_written_or_spelled_as_an_escape` | the tree and the owner's rule: no tracked text file holds the character in any spelling |
| `tests/test_no_hidden_characters.py`: `test_the_middle_dot_scan_names_file_and_line_and_leaves_a_slash_the_name_of_the_character_and_other_dots_alone` | the scan itself: it finds the written and the three spelled forms, says file and line, skips what is not tracked text, and does not refuse a slash, a bullet, the name `U+00B7` or another code point that ends in the same digits |
| 9 test files of the suite and the unit tests of the window and of the components (changed lines only) | the words the window and the host say: the same assertions with a slash |
| `components/vt/tests/contract.rs` (one character) | the bullet has width one in the terminal |

## Limits

- Not tried on the owner's desktop. The window was tried on a private display only.
- Kept conversations are not rewritten: a summary card of an older Call Room keeps its old title, and what a program or a person wrote is drawn as written.
- The rule reads the spellings `\u{...}`, `\u00..`, `\U000000..` and the HTML names. A character built from its number (`chr(0xB7)`, `char::from(0xB7)`) is not found by it; nothing in the tree builds it but the rule test itself.
- In a line that joins a folder with other parts, the slash of the folder and the slash of the separator are told apart only by the spaces around the separator (`work/repo` against ` / `).
- In the terminal the bullet is a little larger than the centred dot it stands for.
- The 30 older documents now quote the older looks with a slash, although the window drew the dot at their time.
- The owner's host that is running is older: the new words show after he restarts his host and his window himself.

## Open

- Nothing waits on the owner. The card OD-236 is closed with the publication of this phase.
