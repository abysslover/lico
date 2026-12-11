# M28 - The Host Is Thin: Every Module A Component, Every Test With Its Owner (The End Of The Modularization)

- Status: in_progress (2026-12-10; Approved: the owner's chat word of 2026-12-10 that the next milestone after M26 is the host with all tests simplified, the end of all modularization, and that work goes on; the guard prefix `phase/M28-` was added the same day)
- Version: 1.0.0
- Project: Lico
- Updated: 2026-12-10
- Follows: M26 (the pilot `fmindex`, the size check over `components/`, the `gui` crate); the Phase 0 report, build order rows 2 to 6, 8 and 9 (private handoff folder `componentsplit/phase0/PHASE0_REPORT.md`)
- Next gate: P01's plan is written before its code; push, merge and publication stay the owner's

## Goal

When M26 has cut the window out, the host library still holds about 1,470 unit tests and 80,000 lines in one crate, and a change of any file rebuilds and retests all of it. The goal is the end state of the component rules (the skill `refactor`, owner decision D35): **every module is a versioned component with its own specification, its own tests and its own receipt; the host keeps only its own logic and a minimal set of tests; a commit builds and tests only what it changed and the components that use it.** The test suite of a commit is then small by structure, not by tuning.

## Done when

1. Every module group named in the Phase 0 order is a component or has been shown, by a measure, to be better left in the host (the report says which and why): the search cluster (`bot_find`, `bot_corpus`, `bot_index`, `hist_corpus`, `hist_pieces` with `lico-fmindex`), the small shared leaves, the board family, the bots tree, the records, the rest of the apex (browser, terminal, agy, local, `conv_archive`), and the hub with its ports.
2. In the host crate, a test exists only if it checks what the host does with a component's answer; each other test lives in its component and its receipt is the proof (rule 3 of the split, plan M26-P01).
3. The commit hook's test run for a change in one component selects that component and its direct users only; a cold run of everything stays inside 180 s, 1,536 MiB and the hook's 300 s, measured, with nothing raised.
4. No tracked source file under `src/`, `tests/`, `components/` or `tools/` is over 800 lines, and the two older allowlist entries (`gui/ui.rs`, `core.rs`) are gone.

## Out of scope

Any change of behaviour (a move and a behaviour change never share a commit); raising the limits; push, merge, publication.

## Phases (named; each gets its plan before its code, in the order of the Phase 0 report; an order may change when a measure says so)

| Phase | What |
|---|---|
| P01 | (built locally, 0.9.44) the small shared leaves (`base64`, hex and the synthetic payload makers, knob, `random_hex`, `size_text`, `trim_heap`, the shape check of a path) as the component `lico-util 0.0.1`, so that the later cuts have nothing to share by copy; `procs` is not a leaf (global spawner state) and stays for P06 |
| P02 | (built locally, 0.9.45) the search cluster (`bot_find`, `bot_corpus`, `bot_index`, `hist_corpus`, `hist_pieces`) as the component `lico-search 0.0.1` with `lico-fmindex`; the cold test build of the host library 1,534 to 1,438 MiB |
| P03 | (built locally, 0.9.46) the decision board (`board`, the tool `decision`, the telling rules) as the component `lico-board 0.0.1`; `board_ops` and `board_cli` stay in the host because they name `driver` and `core::Shared` |
| P04 | (built locally, 0.9.47) the pinned Bots (`bots`, `bot_memory`, `bot_cli`) as the component `lico-bots 0.0.1`; the operations in `ipc/bots_*.rs` stay in the host (they name `core`, `driver`, the socket) |
| P04a | (built locally, no program version) the drift check: the one test that asks the installed `agy` is marked `live` and leaves the commit gate; `python -m lico_measure.drift check` warns, `accept agy` re-pins the seven files |
| P05 | (built locally, 0.9.48) the zstd decoder of the records (`records/zstd/`) as the component `lico-zstd 0.0.1`; the readers of the three programs' records stay (they reach `provider_record`, `agy_store`, `chats`, `codex`, `leads`): P05b, surveyed in the report |
| P05b | (built locally, 0.9.49) the text of what the programs say (`lines`, `marks`, `leads` and the cleaning of `sanitize`/`strip`/`clip` that lived in `codex.rs`) as the component `lico-text 0.0.1`; the biggest cycle of the hubs 54 to 53; the readers of the records (`provider_record`, `agy_store`, `records`) are P05c and P05d |
| P05c | (built locally, 0.9.50) the store of `agy` (`agy_store`, 1,885 lines with tests) as the component `lico-agy-store 0.0.1`; its one edge, the shape check of a session id, went down to `lico-util 0.0.2`; the biggest cycle of the hubs 53 to 52; the reader of Claude's record (`provider_record`) and the front of `records` are P05d |
| P05d | (built locally, 0.9.51) the reader of Claude's record (`provider_record`, 473 lines with 691 of tests) as the component `lico-claude-record 0.0.1`; `home_of`, its one edge to the hub, stays in the host (`claude_home`); the two `open` flags that ten unrelated modules took from it are `lico-util 0.0.3`; what a saying is (`Sayings`, the message-text rules, `injected`) and the front of `records` are P05e and P05f |
| P05e | (built locally, 0.9.52) what a saying is in a record of Claude Code or Codex (`injected`, `claude_msg_text`, `codex_msg_text`, `is_codex_system_text`, `Turn`, `Sayings`, `read_turns`; about 600 lines with their tests) as the component `lico-sayings 0.0.1`; its one edge, the time parser of `quota`, went down to `lico-util 0.0.4`; the front of `records` is P05f |
| P05f | (built locally, 0.9.53) the readers of the programs' own past records (the adapters of Claude, Codex and agy, the registry `read`, `to_records`, the pieces of a long record, the deadline of a read and the lists of measured versions; 1,051 lines with 811 of tests) as the component `lico-records 0.0.1`; `name_of` and the command `records check` stay in the host; the cold test build of the host library 1,204 to 1,170 MiB |
| P06a | (built locally, 0.9.54) `procs`, the spawner thread, the list of provider processes and the stop of a group (98 lines, no edge, no test of its own before) as the component `lico-procs 0.0.1` with 11 tests; the cold test build of the host library 1,165 to 1,211 and 1,216 MiB (a rise that the move does not explain; the plan's line is missed and said so); the survey of the rest of P06 is in the plan |
| P06b | (built locally, 0.9.55) the calendar conversion of `transfer` (`civil`, `utc_offset`; nine callers in the host and five files of the window) down to `lico-util 0.0.5`, and `conv_archive` (1,364 lines with 530 of tests, 27 tests, one edge: that conversion) as the component `lico-archive 0.0.1` with 34 tests (27 moved, 7 new); the host reaches the command through the one-line module `archive_cli` so that a change of the component selects its consumers' tests and not the whole binary's; the cold test build of the host library 1,172 (the commit before, again in the same session) to 1,142 MiB, and the same code of the end of P06a was seen at 1,211 and 1,216, so the spread of one build is at least 45 MiB |
| P06c | (built locally, 0.9.56) `driver`, the port through which a kind of session and an adapter's operations plug into the hubs (236 lines with 104 of tests, names nothing of the program, 94 uses in 34 files), as the component `lico-driver 0.0.1` with 16 tests (4 moved, 12 new, 8 changes of the code tried against them, all failed them); the host names `lico_driver::` in 34 files and the window in one, and `main.rs` registers `local` through `local::register()`; every adapter below names the port, so it goes first (the survey of P06a had it as an edge of each; the renumbering is only this); the cold test build of the host library 1,149 MiB (the commit before, same session) to 1,126 MiB, within the noise |
| P06d | (built locally, 0.9.57) `terminal` (844 lines with 902 of tests; its two edges to the host, the handle's downcast and the check of a folder, were in one function), as the component `lico-terminal 0.0.1` with 45 tests (37 moved, 8 new, 8 changes of the code tried against the contract, all failed it) and a host module of 37 lines that plugs it into the port, with four hub tests (5 changes of the glue tried, all failed them); the cold test build of the host library 1,130 MiB (the commit before, same session) to 1,102 MiB |
| P06e | (built locally, 0.9.58) `local` (633 lines with 557 of tests; its edges to the host were six things done for one session), as the component `lico-local 0.0.1` with 18 tests (6 unit and 12 contract, 23 changes of the code tried against them, all failed them) and a port that the component owns (`Surface`, six methods) and the host implements in a module of 259 lines, with 12 hub tests (11 of 12 changes of the glue tried, all failed them but the notice, which does nothing under test) and the four system tests run against the release program; the cold test build of the host library 1,150 MiB (the commit before, same session) to 1,135 MiB; the release program grew by 76,288 bytes (+0.49%), said as it is; `cargo xtask system` found to run every entry against a test program with no tests (for P08) |
| P06f | (built locally, 0.9.59) `offered` (276 lines with 344 of tests; no edge to the host; `agy` names it five times, so it goes first, as `text` went before the adapters that name it), as the component `lico-offered 0.0.1` with 40 tests (29 unit and 11 contract; 37 changes of the code tried, 33 failed the tests at once and the four that survived were pinned afterwards) and the thirtieth test folded into a test of the host; the cold test build of the host library 1,088 MiB (the commit before, same session) to 1,073 MiB; the release program grew by 19,264 bytes (+0.12%), said as it is |
| P06g | `agy` (1,366 lines with 863 of tests; twelve modules named, `offered` five times; its 38 tests are all pure) |
| P06h | `browser` (3,618 lines with 1,296 of tests; edges `core`, `pages`; `driver` is a component by now) |
| P07 | the hub (`core::Shared` and the back edges, by ports) and the two older size entries |
| P08 | the tests of the host looked at once more: what is left, what each checks, the measure of the gate, the report that closes the modularization |

## Gate record

- 2026-12-10: the owner named this milestone as the end of the modularization; the guard prefix `phase/M28-` was added the same day (the milestone-level rule of the same day: one approval per milestone).
