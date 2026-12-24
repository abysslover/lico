# M30-P14 Plan: The small files of the kernel are held by its own tests

- Status: done
- Version: 1.0.0
- Branch: `phase/M30-P14-the-small-files-of-core-are-solid`
- Base: `main` (`b40f4808`, `lico 0.10.12`)
- Target release: `0.10.13`
- Approved: the owner's word of 2026-12-24 on the report of M30-P13, "다음 단계 진행" (go on with the next step), which that report named: make the sources of `lico-core` solid, the small files first; and the standing word to go on and to publish without waiting.

## Problem

M30-P13 built the measure and found that the owner's condition ("when the contract is solid, a change of the kernel must not run most of the suite") does not hold for `lico-core`: its own tests noticed 219 of 448 small changes (48.9 %), and 3 of its 17 source files were solid. A change of any other file of it still runs the tests of the 51 modules of the host that name it, and rightly so.

Two things are left from M30-P13 itself:

- **A gap of the measure, found after the publication.** The scratch folder of a caged run was "emptied before each run" with errors passed over. A test that leaves a folder it locked (mode 0: the tests of the folder operations and of the local model do, to see a refusal) left that folder there for the next run and after the measure. The sentence in the report of M30-P13 was not wholly true.
- **The timing run was not a check.** The tests of a component are run once in every copy and then once more to learn how long they take. The end of that second run was not looked at: tests that pass once and fail when they are run again in the same place would have given every change as noticed.

## Measured before the design (`survey_caged_all.log` of M30-P13)

| File of `lico-core` | Built | Noticed | Not noticed |
|---|---|---|---|
| `echo.rs` | 14 | 13 | 1 |
| `pending_state.rs` | 2 | 1 | 1 |
| `stamps/mod.rs` | 41 | 40 | 1 |
| `stamps/approx.rs` | 14 | 12 | 2 |
| `hooks.rs` | 5 | 2 | 3 |
| `wire.rs` | 35 | 31 | 4 |
| `log.rs` | 103 | 76 | 27 |
| `peer_turn.rs` | 42 | 0 | 42 |
| `core.rs` | 91 | 11 | 80 |
| `session.rs` | 79 | 11 | 68 |

Reading each change that went unnoticed gave two kinds:

- **A branch that no input can reach, or a change that changes nothing** (4 of the 12 of the six small files, 2 more of `log.rs`). No test can notice these, so the answer is to take the branch away, with the reason:
  - `echo.rs`: the loop left at the twelfth line by a `break` at its top; `continue` there does the same (every later turn meets the same test). The loop takes twelve pieces at most instead.
  - `stamps/mod.rs`: `fail` said its line only `if !self.broken`, but both callers return before it for a book that is broken. The test is gone.
  - `wire.rs`: `compact.is_empty() ||` after a line that was already found not empty.
  - `log.rs`: a segment with no record is passed over by both readers; such a segment is only ever the last one (the next line fills it) and its file is empty, so reading it gives the same nothing.
- **A rule with no test in the component** (the rest): the tests are in the host, from before the move of M28-P07, or nowhere.

## Design

1. **The measure empties its scratch truly** (`solid._empty`): what a run left is made writable first (no link is followed) and then removed; what cannot be removed is an error, not passed over. The scratch of every copy is also taken away when the measure ends, whichever way it ends.
2. **The second run is a check**: tests that passed once and not again stop the measure with that sentence.
3. **The six small files and `log.rs`, `peer_turn.rs` get the tests of their own rules, in the component**:
   - `wire`: the decision "the peer is the owner" as a function of what the system answered (`same_owner`), since a peer of another user cannot be made in a test; a long line that shows nothing gives no title; an interrupted read is asked again and any other failure gives the hash of nothing.
   - `pending_state`: how a request is named in the words of a refusal; the bytes a request held are given back.
   - `stamps/approx`: a request for a few lines asks only the files that hold them (and the one before); an empty segment does not end the estimate.
   - `hooks`: what the kernel answers when no part has a word (nothing is removed, no tool is offered), and that the first part that serves a tool decides.
   - `peer_turn`: the whole of its rules (13 tests): who is answered, who waits and how many, a call id that comes later, a cancelled call, a failed send, the bounds of a reply, what a turn that ends tells, the turns that are still to end.
   - `log`: what a restart finds (a cut record, a wrong number, a missing segment, a segment out of its place, a torn end with no record lost, a segment with no whole record, a log that begins later), what goes into memory, the segments of a log in memory, and what a reader opens.
4. **No test is written against a change; each states a rule in words a reader of the component would give.** Where the only way to "notice" a change was to look at a private field, the field is one whose meaning is the rule (`dirty`: something waits for a sync).
5. **Not in this phase**: `core.rs` and `session.rs` (148 changes not noticed: their tests live with the host and need its modules through the two ports), and `lico-creds`.

## Steps

- S1 the measure: `_empty`, the end of the measure, the second run; tests and red runs.
- S2 the dead branches (4 places) and `same_owner`.
- S3 the tests of the six small files.
- S4 the tests of `peer_turn`.
- S5 the tests of `log`.
- S6 the measure of `lico-core` in the cage; the records; the pinned count.
- S7 versions (`lico-core` and `lico` by one patch), documents, gate, commit, publication.

## Acceptance

| Criterion | Checked by |
|---|---|
| A locked folder a run left is gone before the next run and after the measure | `tests/test_selection_solid.py` (the cage test), red runs |
| Tests that do not stand a second run stop the measure | `tests/test_selection_solid.py` |
| The eight files are solid in the caged measure | `survey_core_*.log`, `tests/solid.toml` |
| Every record of the tree is of the tree as it is | the guard in `tests/test_tab_press_rule.py`, `solid verify --since main` at publication |
| No ratchet raised, no file over 800 lines, the gate inside its limits | `tests/test_selection.py`, `tests/test_size_ratchet.py`, the gate log |

## Personal data and security

No endpoint and no stored user data change. The tests write under the temporary folder of the run only. The changed sources of the measure run in the cage, as since M30-P13; no source changed on purpose is built or run outside it.

## Manual inspection

Nothing a person sees changes: no window, no word of the host. The numbers of the measure are the thing to look at (`survey_core_*.log` and the table of the report).
