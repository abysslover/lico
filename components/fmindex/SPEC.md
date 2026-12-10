# lico-fmindex 0.0.1 - specification

Written in M26-P01 (the first crate cut out of `lico`; the plan is `doc/plans/202612/20261210/20261210_04_M26-P01_first_crate_fmindex_plan.md`), after the interface specification of the plan, which the owner approved with the answer A of the card OD-220 and the chat word of 2026-12-10. This file is the contract: `src/tests.rs` states each line below as a test, and the host relies on nothing that is not written here. The first version is `0.0.1` (the version rules: `spec/versioning.md`).

## Purpose

An FM-index over a list of documents: which documents of a corpus hold a word, found without reading them; the file format of the index and its check; the read-only map of an index file. It owns nothing else: no corpus, no text folding, no search policy, no file layout of a Bot.

## API

| Name | Meaning |
|---|---|
| `const SEPARATOR: u8 = 0xFF` | ends a document in the text of the index |
| `const TERMINATOR: u8 = 0x00` | ends the text of the index |
| `const CHECKPOINT: usize = 1024`, `const SAMPLE: usize = 32` | the rows between two counts, and the distance between two kept positions of the suffix array |
| `struct Fm<B = Vec<u8>>` | the index; `B` holds its image (a `Vec<u8>` built or read, or a `Mapped` file) |
| `Fm::build(docs)`, `build_with(docs, checkpoint, sample)` | builds an index of documents (byte strings with no `0x00` and no `0xFF`) |
| `Fm::open(image: B) -> Result<Fm<B>, &'static str>` | the index of an image, every field of it checked |
| `as_bytes`, `to_bytes`, `image` | the image of the index: the bytes of the file |
| `docs`, `range`, `count`, `position`, `doc_of`, `documents(pattern, max_rows) -> Found`, `checksum(&[u8]) -> u64` | the questions and the checksum of the file |
| `struct Found { docs, rows, complete }` | the documents that hold a pattern, how many places were looked at, and whether that was all of them |
| `struct Mapped`: `open(&File)`, `release`, `resident_permille`, `AsRef<[u8]>` | a whole file mapped read-only; `Send + Sync` |

The public names of `src/lib.rs`, `src/mapped.rs` and `src/testing.rs` are exactly these and the test support below; `the_public_names_are_exactly_these` types every name and reads the sources, so a name that is added, dropped or changed in its signature stops the tests.

## Test support (the feature `testing`)

Off by default; a consumer turns it on in its `[dev-dependencies]` only, so the production binary holds none of it. It is part of the contract: `Fm::from_bytes(&[u8])` (a copy of an image, for tests that read a file themselves), `Fm::len()` (the length of the text), `Fm::places(pattern)` (every place, to compare with a plain scan), `Fm::with_the_kept_rows_moved()` (an index that passes every check yet is not whole: the state a bug of a build or a file made by hand could leave), and `testing::mapping_of(address)` (what the system says of a map: its resident kilobytes and flags).

## Invariants

- **I1** an answer of the index equals the answer of a naive scan of the documents (`count`, `places`, `documents`), for any pattern without `0x00` or `0xFF`; a word is found where it is, in a longer word too.
- **I2** a word is never found across two documents, nor by its separator or the terminator.
- **I3** `to_bytes` then `open` (or a map of the file) gives an index that answers the same.
- **I4** a file that was cut, changed or of another kind is refused by name and never answers: the structure of every field is checked before use, and one checksum covers the file.
- **I5** no panic on any input bytes: a cut or flipped image is an `Err`, or an index that answers (wrongly perhaps, never by a panic).
- **I6** the map is read-only and private; a `Mapped` is `Send + Sync`; it gives its bytes as a slice for as long as it lives.
- **I7** an index that passes the checks but is not whole says so: `Found.complete` is false and `position` is `None`, and the caller must not take the documents for all of them.

## Errors

- **E1** an error is a `&'static str` word, and the words are part of the contract; there are eleven: `alloc_failed`, `checkpoint_not_power_of_two`, `corrupt`, `empty`, `map_failed`, `reserved_byte`, `sample_must_be_positive`, `terminator_not_unique_last`, `text_too_long`, `unreadable`, `version`. `the_error_words_are_these` reads the sources for them and makes each word a caller can reach happen (the others need a failed allocation, a failed system call or a text of 2 GiB).

## Dependencies and direction

None (std only; the five C functions of the map are declared by hand). Used by `lico` only: `lico` depends on `lico-fmindex`, never the other way.

## Versioning rule

Semantic, and the first version is `0.0.1`. Major: the contract breaks (a public name, an error word or the file format). Minor: the contract grows. Patch: nothing in it changes. A version that does not change the contract needs no change in the host: the host pins the version it was built against and takes a new one on purpose. The rules for who may raise which number are in `spec/versioning.md`.

## Contract tests (`src/tests.rs`, 23)

| Test | Lines |
|---|---|
| `the_public_names_are_exactly_these` | API, test support |
| `the_error_words_are_these` | E1 |
| `a_cut_or_flipped_image_is_an_error_and_never_a_panic` | I5 |
| `every_place_of_every_pattern_equals_a_naive_scan_for_small_and_usual_blocks`, `korean_words_are_found_where_they_are_and_in_longer_words`, `no_documents_and_empty_documents`, `the_documents_are_distinct_in_order_and_a_cut_is_said` | I1 |
| `a_word_is_never_found_across_two_documents_nor_by_its_separator` | I2 |
| `a_file_round_trips_and_answers_the_same_and_is_not_big`, `a_mapped_file_answers_what_the_index_in_memory_answers_and_after_its_pages_were_let_go` | I3 |
| `the_checksum_sees_a_change_of_any_bit_at_any_length_and_a_cut_a_growth_or_two_words_that_traded_places`, `a_file_that_was_cut_or_changed_is_refused`, `a_file_made_by_hand_with_a_good_checksum_is_refused_by_its_structure`, `a_file_that_is_empty_cut_or_changed_is_refused_through_a_map_too`, `a_reserved_byte_and_a_bad_parameter_are_refused` | I4, E1 |
| `a_mapped_index_is_asked_by_threads_at_once_and_shows_no_bytes_in_a_failed_test`, `a_mapped_file_is_advised_for_reads_in_no_order_and_gives_its_pages_back_when_let_go_of` | I6 |
| `an_index_that_is_not_whole_says_so_and_never_panics` | I7 |
| `the_suffix_array_of_nothing_and_of_one_byte`, `a_text_without_one_terminator_at_its_end_is_refused`, `a_text_must_be_shorter_than_two_to_the_31_minus_one`, `the_suffix_array_equals_a_naive_sort_on_small_and_tricky_texts`, `long_runs_and_periodic_texts_have_the_right_suffix_array` | the suffix array under I1 and E1 |
