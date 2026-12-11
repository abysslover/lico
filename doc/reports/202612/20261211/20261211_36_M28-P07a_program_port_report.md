# M28-P07a Report: The Two Provider Programs Are Behind One Port (`Program`), And No Hub Names Either Of Them

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.3.0, sub-phase P07a)
- Branch: `phase/M28-P07-hub-ports` on `main` (`8c8294d`; the survey plan is `93b417a`)
- Program version: 0.9.63
- Approved: OD-222 A (2026-12-11, the seven sub-phases, then P08)

## What was done

| Step | Result |
|---|---|
| Port | `program.rs`: the trait `Program` (start, resume, send input, answer, deferred input, close note, control, restart after a change, note), `Picture`, the registry (`register`, `of_kind`, `of_link`, `takes_picture`, `note_provider`, `handle`), and a thread-local override for tests (`with_programs`). |
| Adapters | `claude::Claude` and `codex::Codex` implement it; the host arrives as `lico_driver::Opaque` and is downcast inside the adapter; `claude::start` and `codex::start` were removed (the second equalled `start_with_resume(None)`). `register_programs()` in `lib.rs`, called first by `lico/src/main.rs`. |
| Links | `Session.claude` and `Session.codex` are `Option<Box<dyn Any + Send>>`; the adapters reach them through `claude_ref/mut` and `codex_ref/mut` (disjoint field borrows kept). `session.rs` stays at 800 lines. |
| Call sites | `core`, `calls`, `folders`, `lifecycle`, `admin`, `computer/real`, `local`, `ipc/bots_ops`, `ipc/choices`, `pasted` use the port. `core.rs` fell from 941 to 914 lines (the old size entry lowered). |
| Guards | `tools/xtask/tests/tools.rs`: the three assertions on the biggest cycle say 50, and a new test asserts that `claude` and `codex` are outside the cycle, that only the crate root names them, and that `lib.rs` registers both. `tests/testmap.toml` lists the three new modules. |
| Test fix | The transfer tests shared a global gate and failed now and then when they ran together; they have a gate of their own (`hand_over_gated`). |
| Rest | 0.9.63 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone rows, the plan (0.3.0). |

**Nothing changed in behaviour, and the places where it could have are said.** A kind other than `claude` is Codex's (as `else` was); the link of Codex is looked at before the link of Claude; only a Codex deferred reply marks the session busy; a line of the host goes only to a session whose provider is `claude` or `codex` (the driver kinds agy and local get none); a restart after a change checks `Disconnected` before it looks at the handle, and then starts with the thread the session had.

## Where each test went

No test moved. New: 6 tests of the port (`program_tests.rs`: the registry picks by kind, the link order, the picture, the registry is seeded in tests), 8 of the dispatch with a recording fake (`program_calls_tests.rs`: input, answer, a deferred reply and who is marked busy, start with the conversation asked for, resume, the close note and the note of the host, the adapters take only the host's handle and never restart a running session), one each at `ipc/bots_ops` (a Bot brought back after a move is started by the program of its provider, with no note of a reconnection) and `ipc/choices` (a switch is asked of the Claude program only), and one graph guard in `xtask`. 17 in all. The host library passes 870 tests (13 ignored); the Python adapter tests (47) pass against a fresh release build (the suite's prebuilt program is rebuilt only by `suite.ensure_build`, which a mutant run has to do by hand).

## Mutants (the tests were tried against the code)

20 changes tried: 18 killed (14 of the first 18 had survived, because no test could drive a call site; the 8 dispatch tests and a stronger restart test killed them; the Python tests killed the links that never resolve, the registration that never happens and the typed text recorded for Claude), one that is the old behaviour (the close note for any provider kind, which was already Codex's `else`) and one equivalent (the text recorded for a Codex input, which the code now simplifies so that the two spellings are one).

## Measured (one run each, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Biggest cycle of the host / two-way pairs / best cut / production edges | 52 / 58 / 64 / 409 | 50 / 50 / 54 / 406 |
| Cold test build of the host library (peak of `rustc`) | 972 MiB | 979 MiB (+7 MiB, 557 MiB under the bound of 1,536) |
| Build after a host edit (host tests / window tests) | | 663 / 689 MiB |
| Build after a window edit (window tests) | | 686 MiB |
| Release program | 15,872,944 bytes | 15,807,728 bytes (-65,216, -0.41%) |
| Tests listed: host library / window library | | 883 / 926 |

The cold build is +7 MiB, inside what one run of the sampler shows from run to run; the release program is smaller for the first time since P06f (the trait and its two implementations replace the direct calls and the `if provider == "claude"` branches). Both numbers go to the build-size item of P08.

## Not done, and said

- The two-way pairs are 50, not the 8 fewer than the estimate in the plan had expected to be the whole of the cut (the estimate was about 12 edges; 3 edges and 8 pairs went): the adapters still name the hub types through the host handle, as the agy and browser adapters do. P07b to P07e take the rest.
- The system tests were not run (`cargo xtask system` runs no entry, a P08 item); the Python adapter tests that run the real program are the check.
