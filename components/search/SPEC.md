# lico-search 0.0.4 - specification

Written for: `lico-search 0.0.1` (M28-P02); slimmed in `0.0.4` (M33-P67) to retire Bot folder-file indexing (`bot_corpus`, `bot_index`, file/commit scanning in `bot_find`) while keeping conversation word search (`find.words` / `hist_corpus` / `hist_pieces` / query & redaction primitives) intact.

## Purpose

Find words in the said text of the conversations of this machine without opening what cannot hold them: query terms and secret redaction (`bot_find`), the FM-index units and pieces of the conversation corpus (`hist_corpus`, `hist_pieces`), and background thread priority lowering (`lower_priority`). It owns no session, no socket, no lock of the host and no host operation; the host (`find.words`, `numbers.read`, `said_live`) calls it.

## API

| Module | Names | Meaning |
|---|---|---|
| root | `lower_priority` | lowers calling thread priority (`setpriority`) for background index/usage threads |
| `bot_find` | `Terms`, `fold`, `clean`, `snippet`, `redact`, `key_line`, `changed_at`; `DEFAULT_LIMIT`, `MAX_LIMIT`, `MAX_QUERY`, `MAX_TERM`, `MAX_TERMS` | query parsing (1..8 distinct folded words), one-for-one case folding, snippet extraction, secret/private-key redaction, mtime nanosecond stamping |
| `hist_corpus` | `Manifest`, `Packer`, `Stamp`, `Unit`, `Kind`; `dir`, `load`, `load_any`, `store`, `make_dir`, `forget`, `handle_ok`, `warm`, `sweep`, `cover`, `cover_usable`, `narrow`, `usable`, `doc_text`, `read_open_text`; `DOC_BYTES`, `MAX_DOCS`, `MAX_UNITS`, `MANIFEST_BYTES`, `NARROW_WORDS`, `OPEN_TEXT_BYTES`, `READ_BYTES`, `UNIT_BYTES`; `testing`: `forget`, `opened_in` | conversations as FM-index units of a fixed size of said text, their manifest, and narrowing by the rarest words |
| `hist_pieces` | `Pieces`, `PIECES_TEXT`, `MAX_PIECES`; `bound` | pieces of a record longer than a search opens, named in the manifest |

## Invariants

1. **The index never answers.** It only tells which conversations cannot hold every word; everything it leaves in is read and judged by the plain search.
2. **A query is one to eight words and a hit holds all of them**; letters fold one for one.
3. **What looks like a secret or private key is redacted before it is indexed or shown.**
4. **Files written are private** (`0600` in `0700` dirs) and checksum-verified; legacy manifests remain readable.
5. **A record longer than a search opens is cut into pieces by its own bytes**; a saying is never cut, and a piece that could not be indexed is never ruled out.

## Dependencies

`lico-fmindex`, `lico-os`, and `std`. Nothing of the host.

## Changes

0.0.4: retired Bot folder-file indexing (`bot_corpus`, `bot_index`, file/commit scanning in `bot_find`); moved `lower_priority` to crate root and inlined `write_private`/`MAX_ROWS` into `hist_corpus` (M33-P67).
