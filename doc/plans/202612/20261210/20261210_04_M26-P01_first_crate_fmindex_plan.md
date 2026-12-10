# M26-P01 Plan: The First Crate Cut Out Of `lico`, `fmindex` (The Pilot Of The Split)

- Status: in_progress (2026-12-10; Approved: the owner's answer A of the card OD-220 and the chat word "진행" of the same day; the prefix `phase/M26-P01-` was given the same day, "그 다음에 접두어 시작")
- Version: 1.0.3 (1.0.3: what a split means, in the owner's words of 2026-12-10, is written as rules and the steps follow them; three corrections found by reading the code: `from_bytes` is test-only, the error words are eleven, the test-support names are five; 1.0.2: the version rules live in spec/versioning.md and are enforced by a test, not in a dated note; 1.0.1: the first version of the component is `0.0.1` by the owner's word and the rules are written down in the version rules note; 1.0.0: the first plan)
- Branch: `doc/M26-P01-plan` (this note; local, not pushed); the code branch will be `phase/M26-P01-fmindex-crate` after the prefix
- Milestone: M26, the split of the `lico` crate (the milestone note follows this plan; the rules are the accepted [component rules](../../../product/202611/20261114/00001_component_rules/component_rules.md) of M15)
- Follows: the Phase 0 report (private handoff folder `componentsplit/phase0/PHASE0_REPORT.md`, 2026-12-10), the card OD-220 (answer A: `fmindex` as a pilot, then the `gui` crate), the plan M15-P03 (the precedent: `png`)
- Version of the program: the next free patch when it is built

## The owner's words (2026-12-10)

The gate of the commit is heavy because the whole crate is rebuilt and retested; split the crate, now. The card OD-220 was answered A: cut `fmindex` first as a pilot (about 1 percent of the build), then go straight to the `gui` crate. The chat word was "진행".

## What the split means (the owner's words, 2026-12-10)

Cutting a crate is worth doing only if the owner of the module and the owner of the host can each work without the other. The owner said: the module and the host each keep their own specification and contract documents; the host does not care how the logic of the module changed as long as the API did not; the module guarantees its behaviour; and the tests go with the module, finished there, so that the host does not do them again and has only the least tests of its own. These become the rules of this pilot, and of every component after it:

1. **Two documents, one contract.** The component's `SPEC.md` says what it promises (API, invariants, error words, versioning, the test-support names). The host side says what it relies on: one short `Uses` list (the names of the component it calls, the version it pins) kept with the host's own spec, so a change in either is a change of a named line.
2. **Behaviour is proved in the component.** Every test of what the index does (answers equal a naive scan, damaged files refused, the map) lives in the component and its receipt is the proof. The host's gate does not run them again: a change of the host alone runs no component test (the receipt is valid); a change of the component runs its tests, and the tests of the host's thin use of it.
3. **The host keeps only tests of its own logic.** After the move each test of a consumer (`bot_index`, `bot_corpus`, `hist_corpus` and their tests) is looked at once: a test that checks what the consumer does with an answer stays; a test that really checks the index (the same relationship the component already pins) is shown to be covered by a named component test and then moves or goes with that proof written in the commit. No test is deleted or weakened without that proof.
4. **A change inside is not the host's concern.** A patch of the component that keeps its API (and its test receipt) does not make the host retest; the host takes a new version on purpose by changing its pin (the version rules, [spec/versioning.md](../../../../spec/versioning.md)).
5. **Test support is part of the contract.** The few helpers the host's tests need (`from_bytes`, `len`, `places`, `with_the_kept_rows_moved`, `mapping_of`) are the component's fault-injection names behind the feature `testing`; they are listed in `SPEC.md` and in the names test, so the host does not reach into anything else.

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
| API: functions | `checksum(&[u8]) -> u64`; `Fm::build`, `build_with(docs, checkpoint, sample)`, `open(image: B)`, `as_bytes`, `to_bytes`, `image`, `len`, `docs`, `range`, `count`, `position`, `doc_of`, `documents(pattern, max_rows) -> Found`, `places`; `Mapped::open(&File)`, `release`, `resident_permille` | SEEN IN CODE |
| Test support | feature `testing` (off by default; only the consumers' `[dev-dependencies]` turn it on), five names: `Fm::from_bytes`, `Fm::len` and `Fm::places` (`pub` but `#[cfg(test)]` only before the move; `from_bytes` is used by `bot_index_tests`), `Fm::with_the_kept_rows_moved` (`pub(crate)`, `#[cfg(test)]`, used by the tests of `bot_corpus` and `hist_corpus_narrow`) and `testing::mapping_of` (`pub(crate)` in `tests.rs`, used by `hist_corpus_narrow_tests`); never in the production binary (the release build of the program was made without the feature and compiles) | SEEN IN CODE (the three users) / feature PROPOSED |
| Not API | `sais` (the suffix array building), the layout constants of the header, the check functions | SEEN IN CODE |
| I1 | an answer of the index equals the answer of a naive scan of the documents (`count`, `places`, `documents`), for any pattern without `0x00`/`0xFF` | SEEN IN CODE (the tests make every answer equal to a scan) |
| I2 | a word is never found across two documents (a word has no separator) | SEEN IN CODE |
| I3 | `to_bytes` then `from_bytes` (and `open`) gives an index that answers the same | SEEN IN CODE |
| I4 | a file that was cut, changed or of another kind is refused by name and never answers (every field is checked before use; one checksum) | SEEN IN CODE |
| I5 | no panic on any input bytes: a bad image is `Err(&'static str)` | PROPOSED (a fuzz-like test over cut and flipped images) |
| I6 | the map is read-only and private; a `Mapped` is `Send + Sync`; it gives its bytes as a slice for as long as it lives | SEEN IN CODE (the SAFETY comments) |
| E1 | errors are `&'static str` words, eleven: `alloc_failed`, `checkpoint_not_power_of_two`, `corrupt`, `empty`, `map_failed`, `reserved_byte`, `sample_must_be_positive`, `terminator_not_unique_last`, `text_too_long`, `unreadable`, `version` (the last two of the `sais` kind come from `sais.rs`); the words are part of the contract | SEEN IN CODE |
| Dependencies | none (std only; the five C functions are declared by hand); used by `lico` only; layer 0 | SEEN IN CODE |
| Edge to cut | none: the module names no other module | SEEN IN CODE |
| Versioning rule | major = the contract breaks (an API name, an error word, the file format); minor = it grows; patch = nothing in it changes. **First version `0.0.1`** (the owner, 2026-12-10; the rules are in [the version rules](../../../../spec/versioning.md)) | PROPOSED |
| Contract tests | the 20 existing tests move as they are; three new, written and green on the unchanged code in step 2: `the_public_names_are_exactly_these` (API: typed names and a scan of every `pub` item), `a_cut_or_flipped_image_is_an_error_and_never_a_panic` (I5: every cut and every flipped byte, sealed again, then asked), `the_error_words_are_these` (E1: the scan of the eleven words and each word a caller can make happen) | SEEN IN CODE / written |
| Pattern | a plain extraction (no upward edge to invert, so no port), plus the `testing` feature as the adapter for the consumers' tests | PROPOSED |
| Budget | the default 256 MiB and 30 s, to be confirmed by `cargo xtask test fmindex` | PROPOSED |

## What the pilot must also settle (found by Phase 0; each is its own commit)

1. **The identity of the program** (version and commit, 8 files; `build.rs` marks `-dirty` from the package folder only): a change under `components/` must mark the build dirty and move the commit. Check that a component change does.
2. **The test map**: `tests/testmap.toml` runs `cargo test --bin lico <module>::` for a module; after the move its line points to the component (`cargo xtask test fmindex`, skipped when its receipt is valid). Add a check that **a filter that selects 0 tests fails the run** (today it passes), so a module that moved cannot leave a silent empty test.
3. **The hook**: the suite's hash over `src/host/hostd/` must stay right, and a change only under `components/fmindex/` must select only the component and its consumers' tests.
4. **The 800-line check** does not look under `components/` (two files already stand at 911 and 854 lines). The pilot's files are all under 800; making the check see `components/` and splitting those two files is **its own phase** (P02), named here so it is not forgotten. No exception is made.

## Steps (small green commits; a move and a behaviour change never share a commit)

- [x] 1. This note; the prefix word; the branch; the milestone note of M26.
- [x] 2. Pin the present: the 20 tests green on the unchanged code (receipt noted); the three new contract tests written against the code where it is, each shown to fail under a hand mutation before it counts.
- [x] 3. The move to `components/fmindex/` (a move only): `Cargo.toml`, `SPEC.md`, the sources and `tests.rs`; `lico` depends on `lico-fmindex` (path and version); the imports `crate::fmindex::` of the six files become `lico_fmindex::`; `unified.rs` loses the `mod`; the five test-support names behind the feature `testing`; the label `"fmindex/mod.rs"` of the two constants in `ipc/bots_spec_tests.rs` follows the file.
- [x] 3b. The consumers' tests looked at once (rule 3 of the split): a list of the tests of `bot_index`, `bot_corpus`, `hist_corpus` that check the index and not the consumer, each with the component test that already covers it or the reason it stays; the host's `Uses` list written beside its spec (rule 1). Nothing is deleted without the named proof.
- [x] 4. The manifest check (taught the first-version rule: a new component at any version but `0.0.1` is refused, with a test of both cases), the graph (`cargo xtask graph` shows `fmindex` as a component with no edge into `lico`), `cargo xtask test fmindex --record`, `RECEIPT.json`.
- [x] 5. The test map: the line of `fmindex`; the check that a filter selecting 0 tests fails; the hook selects by component (items 2 and 3 above): a change of the host alone runs no test of the component, a change under `components/fmindex/` runs its tests (rule 2).
- [x] 6. The identity (item 1 above), shown by a build after a change under `components/` only.
- [x] 7. The measure: the largest build process of a rebuild of the test profile before and after (`/usr/bin/time -v`, with a real change of a source file, not a new file), the test binary size, the time of the hook's test run; the numbers are said as measured, the saving is expected to be small (about 1 percent of the lines), and the model of Phase 0 (linear in lines) is checked against it.
- [ ] 8. The version of the program (the next free patch), the CHANGELOG, the release binary rebuilt and relinked; the report with the numbers, the mutations and the deviations.

## Audit of the consumers' tests (step 3b, rule 3 of the split; done 2026-12-10)

Every test of `bot_index_tests.rs` (20), `bot_corpus_tests.rs` (13), `hist_corpus_tests.rs` (15) and `hist_corpus_narrow_tests.rs` (12) was looked at for what it pins. Only the places where a test reaches the index itself are listed; the others do not touch it.

| Test | How it touches the index | Verdict |
|---|---|---|
| `bot_corpus_tests`: `a_segment_is_used_only_when_it_is_the_file_the_manifest_says` (`Fm::build(...).to_bytes()` of another text) | a different valid image is the fixture for "the manifest says another file" | stays: it pins the host's check of length and checksum against its manifest, not the index |
| `bot_corpus_tests`: `narrowing_keeps_exactly_the_files_...`, `a_file_that_is_not_covered_...`, `the_deadline_...` | `Fm::build` as a fixture; the model of the narrowing is written in the test from the rule of the host | stays: the relationship is the host's narrowing rule, the index is only the thing that is asked |
| `bot_corpus_tests`: `an_index_that_is_not_whole_narrows_nothing`, `hist_corpus_narrow_tests`: `an_index_whose_walk_is_not_whole_tells_no_conversations_apart` | `with_the_kept_rows_moved()` (the fault-injection name of the contract) | stays: it pins what the host does when the answer cannot be trusted (it keeps every file); the component pins that such an image is refused or answers are never wrong (contract tests `a_cut_or_flipped_image_is_an_error_and_never_a_panic`, I1-I5) |
| `bot_index_tests`: `what_the_search_hides_the_index_does_not_hold...` (`Fm::from_bytes`, three `count`s) | reads the segment the host wrote and counts a hidden word, a marker and a plain word | stays: it pins what the host puts into the index (redaction), not how the index counts; the count is the oracle of the component's naive-scan tests |
| `hist_corpus_tests`: the packer test (`checksum`, `docs`, `count`) | reads the unit the packer wrote | stays: it pins the unit file the host writes (its manifest sum, its docs, the text that is too long being left out) |
| `hist_corpus_narrow_tests`: the resident-share test (`mapping_of`) | the mapped file's share in memory | stays: it pins the host's let-go after use; the mapping itself is the component's I7 |
| `ipc/bots_spec_tests`: the constants of section 11 | `CHECKPOINT`, `SAMPLE` | stays: it pins the spec against the component's constants |

Result: **no test checks a relationship that the component already pins, so none moves and none goes; no test was deleted or weakened.** The count of unit tests of `lico` stayed at what the move left (2,411; the 23 moved at the move). The host's `Uses` list is section 13.1 of `spec/bot-index.md` (rule 1).

## Measured (step 7, 2026-12-10)

Method: `private/scratch/202612/20261210/00004_m26_p01_measure/measure.sh`. Two detached worktrees, one at `464af46` (the commit before the move: `fmindex` inside `lico`) and one at `1ce5ddf` (after: `lico-fmindex` a component), each with its own target folder; `cargo test --bin lico --no-run --locked --offline` under `pri-heavy` with the suite's two compile jobs, wrapped in `/usr/bin/time -v` (the largest resident set of any process of the build, `ru_maxrss` of the children). The rebuilds follow a real edit (one comment line appended to the existing `bot_find.rs`, reverted afterwards). One run of each; the two runs of the unchanged text (the rebuild after the edit and the rebuild after the revert) differ by 27 MiB, so differences under about 2 percent are not to be read.

| Measure | Before | After | Change |
|---|---|---|---|
| largest build process, cold build | 2,337.5 MiB | 2,322.5 MiB | -15.0 MiB (-0.6 %) |
| largest build process, rebuild after an edit of a host source | 1,615.6 MiB | 1,608.5 MiB | -7.1 MiB (-0.4 %) |
| largest build process, rebuild after the revert of the edit (same text as the commit) | 1,588.4 MiB | 1,589.9 MiB | +1.5 MiB |
| largest build process, rebuild after an edit of the component source | not applicable | 1,534.0 MiB | one run, inside the noise |
| wall time, cold build (2 jobs) | 1 min 42.9 s | 1 min 41.8 s | -1.1 s |
| wall time, rebuild after an edit of a host source | 6.98 s | 7.14 s | +0.16 s |
| test binary | 135,269,304 bytes | 134,930,648 bytes | -338,656 bytes (-0.25 %) |
| unit tests that ran in `lico` | 2,420 (2,419 passed, 1 failed) | 2,397 (2,396 passed, 1 failed) | -23, exactly the tests that moved |
| wall time of the unit tests | 40.7 s | 40.1 s | -0.6 s |
| lines of the host moved | 1,490 of 131,204 (1.1 %) | | |

The one failure in each tree is the same test (`helper::tests::the_host_is_unchanged_by_jobs`): it needs the release program, which a bare worktree has not built (the suite builds it). It is an artifact of the method, equal on both sides, and not a result.

What it says: the saving is what the plan expected, **about 1 percent of the lines and no measurable change of the build** (the model of Phase 0, linear in lines, predicts -1 percent; the measured -0.4 to -0.6 percent is inside the noise of the method). The pilot does **not** bring the gate under its bound: a rebuild after an edit of a host source still peaks at about 1,610 MiB against 1,536 MiB, and the bound stays. That is the answer the pilot is for: a component of this size cannot move the bound, so the `gui` crate is the next phase, by the card OD-220.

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
