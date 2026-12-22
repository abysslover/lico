# M29-P21 Plan: No middle dot anywhere

- Status: done
- Version: 1.0.0
- Branch: `phase/M29-P21-no-middle-dot`
- Base: `main` (`30529f9`, `lico 0.9.96`)
- Target release: `0.9.97`
- Approved: the owner's answer of 2026-12-22 to the card OD-236 (option A: a phase of its own, a slash in every place, tab title `B/name`, lists `a / b / c`, the tests brought along, a rule test that refuses the character in the tracked sources from then on), and the owner's chat message of 2026-12-22 (push and merge without waiting for an approval, and go on).

## Problem

The owner's rule of 2026-11-26 forbids the middle dot (U+00B7) in every document and in all code and asks for a slash. Everything written since follows it, but older code still drew the character: in the title of every tab, in the lines of the Chats cards, in the lists joined with it, and the tests read those words. Older documents held it too.

## What was found

- On `main` (`30529f9`) the character stood in 171 places of 59 tracked text files, written or spelled as an escape: 18 source files of the window and of two components, 2 files of the terminal component, 9 test files, and 30 documents (the change log, the manual, older plans, reports and product papers).
- Every place but two is a separator between words. The two others are in the terminal component: the last character of the DEC special graphics set (a centred dot a program may ask the terminal to draw) and the list of characters of width one in its contract test.
- One sentence of the window read badly with a slash as separator, because it already held one: the hint of the mention list (`Tab / click to insert`).
- Two picture files of the frame component hold the byte by chance. They are binary files and are not text.

## Deliverables

1. A slash in the place of the character everywhere, with the same spaces around it: the tab title (`C/name`, `B/name`, `⇄ A/B`), the line of a Chats card and of the bottom row (`title / age / state / folder / account / #id`), the lists of the telemetry line, the Call Room lines, the list after the at sign, the folded line of a tool call, the title of the approval window and of the Local LLM search, the mark of a local browser tab.
2. The hint of the mention list says `Tab or click to insert`.
3. The terminal draws the centred dot of the DEC graphics set as the bullet U+2022; a slash would be another picture there.
4. The tests read the new words.
5. The rule: `tests/test_no_hidden_characters.py` refuses the character in every tracked text file, written or spelled as an escape (`\u{...}`, `\u00..`, the HTML names). It has no allowlist. It runs on every commit.
6. The documents: the same replacement in the 30 documents, so that the rule holds for the whole tree.
7. Components: `lico-calls 0.0.6`, `lico-gui-transcript 0.0.5`, `lico-vt 0.1.1`.

## Personal data and security

Nothing is stored, sent or asked that was not before. Only drawn words change. The message a Call Room delivers to a program now names the room `A / B`.

## Out of scope

- What programs and people wrote: a conversation that holds the character is drawn as it was written, and the summary cards of older Call Rooms in kept records keep their old title.
- The two binary picture files.
- Words beyond the separator: no word of a tab or a card was removed.

## Checked by

| Criterion | Checked by |
|---|---|
| No tracked text file holds the character, written or spelled | `tests/test_no_hidden_characters.py` (the new test on the tree) |
| The scan names the file and the line, and leaves a slash, the name of the character and other dots alone | `tests/test_no_hidden_characters.py` (the new test on a made tree) |
| The rule is red on the tree of `main` | the run kept in the scratch folder |
| The window, the components and the host say the new words | their unit tests and the test files of the suite that read the words |
| The width of the bullet in the terminal is one | `components/vt/tests/contract.rs` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the replacement in code, tests and documents, the two places by hand
- [x] S2 the rule test
- [x] S3 component versions, version, documents, receipts, gate, report
