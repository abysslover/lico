# M28-P06h Plan: The Remembered Pages Become A Component (`lico-pages`), Before The Browser Adapter That Writes Them

- Status: done (local; the owner's word of 2026-12-11 "진행", on "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the steps checked; the corrections said under Steps)
- Branch: `phase/M28-P06h-browser-component` on `main` (`ce59e38`: P05b to P06g are published, PR #29); the branch name was made before the survey below split the phase, and it is kept
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06g (`lico-agy 0.0.1`); the survey of P06 is in [the plan of P06a](20261211_17_M28-P06a_procs_component_plan.md), its renumbering in [that of P06f](20261211_27_M28-P06f_offered_component_plan.md)
- Version of the program: raised by one patch (0.9.61) in the last step; the component starts at `lico-pages 0.0.1`

## Why this phase, and the renumbering

The next of the survey was `browser` (3,618 lines of code, 1,296 of tests, 78 tests in 20 files). Reading it for its edges to the host, there are three and one of them is a module of its own: `pages.rs` (195 lines, 14 tests in `pages_tests.rs`), the remembered pages (address, title, time, newest first, at most 100, in an owner-only file), which the browser adapter writes, reopens from and clears, and which `chats` reads to list the pages beside the conversations. Two modules name it, so as `text` and `offered` went before the adapters that named them, `pages` goes before the browser. P06 is renumbered once more: **P06h `pages`, P06i `browser`** (the milestone row says so).

## SEEN IN CODE (2026-12-11)

- `pages.rs` names nothing of the host: `lico_browser_view::parse_address` (a component already), `serde_json`, `std`. Its tests (`pages_tests.rs`) name `lico_util::random::random_hex` for a private folder. It is a LEAF of the host's graph: it cannot be in the cycle.
- Who names it: `chats/mod.rs` (`crate::pages::{load, Page, MAX_TITLE}`, four places, one of them in its tests), `browser/pages_ops.rs` (`remember`, `forget`, `load`, `strip_fragment`, `Page`) and `browser/pages_ops_tests.rs` (`load`, `remember`, `Page`, `FILE`). Nothing else (grep over `src/` and `tests/`).
- The public names today: `FILE`, `MAX_PAGES`, `MAX_FILE`, `MAX_TITLE`, `Page`, `strip_fragment`, `load`, `remember`, `forget`. The tests also use `MAX_FILE`, `MAX_PAGES`, `MAX_TITLE`, `FILE` (so those stay public).
- One private copy of `O_NOFOLLOW` and `O_CLOEXEC` (the sixth; already listed among the observations, not shared here).
- The module is in `tests/testmap.toml` as `pages = ["host"]` and `pages_tests = ["host"]`; the Python test `tests/test_remembered_pages.py` runs the real executable and stays.

## Specification of the component (interface first; each line SEEN IN CODE unless PROPOSED)

**Purpose.** Keep the addresses, titles and times of the pages a browser tab has shown, newest first, at most 100, in the owner-only file `browser_pages.json` of a state directory: read it (a missing, damaged, group-readable, other-owner, over-sized or link file reads as an empty list), remember a page (the address without its fragment, one entry for an address, a title cleaned and cut at 200 characters, an address that carries a secret by name never kept), forget all. It owns no tab, engine, operation or list of chats: the browser decides what to remember and when, the chats decide how to show it.

| Name | Meaning |
|---|---|
| `Page { address, title, time }` | A kept page (`time` in seconds since the epoch; `title` empty when it has none). |
| `load(dir) -> Vec<Page>` | The remembered pages, newest first; an unsafe or damaged file is the empty list and says nothing. |
| `remember(dir, address, title, time) -> Result<(), &str>` | The page goes to the front; `bad_address`, `secret_address`, `not_saved`. |
| `forget(dir) -> usize` | The file is removed; how many pages it held. |
| `strip_fragment(address) -> &str` | The address up to the first `#`. |
| `FILE`, `MAX_PAGES` (100), `MAX_FILE` (64 KiB), `MAX_TITLE` (200) | The name of the file and the bounds. |

**Invariants.** (I1) The file is written whole through a temporary file and a rename with mode 0600, one writer at a time in the program; never over a link. (I2) The file is read only when it is a regular file of the same owner with no group or other permission, up to 64 KiB, and by the same rule for what an older run wrote (an address with a secret is hidden on reading too). (I3) An address is an explicit `http://` or `https://` address that `parse_address` takes, kept without its fragment; a query or path parameter named like a secret (`token`, `code`, `sessionid`, ...) is never kept. (I4) At most 100 pages, one per address, newest first.

**Dependencies.** `lico-browser-view` (`parse_address`), `serde_json`; tests `lico-util`. Nothing of the host.

**Versioning.** A change of what is kept or refused, of the file format (`v` 1), of a bound or of a name above is a new version. The host pins `=0.0.1`.

**Pattern.** None needed: a leaf with a function interface (as `offered`).

## Where each test goes

14 unit tests of `pages_tests.rs` move with `git mv` to `components/pages/src/tests.rs` (they use only the public names and `random_hex`). The host keeps the 5 tests of `browser/pages_ops_tests.rs` (the operations `reopen` and `forget` and what `note` refuses) and the chats test that lists the pages. New: `tests/contract.rs` (about 6: the public names and each invariant through the public API only: refused addresses, file of another mode or a link, order and bound, forget count, a second writer thread).

## Steps

1. [x] S1 `components/pages/` (manifest, `SPEC.md`, `src/lib.rs` from `pages.rs` and `src/tests.rs` from `pages_tests.rs` with `git mv`, `tests/contract.rs`), `Cargo.lock`.
2. [x] S2 The host: `pages.rs` and `pages_tests.rs` gone, `lib.rs` loses `mod pages` and `mod pages_tests`, `chats/mod.rs` and `browser/pages_ops*.rs` name `lico_pages::` (by prefix, no re-export); `hostd/Cargo.toml`, root `Cargo.toml`, `tests/testmap.toml` (the two lines go), `tests/test_selection.py` (the set for a `Cargo.lock` change), the module name searched in `tools/`, `tests/`, `components/` before staging; a graph guard line in `tools/xtask/tests/tools.rs` if the module name is asserted there.
3. [x] S3 The receipt (`cargo xtask test lico-pages --record --offline`), `check`, `graph`, `verify`.
4. [x] S4 Mutants (the component's code against its tests), measure (cold host test build against the commit before in the same session, builds after a host and a window edit, tests, release program both ways built the same way, host graph), 0.9.61, CHANGELOG, the report, the milestone row (and the renumbered rows).

   **Corrected after S4: 8 contract tests were built (about 6 planned); the release program grew by 48,096 bytes (+0.31%), not the few KiB the risk list expected, and the symbol comparison shows the cause is generic code compiled again in the new crate; the milestone rows are P06h pages (done) and P06i browser.**

## Acceptance

`lico-pages` builds and tests alone within its budget (256 MiB, 30 s); every one of the 14 tests has an owner and the counts before and after are in the report; the host and window tests are green; `tests/test_remembered_pages.py` passes with the release program of the commit; the cold host test build is compared with the commit before run again in the same session; the release program links at 0.9.61; `drift check` is run before publication.

## Personal data and security

The file holds the addresses a person visited: the file is owner-only (0600), never read when it is a link, of another owner or readable by others, and an address that carries a secret by name is never kept (also when an older run wrote it). Each property has a test that moves with the code and a mutant.

## Risks, said before they happen

- **The release program may grow or shrink by a few KiB** (the instantiations of the standard library move between units; P06g saw +55 to +74 KB for a bigger move): measured both ways and said as it is.
- **The component's name is the browser's**: `pages` also names pages of a web site; the SPEC says "remembered pages" in its first line.
- **P06i `browser`** still has two edges to the host after this (the state directory of the host, found by downcasting `core::Shared`; the version of the program that the user agent carries, `env!("CARGO_PKG_VERSION")`, which a move would turn into the component's `0.0.1`, as `initialize` did in P06g): both are for its own plan.
