# lico-search 0.0.1 - specification

Written for: `lico-search 0.0.1` (M28-P02). The code is the five modules that lived in the host library as `bot_find`, `bot_corpus`, `bot_index`, `hist_corpus` and `hist_pieces`, moved verbatim with their 101 unit tests.

## Purpose

Find words in the files of a folder and in the said text of the conversations of this machine, without opening what cannot hold them: the reading rules and the redaction of secrets, the manifests and segments of an FM-index corpus of a Bot's folder, the units of the conversation index, and the build of an index on a thread of its own. It owns no session, no socket, no lock of the host and no host operation; the host operations (`bots.*`, `find.words`) call it and give it the records it cannot read itself.

## API

The five modules are `pub`; what a caller outside the component may name is the list below (SEEN IN CODE: the names the host and the window used on the day of the move, 71 of them; `tests/contract.rs` names each one). Anything else in a module is the component's own.

| Module | Names | Meaning |
|---|---|---|
| `bot_find` | `Terms`, `Files`, `FileHit`, `LineHit`, `Commit`, `Candidate`; `files`, `commits`, `changed_at`, `snippet`, `redact`, `clean`; the limits `DEFAULT_LIMIT`, `MAX_LIMIT`, `MAX_QUERY`, `MAX_TERM`, `MAX_TERMS`, `MAX_FILES`, `FILE_BYTES`, `READ_BUDGET`, `LIST_BYTES`, `LOG_BYTES`, `LINES_PER_FILE`, `LINE_CHARS`, `WALK_DEPTH`, `TIME`, `GIT_WAIT` | what a query is (one to eight words, all of them must be in a hit), the reading of a folder (the files the project holds, its commits), the snippet of a hit, the redaction of what looks like a secret, the limits of a read |
| `bot_corpus` | `MAX_DOCS`, `MAX_ROWS`, `MAX_SEGMENTS`, `SEGMENT_BYTES`, `MANIFEST_BYTES`, `CORPUS_BYTES` | the manifest and segment files of a Bot's folder index, and their bounds |
| `bot_index` | `Tuning`, `Note`, `Place`; `files`, `building`, `build_now`, `forget`, `lower_priority` | the index of a folder made in the background (one build at a time, at the lowest priority) and the search that uses it |
| `hist_corpus` | `Manifest`, `Packer`, `Stamp`, `Unit`, `Kind`; `dir`, `load`, `store`, `make_dir`, `handle_ok`, `warm`, `sweep`, `cover`, `narrow`, `usable`, `doc_text`, `read_open_text`; the bounds `DOC_BYTES`, `MAX_DOCS`, `MAX_UNITS`, `MANIFEST_BYTES`, `NARROW_WORDS`, `OPEN_TEXT_BYTES`, `READ_BYTES`, `UNIT_BYTES`; with the feature `testing`: `forget`, `opened_in` | the conversations of this machine as FM-index units of a fixed size of said text, their manifest, the narrowing of a search by the rarest word |
| `hist_pieces` | `Pieces`, `PIECES_TEXT`, `MAX_PIECES`; `bound` | the pieces of a record longer than a search opens, named in the manifest |

## Invariants

All of them are what the 101 unit tests pin today and none changes with the move.

1. **The index never answers.** It only tells which files or conversations cannot hold every word; everything it leaves in is read and judged by the plain search, so the answer with an index equals the answer without it, whatever the index holds (a segment or unit that is cut, changed or missing covers nothing).
2. **A query is one to eight words and a hit holds all of them**; letters are folded one for one, so a text and a query fold the same way and the place of a hit in the folded text is its place in the original.
3. **What looks like a secret is redacted before it is indexed or shown.**
4. **The files written are private** (files 0600 in folders 0700) and a file that does not match its checksum is not read; an index written by an earlier version is still read.
5. **A build runs at the lowest priority, one at a time in the whole host, and never inside a call**; a file written less than two seconds before is left for the next build.
6. **A record longer than a search opens is cut into pieces by its own bytes**; a saying is never cut, and a piece that could not be indexed is never ruled out.

## Errors

What the functions return today: `Result<_, String>` or `Option`. Nothing new crosses the boundary and no function of the component panics on input from outside.

## Dependencies

`lico-fmindex` (the FM-index and the map of an index file), the standard library. Nothing of the host: the five modules name each other and nothing else, which the move proved (the compiler found no other edge).

## Versioning

Adding a name is a patch. Changing a format of a file the component writes, the bound of a read, or what a function returns for an input it already accepted is a minor and needs the owner's word. The host pins the version in its manifest and takes a new one on purpose. The feature `testing` carries the few functions only a test needs (`hist_corpus::forget` and `opened_in`, `Manifest::docs`) and is never in the production build.

## Contract tests

`tests/contract.rs` has one test per module that names every public name the host uses, so that removing or renaming one is red in the component. The behaviour behind the names is pinned by the 101 unit tests that live with their module (`bot_find` 36, `bot_corpus` 13, `bot_index` 20, `hist_corpus` 27, `hist_pieces` 5).
