# M28-P05b Plan: The Text Of What The Programs Say Becomes A Component (`lico-text`)

- Status: in_progress (2026-12-11; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (all steps done; 1.0.0 was the draft before the move)
- Branch: `phase/M28-P05b-text-component`, on `main` (`3c6cc48`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05 (`lico-zstd 0.0.1`) and its survey of `records`
- Version of the program: raised by one patch (0.9.49) in the last step; the component starts at `lico-text 0.0.1`

## What this phase is for

The survey of P05 found that the readers of the programs' records (`records`, `provider_record`, `agy_store`) stand on a small cluster of pure text code that sits in the wrong places: the line reader of provider output (`lines.rs`), the table of marks (`marks/`), the rules for lines of an agent (`leads.rs`), and the three functions that clean and cut untrusted text (`sanitize`, `strip`, `clip`), which live inside the Codex adapter (`codex.rs`) though thirteen other files use them. This phase gathers them into one component below everything, so that the readers (P05c) and the three per-program adapters (P06) depend on a component and no longer on `codex.rs`. The owner's picture (2026-12-11) is that each of Claude, Codex and agy has its own tools and adapter; this is the shared floor under them.

## SEEN IN CODE (2026-12-11)

- `lines.rs` (555 lines, 13 tests): imports `lico_util::size` and `serde_json` only; used by `core.rs`, `codex.rs`, `claude.rs`, `provider_record`, `agy/{map,mod,conn}.rs`.
- `marks/` (`mod.rs`, `table.rs`, `openers.rs`; 6 tests): no host import; used by `leads.rs` and one test of `continuation`.
- `leads.rs` (345 lines, 13 tests): imports `marks`, and `codex::{clip, sanitize, strip}`; used by ten files.
- `sanitize`/`strip`/`clip` (about 90 lines in `codex.rs`, one test, the invisible and reordering characters): use `lico_util::shape::dropped`; used by `call_room`, `transfer`, `echo`, `mention`, `claude`, `records`, `calls`, `chats/seed`, `agy/map`, `agy/conn`, `leads`.
- No thread, file, socket or host type is named by any of them.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | The text of what the programs say, before it is shown or kept: read a program's output line by line with a bound, keep a cut line cut and name it, clean untrusted text of escape sequences and control characters, cut it at a byte bound on a character boundary, and tell a line of an agent from the host's own. It owns no file, no session and no policy of any program. |
| Public API (names SEEN, paths PROPOSED) | `lico_text::{sanitize, strip, clip}`; `lico_text::lines::{Line, Next, read_line, lines, plain, omitted_line, cut_info, split_cut, with_note, shown, has_cut, image_size, image_line, CUT, HEAD}`; `lico_text::marks::{covers, opens, RANGES}`; `lico_text::leads::{TAG, reserved, agent_line, defuse, agent_record, agent_text, Cleaned, invisible, ignorable}`. |
| Invariants and errors | A cleaned text holds no escape sequence, no hidden or reordering character (joiners stay); a clip never cuts inside a character; a line over the bound is cut and says so, never dropped quietly; a line of an agent never reads as one of the host. Nothing panics on any bytes. |
| Dependencies | `lico-util` (`size`, `shape::dropped`), `serde_json`. Nothing of the host. |
| Versioning | A change of what is removed, cut or marked is a new version; the host pins `=0.0.1`. |
| Contract tests | one for `sanitize`/`strip`/`clip`, one for `lines::read_line` and `Next`, one for `marks`, one for `leads` (the tag, a forged record). |
| Pattern | A facade over four modules that were already independent; a move, no port is needed. |

## Steps

1. [x] S1 `components/text/` (manifest, `SPEC.md`, `src/lib.rs` with the three functions and their test, `lines.rs`, `marks/`, `leads.rs` moved verbatim, `tests/contract.rs`).
2. [x] S2 The host: the callers are rewritten by prefix (`crate::lines::` to `lico_text::lines::`, `crate::leads::` to `lico_text::leads::`, `crate::codex::{clip,sanitize}` to `lico_text::{clip,sanitize}`); `lib.rs` loses `mod lines`, `mod leads`, `mod marks`; the testmap lines of the three modules are deleted; `tests/test_selection.py` names the component.
3. [x] S3 Receipt, `check`, `graph`, `verify`.
4. [x] S4 Measure as in P01 to P05 and survey the next cut (P05c).
5. [x] S5 Patch 0.9.49, CHANGELOG with the measure, the report, the milestone row.

## Acceptance

The component builds and tests alone; every moved test is still there (the count before and after is in the report); the host tests are green; the cold host test build is not larger than 1,259 MiB; the release program links at 0.9.49; `drift check` is run before publication.

## Personal data and security

The cleaning of untrusted text is a security property (a record is one line; an escape sequence from a program cannot reach the terminal; a hidden character cannot forge a mark): the moved tests and the contract tests pin it. No secret, no network, no path.

## Manual inspection

No screen changes. The check is the real run of the Python tests that read agent text through the host (the suite).

## Risks, said to the owner

- Thirteen files change an import: mechanical, compiler-checked.
- A name made `pub(crate)` for another module of the host (`strip`, `invisible`, `ignorable`, `RANGES`) becomes `pub`; that is the cost of the cut and is listed in the report.

## What changed against the plan (found while doing it)

- A test in `leads.rs` read the shared fixture `tests/fixtures/provider_text.json` (also read by two Python tests) by `include_str!`. A test of a component reads nothing outside it, so that one test moved to the host as `lead_table_tests` (test-only module); the other 12 tests of `leads.rs` moved with the code.
- The generators of the two tables (`lico_protocol/gen_unicode_marks.py`, `gen_unicode_openers.py`), their Python mirrors and `tests/test_mark_table.py` named the old place of the Rust tables; they name `components/text/src/marks/` now. A file inside a component also selects the test that reads it by path (`src/lico_measure/testmap.py`, tested in `tests/test_selection.py`): before this, the component branch of the selection ignored the `[[sources]]` of a component file.
- The window names `lico_text::leads::{TAG, agent_text}` itself (a dependency of `lico-gui`), so `spec/host-gui.md` lists 18 modules and 46 names instead of 19 and 48.
- The biggest cycle of the hubs went from 54 to 53 modules; the two guards in `tools/xtask/tests/tools.rs` were lowered with it (a downward ratchet).
