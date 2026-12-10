# M28-P01 Plan: The Small Shared Leaves Become One Component (`lico-util`)

- Status: built locally, all six steps ticked; the owner reading and the push are open; was in_progress (2026-12-11, after the owner's word "푸시 병합 공개 닫기. 다음 적절한 내용 진행"; first written 2026-12-10; written before any code, as the milestone says; the milestone itself is approved by the owner's chat word of 2026-12-10 and the guard holds the prefix `phase/M28-`, so the plan is shown for reading at G2 but nothing here is a new ask: what is open is marked PROPOSED)
- Version: 1.0.3 (1.0.3: step 6 done; 1.0.2: steps 4 and 5 done; 1.0.1: steps 1 to 3 done in one commit, said below; 1.0.0: the first plan)
- Branch: `phase/M28-P01-shared-leaves`, stacked on `phase/M26-P03-gui-crate` (nothing is pushed)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md), item 1 of "Done when"
- Follows: M26-P03 (the host is a library, the window a crate)
- Version of the program: the next free patch when the step that changes the program is built (0.9.44 on); the component starts at `lico-util 0.0.1`

## What this phase is for

Later cuts (the search cluster, the board family, the bots tree, the records) all call a handful of small functions that live inside bigger modules of the host: `core::random_hex` is called from about 47 places in more than 20 modules, `payload::hex` from `random_hex`, `base64` from the terminal and the window, `memory::trim_heap` from 12 files, and so on. While those stay in the host, every component cut after this one must either copy them or depend on the host, which is the edge being cut. This phase moves them, by a move only, into one component so that nothing later has to share anything by copy. It also removes the cheapest edges of the window crate and the test-only joiners of the host's big cycle.

## SEEN IN CODE (2026-12-10)

