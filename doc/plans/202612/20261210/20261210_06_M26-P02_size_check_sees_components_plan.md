# M26-P02 Plan: The 800-Line Check Sees `components/`, And The Two Files That Stood Over It Are Split

- Status: in_progress (2026-12-10; Approved: the owner's chat word of 2026-12-10, "finish the refactoring now under way and go on", for the named phases of the milestone M26; the prefix `phase/M26-P02-` is asked for in the chat with this plan)
- Version: 1.0.1 (1.0.1: steps ticked, the proxy test count said 34 in the acceptance; 1.0.0: the first plan)
- Branch: `doc/M26-P02-plan` (this note; local, not pushed); the code branch will be `phase/M26-P02-size-check-components`, stacked on `phase/M26-P01-fmindex-crate`
- Milestone: [M26](../../../milestones/202612/20261210/20261210_05_M26_split_the_lico_crate_milestone.md), item 2 of "Done when"
- Follows: M26-P01 (the pilot named this phase in its plan, item 4 of "What the pilot must also settle"); the owner's rule of 2026-12-03 that the 800-line limit gets no exception
- Version of the program: the next free patch when it is built (0.9.42)

## What this phase is for

`tests/test_size_ratchet.py` counts only `src/` and `tests/`. The crates under `components/` (82 tracked source files) and `tools/` (11) are not looked at, so two files stand over the limit unseen: `components/proxy/tests/contract.rs` (911 lines) and `components/browser-view/src/lib.rs` (854). A split of the `lico` crate moves code into `components/`, so the check must see it before the next cut (the `gui` crate) moves 49,502 lines there. No exception is made and none is added.

## SEEN IN CODE

- `counted()` keeps a path only if it ends in `.rs` or `.py` and starts with `src/` or `tests/`.
- Tracked source files over 800 lines outside those two folders: the two above. Next in size: `tools/xtask/src/graph.rs` 792, `components/sandbox/tests/engine_probe.rs` 750, `components/frame/tests/jpeg.rs` 725 (all under the limit).
- `tests/size_allowlist.toml` holds two older entries (`src/host/hostd/src/gui/ui.rs` 1,107 lines against 1,114 allowed, `src/host/hostd/src/core.rs` 934 against 941); they may only shrink. They are not this phase's work: `gui/ui.rs` leaves with the `gui` crate (P03), and `core.rs` is named in the report as the debt that remains.
- Neither component's tests read its own source text (no `include_str!`, no scan of `lib.rs`), so a split of a file does not change what they pin; `SPEC.md` of both names `tests/contract.rs` as the place that pins the names.

## Steps (a move and a behaviour change never share a commit)

- [x] 1. `components/proxy/tests/contract.rs` is split: the 34 tests become one test program of three files, `tests/contract/` (`main.rs`; `common.rs` for the fakes, the rig and the request builders; `table.rs` for the constants, the address table, the host rules, the listener, CONNECT and the policy; `traffic.rs` for plain http, the token, the limits, the events and stop). One program, not two, because two programs would each leave helpers unused (a dead-code warning, and no suppression is allowed); the price is that each test name gains the module (`table::` or `traffic::`). Every body is unchanged. Shown by: the same 34 function names before and after, a diff of the lines that differ only in imports, `pub` and headers, all passing (`cargo test -p lico-proxy`), no warning, each file under 800 lines; the receipt recorded again (`cargo xtask test lico-proxy --record`) and the component takes the patch `0.4.2` in the same commit, because the hook refuses a component whose receipt does not match.
- [x] 2. `components/browser-view/src/lib.rs` is split by a move: the address (the parsing, the display, `clean`, the field) into `address.rs`, the tab and its events into `tab.rs`, re-exported from `lib.rs` so that the public names stay exactly what they are. Shown by: the public-names test of the contract unchanged and green, the 679-line contract test and `search.rs` tests green, each file under 800 lines.
- [x] 3. The check sees `components/` and `tools/` (`counted()` keeps paths under `components/` and `tools/` as well); a new test shows that a file of 801 lines under `components/x/src/` is named and that the guard's other cases still hold; the test fails with the old `counted()` and passes with the new one. The allowlist is not touched.
- [x] 4. `cargo xtask check`, `graph` and `verify` pass with both receipts (each recorded in the commit of its step, with the patch of the component: `lico-proxy 0.4.2`, `lico-browser-view 0.9.1`; the version rules allow a patch step only, `spec/versioning.md`).
- [x] 5. The version of the program (0.9.42), the CHANGELOG, the release program rebuilt and relinked; the report with the counts.

## Acceptance

No tracked `.rs` or `.py` file under `src/`, `tests/`, `components/` or `tools/` is over 800 lines except the two older allowlist entries, which have not grown; the 34 proxy tests and the browser-view tests keep their names and pass; no public name of either component changed; the commit hook passes inside its limits (not raised).

## Personal data and security

No endpoint and no stored user data change. The proxy tests (private-address refusal, request smuggling, token checks) are moved whole: the check of step 1 is that none of their names or bodies is lost.

## Manual inspection

Nothing to look at. The report carries the before and after test names and line counts.

## Risks, said to the owner

- A split of a test file can lose a helper's visibility (`dead_code` or a missing `pub(crate)`); the build says so. It is a move only; no test is rewritten.
- The two components take a patch each only because their text changed; their behaviour did not. The receipts are recorded again for that reason.
