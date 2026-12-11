# M28-P07f Report: The Kernel Of The Host Is A Component (`lico-core 0.0.1`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.8.0, sub-phase P07f)
- Branch: `phase/M28-P07-hub-ports` (P07e is `646b10a`)
- Program version: 0.9.68; component `lico-core 0.0.1`
- Approved: OD-222 A (2026-12-11)

## What was done

| Step | Result |
|---|---|
| Component | `components/core` (manifest, `SPEC.md`, `RECEIPT.json`, `tests/contract.rs`): `core`, `hooks`, `session`, `program`, `slot`, `wire`, `flags`, `kept`, `peer_turn`, `pending_state`, `grants`, `echo`, `stamps` moved with `git mv`; `approvals.rs` is new (the three `Session` methods of the host's `pending.rs`). 29 items that were `pub(crate)` are `pub`. |
| Host | `lib.rs` re-exports the modules by name (`pub use lico_core::{...}`), so no use site changed; `seed_for_tests` fills the empty registries once; the overrides of a test exist only under the feature `testing` (the host's dev-dependency turns it on). `hooks_tests`, `program_calls_tests` and `slot_tests` stay in the host. |
| Tools | `cargo xtask graph` reads a root re-export of another crate as that crate's (`graph_use.rs`, new, keeps `graph.rs` at 760 lines); the guards of `tools/xtask/tests/tools.rs` read the component's files and say that the component names nothing of the host and that only the host names it. `tests/testmap.toml` lost the 17 moved modules; `tests/test_selection.py` knows the kernel is a component. |
| Rest | 0.9.68 in the three packages, `Cargo.lock`, README and the two tests that pin the version, CHANGELOG, the milestone, the plan (0.8.0). |

No behaviour changed. The one real change is the test seam (the registries used to start filled in a test build, which a component cannot do), and the 9 test sites that need them call `seed_for_tests`.

## Where each test went

The unit tests of `core`, `session` (log), `program`, `wire`, `flags` and `stamps`, the inline tests of `echo` and `grants` moved with their code (66). Two component tests that read the real adapters were rewritten with `with_programs`, and the host has a test that the real adapters are registered. New in the component: 4 unit tests (the title limit of 44, the echo of an input as a person or as a session, the mark of a changed title, the approval card), the stop test now also looks at a marker that a part writes when it is asked to keep the registry, and 8 contract tests in all (the slot, the leaves, the order of the parts and the first refusal, the programs, the status and the purge, and one that every part is asked for the status line, the stall check, the stop and the registry, with the refusal of a stop under a sign-in). The component has 78 tests (70 unit, 8 contract), 1.6 s, 41 MiB.

## Mutants (the tests were tried against the code)

34 changes tried (the script is in the scratch folder of the day, `00001_m28_p07f_mutants`; each is run against the component's tests, then against the host's). 26 were killed at once (10 by the component, 16 only by the host's tests, because the real parts are in the host). **8 survived**: the title limit of 44; the echo of an input told as the other side; a changed title not marking the registry; the cut at 200 characters of an approval card; the card not told to the subscribers; the status line not asking the parts to prepare; the stop not looking at a running sign-in; the registry not written at the stop. Each got a test and all 34 are now killed by the component's tests. The registry written at the stop was pinned by no test before (the process ends after it): two Python files that run the executable (`test_host_replacement`, `test_session_comms_and_ux_fixes`) and `test_recovery` were run with the mutant and passed, so the unit test with a child process is the only one that sees it.

**Correction of P07e.** Its report says 29 of 29 changes were killed. Three of them (the echo, the changed title, and the registry at the stop) were "killed" by `hooks::tests::deleting_a_session_asks_the_parts...` failing, which was not because of the change; they survived in fact, as the run of this phase shows. They are covered now.

## Measured (one run each, same session, said as it is)

| | Before (the commit before, built again) | After |
|---|---|---|
| Host modules / production edges | 204 / 471 | 183 / 306 |
| Biggest cycle / two-way pairs / best cut | 31 / 24 / 25 | 31 / 23 / 25 |
| Cold test build of the host library (peak of `rustc`) | 988 MiB | 950 MiB (spread between runs about 30 MiB) |
| Build after a kernel edit (host tests) | 701 MiB | 645 MiB, and the component's own tests 233 MiB |
| Build after a host edit (host tests / window tests) | | 649 / 691 MiB |
| Build after a window edit (window tests) | | 689 MiB |
| `lico-core` alone: test build / tests | | 154 MiB, 0.4 s warm / 41 MiB, 1.6 s (budget 256 MiB, 30 s) |
| Release program | 15,833,904 bytes | 15,895,312 bytes (**+61,408, +0.39%**) |
| Tests listed: host library / window library | 919 / 926 | 854 / 926 (and 70 + 8 in the component) |

The workspace tests pass (host 841 passed and 13 ignored, window 926, component 70 and 8, xtask guards), and `cargo xtask check`, `verify` and `graph` are in order.

## Not done, and said

- **The release program grew by 61 KB** (a new crate compiles its generics again, as in P06h and P06i); it goes to the build-size item of P08 with the other phases' figures.
- **A change of the kernel runs the whole host suite**: the host's root is the only file that names `lico-core` (it re-exports by name), so the selection map cannot tell which modules use `core` or `session`. A rewrite of the use sites to `lico_core::...` would narrow it; it changes no structure and is a phase of its own, if wanted.
- **23 two-way pairs remain** among the 31 modules above the kernel; they are not the kernel's and are listed for P08.
- The system tests were not run (`cargo xtask system` runs no entry, a P08 item).