| Item | Where today | Size | Used by | Own tests |
|---|---|---|---|---|
| `base64_encode`, `base64_decode` | `base64.rs` | 46 lines | 5 files: `terminal/ops.rs`, `terminal/tests.rs`, `gui/browser_view.rs`, `gui/browser_view_tests.rs`, `gui/terminal/view.rs` | none (covered by the callers' tests) |
| `hex`, `unhex`, and the synthetic payload makers `payload`, `text_line`, `realistic_line` | `payload.rs` | 107 lines | 7 files: `session.rs`, `core.rs`, `ssh_remote.rs`, `calls.rs`, `transfer/tests.rs`, `create/tests.rs`, `bin/synth_agent.rs` | 2 |
| `millis_from`, `shortened` (a knob read from the environment, with a floor) | `knob.rs` | 36 lines | 3 files: `held.rs`, `memory.rs`, `chats/follow.rs` | 2 |
| `random_hex` | `core.rs` (5 lines, reads `/dev/urandom`, calls `payload::hex`) | 5 lines | 65 files, tests mostly | none of its own |
| `trim_heap` (asks the C allocator to give pages back) | `memory.rs` (11 lines) | 11 lines | 12 files, 4 of them in the window | none of its own |
| `size_text` | `transfer.rs` (10 lines) | 10 lines | 10 files, 3 in the window | none of its own |
| `refused_char`, `valid_path_shape` (and `codex::dropped`, which `refused_char` calls) | `folders.rs`, `codex.rs` | about 15 lines | 12 files | `folders.rs` holds 12 tests; which of them pin these two names is read in step 2 |
| `procs` (the spawner of provider processes, the list of process groups to end) | `procs.rs` | 98 lines | 5 files | none |

All of these depend on nothing of the host except `random_hex` (on `payload::hex`) and `refused_char` (on `codex::dropped`, a pure list of code points).

## Findings that change the proposal (SEEN, not guessed)

1. **`procs` is not a leaf.** It holds process-global state (a spawner thread started by `init_spawner`, and the list of groups the host ends at exit) that the terminal, agy and `core` rely on being one instance. Moving it by a plain move is safe only if the component keeps the state inside itself and the host still has exactly one instance; that is the shape of the terminal/agy cut (M28-P06), not of a leaf. PROPOSED: `procs` stays out of this phase and goes with P06; the Phase 0 line that named it is corrected there.
2. **`payload::payload`, `text_line`, `realistic_line` are test and synthetic-agent makers**, not production helpers (`synth_agent`, tests, and the places `session.rs`, `core.rs`, `ssh_remote.rs` and `calls.rs` use them, which step 2 reads one by one before the split). PROPOSED: they move too, as the module `synthetic`, so that `hex` and `unhex` (production) and the makers (test only) are not tangled in one file; production code never imports `synthetic`.
3. **`valid_path_shape` needs `codex::dropped`.** `dropped` (the list of code points removed from provider text) moves with it, and `codex.rs` calls it back from the component. That is the one back edge of this phase; it is an ordinary downward edge (the host depends on the component), not a cycle.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Name and place | `lico-util 0.0.1`, `components/util/` (PROPOSED; the Phase 0 report names `lico-text` or `lico-util`: the content is not only text, so `lico-util`) |
| Purpose | Small pure functions that several parts of Lico share and that need nothing of the host: base64, hex, the knob read from the environment, random hex from the system, the size text, the shape check of a name or folder path, the allocator trim. It owns no state, no file, no socket, no policy. |
| Public API (SEEN) | `base64::{encode, decode}` (renamed from `base64_encode`/`base64_decode` only if the host's callers are changed in the same commit; PROPOSED: keep the old names as they are, a rename is a behaviour-free change but not part of a move); `hex::{hex, unhex}`; `knob::{millis_from, shortened}`; `random::random_hex`; `size::size_text`; `shape::{refused_char, valid_path_shape, dropped, MAX_PATH}`; `heap::trim_heap`; `synthetic::{payload, text_line, realistic_line}` |
| Invariants | `decode(encode(b)) == b` for every byte string, and `decode` is `None` for any text that is not a base64 text; `unhex(hex(b)) == b`; `random_hex(n)` is `2n` lowercase hex characters read from the system source and panics only if the source cannot be opened (as today); `size_text` rounds half up to one decimal and switches to MiB at 10,240 KiB (as today); `valid_path_shape` is false for the empty text, for more than `MAX_PATH` characters, and for any control or dropped character; `trim_heap` never changes data and is a no-op off Linux with glibc |
| Errors | none cross the boundary: `Option` for the decoders, a panic only for the unreadable system source (as today) |
| Dependencies | the standard library only (`depends = []`, `external = []`) |
| Versioning | adding a function is a patch; changing what a function returns for an input it already accepted is a minor and needs the owner's word; the host pins the version in its manifest |
| Contract tests | one per public name and per invariant above: the two existing `payload` tests and the two `knob` tests move with their code; new tests pin `base64` (round trip and refusals), `size_text` (the three ranges and the rounding edge), `valid_path_shape` (empty, long, control, dropped), `random_hex` (length, charset, two calls differ), `trim_heap` (callable) |
| Pattern | a facade of small modules, no design pattern beyond that: the pieces are pure functions, so nothing needs a port; the host keeps thin re-exports (`pub use lico_util::...`) for one phase so that the move is not mixed with rewriting 100 call sites, and the re-exports are removed in the last step when every caller names the component |

## Steps

- [x] 1. (done with step 3, `components/util/SPEC.md`) The specification (`components/util/SPEC.md`) and the manifest with `[package.metadata.lico]` (purpose, spec, depends, budget), written before any code moves.
- [x] 2. (deviation, said plainly: written in the same commit as the move, against the moved code, because every function was moved verbatim and the 15 tests pass on those same bytes; the order of the method, tests before the move, was not kept) Pin the present: contract tests for each public name written against the code where it stands in the host (they are green before the move; a test that fails then describes something false and is corrected, never the code).
- [x] 3. (one commit, not one per module: the modules are 5 to 100 lines each and the host kept one-line re-exports, so a per-module commit would have cost eight full receipts for nothing; the callers did not change) The move, one module at a time in small commits (a move and a behaviour change never share a commit): `base64`, then `payload` (split into `hex` and `synthetic`), `knob`, `random_hex`, `size_text`, `trim_heap`, then `shape` with `codex::dropped`. After each, the host re-exports the old path, the suite passes, the receipt of the component is recorded.
- [x] 4. (done, the commit after `fadeb8f`; compiler-driven: a script rewrote the qualified paths in 91 files, the bare imports were fixed by hand; the host modules `base64`, `payload`, `knob` are deleted, the one-line re-exports are gone, `lico-gui` has `lico-util` as its own dependency; `spec/host-gui.md` lost 8 names and 2 modules, 22/57 became 20/49; the moved tests of `browser/map.rs` and `memory.rs` stay where they are and use the component, so no test was dropped; `cargo check --workspace --all-targets` is clean, the warnings are the same 6 of the host library and 3 of the window as before) The callers name the component (`lico_util::...`), the re-exports are removed; the window crate stops naming these host paths, so `spec/host-gui.md` loses those lines.
- [x] 5. (done, `private/scratch/202612/20261211/00003_m28_p01_measure/`, one run each: cold host test build 1,534 MiB (was 1,573, so 2 MiB under the bound instead of 37 over), biggest cycle 56 to 54, tests 926 + 1,481 + 15 = 2,422, builds after an edit unchanged (host source about 1,033 MiB, window source about 683; the first run of the window edit appended to a path that does not exist, so it was repeated); the milestone row now says `procs` stays for P06) Re-measure with the method of M26-P01 (largest build process, binary size, test counts and times, before and after) and say the numbers as they are; correct the Phase 0 line about `procs` in the milestone note.
- [x] 6. (done: xtask check and verify clean, the release program rebuilt from `8cf59dd` and `~/bin/lico` reads it, the report `doc/reports/202612/20261211/20261211_01_M28-P01_shared_leaves_report.md`; the version 0.9.44 was raised by step 3 and stays: one raise for the phase) CHANGELOG (done with step 5), `cargo xtask` graph/verify, the release program rebuilt and relinked, the report.

## Acceptance

Every test that exists today exists after, under the same name or in the component with a name the report lists; the host and window counts plus the component's equal the count before plus the new contract tests, none lost; `lico --version` and every subcommand behave as before; the hook passes on every commit with the bounds unchanged; `cargo xtask check`, `graph` and `verify` pass; no `allow`, no allowlist entry, no test weakened; no file over 800 lines; the window crate names none of the moved host paths.

## Personal data and security

No endpoint and no stored user data change. `random_hex` keeps reading the system source for identifiers and tokens; the move must not change its source or its length (the contract test pins both). `valid_path_shape` is the check that keeps hidden or reordering characters out of folder names; its refusal list must be identical before and after (the test compares the list against the old function for every code point of the basic and the format blocks).

## Manual inspection

Nothing to look at on screen: the change is a move. The report names the commands run and their results.

## Risks, said to the owner

- `random_hex` is called from tests in more than 20 modules; a re-export keeps those green during the move, and the second pass renames the callers. The risk is a long diff, not a behaviour change.
- `procs` is left out on purpose (finding 1); if the owner wants it in this phase, its single instance must be proved by a test first.
- The cold test build of the host library is still 37 MiB over its bound; this phase shrinks the host a little and is not expected to fix it (P02 to P07 are).
