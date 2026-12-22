# M29-P20 Plan: A tab that is opened again stands last

- Status: done
- Version: 1.0.0
- Branch: `phase/M29-P20-reopened-tab-last`
- Base: `main` (`555d17a`, `lico 0.9.95`)
- Target release: `0.9.96`
- Approved: the owner's answer of 2026-12-22 to the card OD-235 (option B: the last place, as a new tab; no other tab moves when a tab is opened, only closing a tab moves the ones after it), and the owner's chat message of 2026-12-22 (push and merge without waiting for an approval, and go on).

## Problem

Since `0.9.93` a tab that was closed and is opened again from Chats comes back to its old place, in the middle of the strip, and every tab after it moves one place to the right. The key `Alt+1..9` then reaches another tab than before. The owner chose the other rule: the tab that comes back is the last one, as a new tab is, so that opening a tab never moves another tab.

## What was found

- The host clears the mark of a dismissed tab in five places: a resume (`session.resume`), a chat that is opened while a tab already holds it (`session.create` with `resume_id`), a change of account (`session.rebind`), an input of the person, and a leading mention of the person. None of them moved the session in the list.
- The window opens a dismissed tab in two ways (its card in Chats, and any choice of its line); it showed the tab at once, before the host answered, at the old place.
- A dismissed tab can be in front without the host knowing of it (a conversation of `agy` opened from its card starts no program until the first input). The window drew that tab at its old place too.

## Deliverables

1. The host: one function, `lico_core::core::open_tab`, clears the mark and puts the session last in the list; the five places go through it. The registry is written in the order of the list, so a restart keeps it. A session whose tab is open is not moved by any of the five.
2. The window: a dismissed tab the person opens stands last at once, before the host answers; a dismissed tab that is only in front (the host was told nothing yet) is drawn last too, so that nothing moves when the host hears of it. With no tabs shown (the list alone) the lines keep the order of the host.
3. Components: `lico-core 0.0.9` (the new name), `lico-calls 0.0.5` (an input or a mention of the person in a dismissed tab opens it through that function).
4. The manual and the change log say the rule.

## Personal data and security

No new operation, no new field, nothing new is stored: the registry holds the same sessions in another order. No caller gains anything; the five places are open to the callers they were open to.

## Out of scope

- A pinned Bot stays the first tab when its tab is opened again: the pin decides, as before.
- A tab that is dismissed and only looked at can still be dragged; it stays the last tab until the host hears of it, whatever the drag asked for.
- The tabs of the browser and of the terminals: they have no dismissed state.

## Checked by

| Criterion | Checked by |
|---|---|
| `open_tab` clears the mark, puts the session last, leaves an open tab where it is, and the registry is written in that order | `src/host/hostd/src/place.rs` (unit test) |
| A real host: a dismissed tab keeps its place in the list, a resume puts it last, said and written | `tests/test_recovery.py` |
| The window: a dismissed tab in front is drawn last, stands there when the host says it is open, the person's opening puts it last at once, an open tab and a line of the list do not move | `src/host/gui/src/gui/attn.rs` (unit test) |
| A real window: the first of three tabs is closed with its cross and opened again from its card; it is the last tab, the two others stand where they stood, the host's list is in the same order | `tests/test_tab_place.py`, pictures kept in the scratch folder |
| Both new checks fail without the change | the run kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the host function and its five callers, the unit test, the real host
- [x] S2 the window rule, its unit test and the test with the real window
- [x] S3 component versions, version, documents, receipts, gate, report
