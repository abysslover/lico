# lico-pages 0.0.1: the specification

**Purpose.** Keep the remembered pages of a browser tab: the address, title and time of the pages a tab has shown, newest first, at most 100, in the owner-only file `browser_pages.json` of a state directory. Read it (a missing, damaged, group-readable, other-owner, over-sized or link file reads as an empty list and says nothing), remember a page (the address without its fragment, one entry for an address, a title cleaned and cut, an address that carries a secret by name never kept), forget all. It owns no tab, engine, operation or list of chats: the browser adapter decides what to remember and when, the chats decide how to show it.

The code is the host's `pages` module (`M22-P05c`, `M23-P08`), moved without a change of behaviour (M28-P06h).

## Public API

| Name | Meaning |
|---|---|
| `Page { address, title, time }` | A kept page; `time` in seconds since the epoch; `title` empty when the page has none. |
| `load(dir) -> Vec<Page>` | The remembered pages, newest first; an unsafe or damaged file is the empty list. |
| `remember(dir, address, title, time) -> Result<(), &'static str>` | The page goes to the front and the oldest beyond 100 go; `bad_address`, `secret_address`, `not_saved`. |
| `forget(dir) -> usize` | The file is removed (a damaged one too); how many pages it held. |
| `strip_fragment(address) -> &str` | The address up to the first `#`. |
| `FILE` (`browser_pages.json`), `MAX_PAGES` (100), `MAX_FILE` (64 KiB), `MAX_TITLE` (200) | The name of the file and the bounds. |

The public names are exactly the ones above.

## Invariants

- **I1** The file is written whole through a temporary file and a rename, with mode 0600, one writer at a time in the program (the read-modify-write is under one lock); the temporary file is removed when the write fails.
- **I2** The file is read only when it is a regular file of the same owner with no group or other permission, up to `MAX_FILE` bytes, opened without following a link; the text must be JSON of version 1. What an older run wrote is cleaned by the same rule as what is remembered now.
- **I3** An address is an explicit `http://` or `https://` address that `lico_browser_view::parse_address` takes (no user name, no local form), kept without its fragment; a query or path parameter whose name is, or ends with, a secret word (`token`, `code`, `sessionid`, `signature`, ..., after undoing `%XX` and splitting `camelCase`) is never kept (`secret_address`); `keyword`, `author` and `zipcode` are not secrets.
- **I4** At most `MAX_PAGES` pages, one per address (the same address renews its entry and moves to the front), newest first.
- **I5** A title has its control characters and extra white space gone and is cut at `MAX_TITLE` characters.

## Errors

`remember` answers with `bad_address`, `secret_address` or `not_saved` (the file could not be written); `load` and `forget` never fail.

## Dependencies

`lico-browser-view` (`parse_address`), `serde_json`, `std`. Tests: `lico-util`. Nothing of the host.

## Versioning

A change of what is kept or refused, of the file format (`v` 1), of a bound or of a name above is a new version. The host pins `=0.0.1` (the path dependency and the receipt).

## Tests

Unit tests (`src/tests.rs`, 14) that were the module's own, and the contract (`tests/contract.rs`, 8) through the public names: the bounds, the order and the one entry for an address, the newest hundred and the title, the refused addresses (and no file left), the mode and the safety of the file, a link and what an older run wrote, forget, and writers on eight threads. The operations `browser.reopen` and `browser.forget` and the list of the chats are tests of the host.
