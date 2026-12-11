# M28-P07c Report: The Shared State Of The Host Holds No Type Of Another Module (`slot`), And The Pairs Did Not Fall

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.5.0, sub-phase P07c)
- Branch: `phase/M28-P07-hub-ports` (P07b is `a6dbd3f`)
- Program version: 0.9.65
- Approved: OD-222 A (2026-12-11)

## What was done

| Step | Result |
|---|---|
| Cell | `slot.rs`: `Slot` (`OnceLock` of a boxed `Any + Send + Sync`), `Slot::with(value)`, `get_or_init(init)`; safe code only; a wrong type is a fault said at once (`expect`). |
| Shared | `core::Shared` keeps five slots (`accounts`, `logins`, `clip`, `calls`, `panes`) in place of the typed fields. |
| Owners | `accounts::of`, `login::of`, `clipwrite::of`, `call_room::of`, `pane::of` each give the typed value of the module's own slot. The host puts the accounts in before it serves (`Slot::with`, a refusal to start when they cannot be read, as before); a test state without them reads the accounts folder of its configuration. |
| Use sites | About 97 in 32 files rewritten to `crate::<module>::of(shared)`; nine test constructors changed. No behaviour changed. |
| Guards | `tools/xtask/tests/tools.rs`: `Shared` names no type of ten listed modules and the five modules each have `pub fn of(`; `tests/testmap.toml`: `slot`, `slot_tests`. |
| Rest | 0.9.65 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone, the plan (0.5.0). |

## Where each test went

No test moved. New: 3 in `slot_tests.rs` (the value is made once and the second init does not run; `with` holds its value and ignores an init; another type is a fault said at once) and 1 that builds a state with empty slots (`driver_hubs_tests::shared_with_empty_slots`) and checks that the accounts come from the accounts folder of the configuration, and that each module gets its own value (an accessor that took another module's slot is caught by the type check). One graph guard in xtask.

## Mutants (the tests were tried against the code)

6 changes tried, 6 killed: a slot that holds nothing after `with`; the accounts read from another folder; `login`, `clipwrite`, `call_room` and `pane` each taking another module's slot.

## Measured (one run each, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Two-way pairs / best cut / production edges | 45 / 47 / 413 | 46 / 47 / 428 |
| Biggest cycle of the host | 51 | 51 |
| Cold test build of the host library (peak of `rustc`) | 1,009 MiB | 987 MiB (549 MiB under the bound of 1,536) |
| Build after a host edit (host tests / window tests) | | 671 / 688 MiB |
| Build after a window edit (window tests) | | 685 MiB |
| Release program | 15,825,552 bytes | 15,838,352 bytes (+12,800, +0.08%) |
| Tests listed: host library / window library | 894 / 926 | 898 / 926 |

The cold build of the commit before measured 978 MiB in the P07b session and 1,009 MiB now: the spread between runs is about 30 MiB, so the 22 MiB difference is not a result.

## Not done, and said

- **The pairs rose from 45 to 46.** The accessors name `core::Shared`, a new edge from each of the five modules to the core, and the core still names those modules for other things (`login::running_count`/`cancel`, `call_room::status_json`, `pane::cues_json`, the accounts calls). The pairs go when those calls go through hooks or ports (P07d, P07e); what this phase made true is that `Shared` is free of foreign field types, which a test now guards.
- `core` still names `pending`, `registry`, `login`, `mention`, `pasted`, `calls`, `chats`, `memory::host_json`, `creds`, `ipc` (P07d, P07e).
- The system tests were not run (`cargo xtask system` runs no entry, a P08 item).
