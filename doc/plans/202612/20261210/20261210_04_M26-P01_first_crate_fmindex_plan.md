# M26-P01 Plan: The First Crate Cut Out Of `lico`, `fmindex` (The Pilot Of The Split)

- Status: in_progress for the plan and the specification (2026-12-10; Approved: the owner's answer A of the card OD-220 and the chat word "진행" of the same day); **no code moves until the owner gives the prefix `phase/M26-P01-`**
- Version: 1.0.2 (1.0.2: the version rules live in spec/versioning.md and are enforced by a test, not in a dated note; 1.0.1: the first version of the component is `0.0.1` by the owner's word and the rules are written down in the version rules note; 1.0.0: the first plan)
- Branch: `doc/M26-P01-plan` (this note; local, not pushed); the code branch will be `phase/M26-P01-fmindex-crate` after the prefix
- Milestone: M26, the split of the `lico` crate (the milestone note follows this plan; the rules are the accepted [component rules](../../../product/202611/20261114/00001_component_rules/component_rules.md) of M15)
- Follows: the Phase 0 report (private handoff folder `componentsplit/phase0/PHASE0_REPORT.md`, 2026-12-10), the card OD-220 (answer A: `fmindex` as a pilot, then the `gui` crate), the plan M15-P03 (the precedent: `png`)
- Version of the program: the next free patch when it is built

## The owner's words (2026-12-10)

The gate of the commit is heavy because the whole crate is rebuilt and retested; split the crate, now. The card OD-220 was answered A: cut `fmindex` first as a pilot (about 1 percent of the build), then go straight to the `gui` crate. The chat word was "진행".

## What this phase is for

`fmindex` saves little. It is cut first **to prove the method at the least cost**, before the large move of `gui`: a second component pair in the workspace, the commit hook and the test map recognising a crate that is not `png`, the version and commit identity of the program still right, the 800-line check, and **a measure of the largest build process before and after** (today MEASURED 1,604 MiB for one rustc of the test profile; the limit is 1,536 MiB and stays). Whatever the pilot finds missing is built in this phase, not left for the `gui` phase.

## What `fmindex` is today (SEEN IN CODE)

`src/host/hostd/src/fmindex/`: `mod.rs` 539 lines, `mapped.rs` 92, `sais.rs` 262, `tests.rs` 451 (20 tests); 1,344 lines. It names no other module of the host (a leaf; the module doc says so and the Phase 0 graph agrees: 0 outward edges, std only). Its own C calls (`mmap`, `munmap`, `madvise`, `mincore`, `sysconf`) are declared by hand in `mapped.rs`, as everywhere in the host, so it needs no dependency. Used by `bot_index`, `bot_corpus`, `hist_corpus` (production) and by `hist_corpus_tests`, `hist_corpus_narrow_tests`, `ipc/bots_spec_tests` (tests); `unified.rs` declares the module.

## The interface specification

| Line | Content | Mark |
|---|---|---|
| Name | component `lico-fmindex` in `components/fmindex/`, library `lico_fmindex` | PROPOSED |
| Purpose | An FM-index over a list of documents: which documents of a corpus hold a word, found without reading them; the file format of the index and its check; the read-only map of an index file. It owns nothing else: no corpus, no text folding, no search policy, no file layout of a Bot. | SEEN IN CODE (module doc) / wording PROPOSED |
| API: constants | `SEPARATOR = 0xFF`, `TERMINATOR = 0x00`, `CHECKPOINT = 1024`, `SAMPLE = 32` | SEEN IN CODE |
| API: types | `Fm<B = Vec<u8>>`, `Found`, `Mapped` | SEEN IN CODE |
| API: functions | `checksum(&[u8]) -> u64`; `Fm::build`, `build_with(docs, checkpoint, sample)`, `from_bytes`, `open(image: B)`, `as_bytes`, `to_bytes`, `image`, `len`, `docs`, `range`, `count`, `position`, `doc_of`, `documents(pattern, max_rows) -> Found`, `places`; `Mapped::open(&File)`, `release`, `resident_permille` | SEEN IN CODE |
| Test support | feature `testing` (off by default; only the consumers' `[dev-dependencies]` turn it on): `Fm::with_the_kept_rows_moved` (today `pub(crate)`, used by the tests of `bot_corpus` and `hist_corpus_narrow`) and `mapping_of` (today `pub(crate)` in `tests.rs`, used by `hist_corpus_narrow_tests`); never in the production binary | SEEN IN CODE (the two users) / feature PROPOSED |
| Not API | `sais` (the suffix array building), the layout constants of the header, the check functions | SEEN IN CODE |
| I1 | an answer of the index equals the answer of a naive scan of the documents (`count`, `places`, `documents`), for any pattern without `0x00`/`0xFF` | SEEN IN CODE (the tests make every answer equal to a scan) |
| I2 | a word is never found across two documents (a word has no separator) | SEEN IN CODE |
| I3 | `to_bytes` then `from_bytes` (and `open`) gives an index that answers the same | SEEN IN CODE |
| I4 | a file that was cut, changed or of another kind is refused by name and never answers (every field is checked before use; one checksum) | SEEN IN CODE |
| I5 | no panic on any input bytes: a bad image is `Err(&'static str)` | PROPOSED (a fuzz-like test over cut and flipped images) |
| I6 | the map is read-only and private; a `Mapped` is `Send + Sync`; it gives its bytes as a slice for as long as it lives | SEEN IN CODE (the SAFETY comments) |
| E1 | errors are `&'static str` words (`unreadable`, `empty`, `map_failed`, and the check words); the words are part of the contract | SEEN IN CODE |
| Dependencies | none (std only; the five C functions are declared by hand); used by `lico` only; layer 0 | SEEN IN CODE |
| Edge to cut | none: the module names no other module | SEEN IN CODE |
| Versioning rule | major = the contract breaks (an API name, an error word, the file format); minor = it grows; patch = nothing in it changes. **First version `0.0.1`** (the owner, 2026-12-10; the rules are in [the version rules](../../../../spec/versioning.md)) | PROPOSED |
| Contract tests | the 20 existing tests move as they are; new: `the_public_names_are_exactly_these` (API), `a_cut_or_flipped_image_is_an_error_and_never_a_panic` (I5), `the_error_words_are_these` (E1) | SEEN IN CODE / new PROPOSED |
| Pattern | a plain extraction (no upward edge to invert, so no port), plus the `testing` feature as the adapter for the consumers' tests | PROPOSED |
| Budget | the default 256 MiB and 30 s, to be confirmed by `cargo xtask test fmindex` | PROPOSED |

## What the pilot must also settle (found by Phase 0; each is its own commit)

1. **The identity of the program** (version and commit, 8 files; `build.rs` marks `-dirty` from the package folder only): a change under `components/` must mark the build dirty and move the commit. Check that a component change does.
2. **The test map**: `tests/testmap.toml` runs `cargo test --bin lico <module>::` for a module; after the move its line points to the component (`cargo xtask test fmindex`, skipped when its receipt is valid). Add a check that **a filter that selects 0 tests fails the run** (today it passes), so a module that moved cannot leave a silent empty test.
3. **The hook**: the suite's hash over `src/host/hostd/` must stay right, and a change only under `components/fmindex/` must select only the component and its consumers' tests.
4. **The 800-line check** does not look under `components/` (two files already stand at 911 and 854 lines). The pilot's files are all under 800; making the check see `components/` and splitting those two files is **its own phase** (P02), named here so it is not forgotten. No exception is made.

## Steps (small green commits; a move and a behaviour change never share a commit)

- [ ] 1. This note; the prefix word; the branch; the milestone note of M26.
- [ ] 2. Pin the present: the 20 tests green on the unchanged code (receipt noted); the three new contract tests written against the code where it is, each shown to fail under a hand mutation before it counts.
- [ ] 3. The move to `components/fmindex/` (a move only): `Cargo.toml`, `SPEC.md`, the sources and `tests.rs`; `lico` depends on `lico-fmindex` (path and version); the imports `crate::fmindex::` of the six files become `lico_fmindex::`; `unified.rs` loses the `mod`; the two helpers behind the feature `testing`.
- [ ] 4. The manifest check (taught the first-version rule: a new component at any version but `0.0.1` is refused, with a test of both cases), the graph (`cargo xtask graph` shows `fmindex` as a component with no edge into `lico`), `cargo xtask test fmindex --record`, `RECEIPT.json`.
- [ ] 5. The test map: the line of `fmindex`; the check that a filter selecting 0 tests fails; the hook selects by component (items 2 and 3 above).
- [ ] 6. The identity (item 1 above), shown by a build after a change under `components/` only.
- [ ] 7. The measure: the largest build process of a rebuild of the test profile before and after (`/usr/bin/time -v`, with a real change of a source file, not a new file), the test binary size, the time of the hook's test run; the numbers are said as measured, the saving is expected to be small (about 1 percent of the lines), and the model of Phase 0 (linear in lines) is checked against it.
- [ ] 8. The version of the program (the next free patch), the CHANGELOG, the release binary rebuilt and relinked; the report with the numbers, the mutations and the deviations.

## Acceptance

`cargo xtask check` and `graph` pass; `cargo xtask test fmindex` inside its budget with a receipt; the 20 moved tests and the new ones pass in the component; the tests of the consumers pass; **no test of the host was deleted or weakened** (the count of tests of `lico` falls by exactly the 20 that moved, and the component runs them); the commit hook passes inside its limits (180 s, 1,536 MiB, 300 s: not raised); the measure of step 7 is in the report; the binary behaves the same (the window tests of the Bot search and `lico find` on a private host).

## Personal data and security

No endpoint and no stored user data change. The map reads a file the host wrote itself; the I4 refusal of a cut or changed index and the new I5 test are the security properties (a bad image is an error, never a panic or a read outside the map). The `unsafe` blocks move with their SAFETY comments unchanged.

## Manual inspection

The owner has nothing to look at (no screen changes); the report carries the numbers of step 7 and the commands that make them.

## Risks, said to the owner

- The saving is small by design; the pilot may show that the gate is still over its limit. That is the answer it is for: the `gui` crate is the next phase, by the card.
- The two helpers behind the feature `testing` are the only change of visibility; if a consumer test needs more, it is named in the report, not opened silently.
- Existing components keep their versions (the version rules forbid lowering them); only the new one starts at `0.0.1`.

## What waits on the owner

The prefix `phase/M26-P01-`.
