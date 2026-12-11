# M28-P06c Plan: The Driver Port Becomes A Component (`lico-driver`), Before The Adapters That Plug Into It

- Status: done (local; see the report; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the risk about the selection of tests is corrected after S3: it gets narrower, not the same; the steps are marked)
- Branch: `phase/M28-P06c-driver-component`, on `phase/M28-P06b-archive-component` (`cfe6bd7`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06b (`lico-archive 0.0.1`); the survey of P06 is in [the plan of P06a](20261211_17_M28-P06a_procs_component_plan.md)
- Version of the program: raised by one patch (0.9.56) in the last step; the component starts at `lico-driver 0.0.1`

## What this phase is for, and why the order of P06 changes

The survey of P06a ordered the rest as `terminal`, `local`, `agy`, `browser`, each with its edges to the hub (`core`, `driver`, `session`) to be looked at in its own plan. Looking at those edges for `terminal` showed that every one of the four names `driver` (terminal 2, local 2, agy 1, browser 7 uses, plus the hubs' own 60 and the window's three): the port through which a kind of session and an adapter's operations plug into the hubs. A component cannot name a module of the host, so none of the four can leave the host while the port is a module of it. The port is the common precondition, and it is the smallest piece of the whole: 236 lines, of which about 130 are code, and **it names nothing of the program**: it is a registry of three lists and four traits whose only crate is `serde_json`. So the port goes first, as its own phase, and P06 becomes seven letters:

| Phase | What |
|---|---|
| P06c (this) | `driver`, the port, as the component `lico-driver 0.0.1` |
| P06d | `terminal` (was P06c) |
| P06e | `local` (was P06d) |
| P06f | `agy` (was P06e) |
| P06g | `browser` (was P06f) |

Nothing is added to the milestone: it is the same list with its first precondition cut out of the hub.

## SEEN IN CODE (2026-12-11)

- `hostd/src/driver.rs` is 236 lines: 130 of code, 104 of tests (4 tests). It holds `Opaque` (`Arc<dyn Any + Send + Sync>`), `Api` (`OpenAi`, `Ollama`; `word()`), `Target {addr, api, model, context_tokens}`, the traits `Link` (`send_input`, `stop`, `purge`, and the defaults `alive`, `answer`, `choose`), `Driver` (`kind`, `accepts`, `takes_folder` (default), `start`) and `Ops` (`names`, `valid`, `call`, `stop`), the functions `register`, `get`, `register_ops`, `ops_valid`, `ops_call`, `stop_all`, `note_listening`, `listening`, `parse_endpoint`, `parse_api`, a private `serving`, and three process-wide statics (`DRIVERS`, `OPS`, `LISTENING`). It takes `serde_json` and `std`; the test `the_port_names_no_other_module_of_the_program` scans its own source for `crate::` and `super::`, and finds none.
- Users: 94 uses in 34 files of the host (`core`, `session`, `folders`, `ipc`, `new_session`, `pane`, `registry`, `lifecycle`, `host`, `board_ops`, `terminal/{mod,ops,tests}`, `local/{mod,model,tests}`, `agy/{mod,tests}`, `browser/*` (nine files), `ipc/{choices_tests,bots_ops}`, and the two hub tests `driver_hubs_tests`, `ops_hubs_tests`), `gui/local_rows.rs` of the window (`parse_endpoint`, `parse_api`: three uses) and `main.rs` of the executable (the one registration of `local`). The names used: `Api` 17, `get` 12, `register_ops` 8, `parse_endpoint` 7, `Opaque` 6, `register` 5, `parse_api` 5, `Target` 4, `ops_call` 3, `Ops` 3, `Link` 3, `stop_all` 2, `ops_valid` 2, `note_listening` 2, `Driver` 2, `listening` 1.
- The tests that name the port and stay in the host: `driver_hubs_tests.rs` (a dummy driver is created, fed, closed, resumed, restored and purged by the hubs) and `ops_hubs_tests.rs` (a dummy adapter is validated, dispatched and stopped by the hubs, for the socket and for `POST /v1`): they test the hubs through the port, not the port.
- `tests/testmap.toml` has `driver = ["host"]` and `driver_hubs_tests = ["host"]`. A change of `driver.rs` selects today nearly every module of the host (they all use it) and the window.
- Adapters that register themselves: `terminal::register()` and `board_ops::register()` and `browser::register()` call `driver::register_ops`; `host.rs` registers `agy` and `main.rs` registers `local` with `driver::register` (the one line of the executable that names the port).

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Let a kind of session that is not a provider program, and the operations an adapter serves besides its sessions, plug into the hubs of the host through registries the hubs ask, so that the hubs name neither the driver nor the adapter and the port names nothing of the program: the host's own types cross it as type-erased handles. It runs nothing, starts no thread, reads no file. |
| Public API (SEEN; all of it was `pub`) | `Opaque`, `Api` (+ `word`), `Target`, `Link`, `Driver`, `Ops`, `register`, `get`, `register_ops`, `ops_valid`, `ops_call`, `stop_all`, `note_listening`, `listening`, `parse_endpoint`, `parse_api`. `serving` and the three statics stay private. Nothing new is public. |
| Invariants and errors | One driver per kind (a second registration replaces the first); one adapter per operation name, and a registration that lists a served name replaces the **whole** earlier adapter; the handles reach a driver or an adapter unchanged; no lock of the port is held while a driver or an adapter runs (`get` and `serving` clone and let go, `stop_all` copies the list, so an adapter may register another when it is told, and one registered meanwhile is not told in that round); the defaults of `Driver` and `Link` are the older kinds' behaviour; a port is listed once in the order first noted; an endpoint is loopback with a port from 1 to 65535. Errors are `&'static str` codes of the protocol, handed back unchanged. |
| Dependencies | `serde_json` only. Nothing of the host. |
| Versioning | A trait changed without a default, a changed signature, the rule that replaces a registration, the defaults, or what counts as an endpoint is a new version; the host, the window and the executable pin `=0.0.1`. |
| Contract tests | `tests/drivers.rs` (a kind found, replaced, not found, in another thread; the defaults; what `accepts` says; the two handles reach `start` unchanged), `tests/ops.rs` (nobody serves a name: `None` twice; valid/call with the caller's own handle and the adapter's own error; replacement of the whole earlier adapter; `stop_all` once each and no deadlock when an adapter registers another), `tests/listening.rs` (own process: once, in order, a copy), `tests/parse.rs` (the endpoint table and the format words). One file per list because each list is the process's. |
| Unit tests | the four of the module move whole; the last one, which scanned the module's own source for paths into other modules, becomes a check of the manifest (a crate cannot name another crate of the program without a dependency line, so the fence is the manifest: the only dependency is `serde_json`). It is the same invariant written where the compiler now enforces it. |
| Pattern | A move of a leaf that every other module uses. The port already was an inversion (the hubs name the port, the adapters register into it), so nothing is inverted here: the cut is the crate boundary. The registries stay process-wide statics, as they were. |

## Steps

1. [x] S1 `components/driver/` (manifest, `SPEC.md`, `driver.rs` becomes `src/lib.rs` with `git mv`, the unit tests into `src/tests.rs`, the manifest test), the four contract files; mutations of the registration rules, `stop_all`, `listening`, the endpoint and the defaults, to see the tests fail.
2. [x] S2 The host and the window by prefix (`crate::driver::` and `lico_host::driver::` become `lico_driver::`; the 34 files, the window's `local_rows`; no re-export is left, so a miss is a compile error); manifests of `lico-host` and `lico-gui`; `lib.rs` drops `pub mod driver`. The one registration the executable made (`main.rs`: `driver::register(Local::new(Keyring))`) becomes `local::register()`, as `terminal::register()` and `board_ops::register()` already are, so that the executable does not take a new dependency for one line and does not name the port (a one-line move of where the call is written; the same call, at the same point of `main`).
3. [x] S3 Testmap (the `driver` line goes), `tests/test_selection.py` (the set for a `Cargo.lock` change), the classifier of staged paths.
4. [x] S4 Receipt (`lico-driver`), `check`, `graph`, `verify`; measure (cold host test build against the commit before in the same session, host edit, window edit, tests, release).
5. [x] S5 Patch 0.9.56, CHANGELOG with the measure, the report, the milestone rows (P06 renumbered), the plan done.

## Acceptance

`lico-driver` builds and tests alone; the four moved tests are still there (counts before and after in the report); the host and window tests are green; the cold host test build is compared with the commit before **run again in the same session**; the release program links at 0.9.56; the real run: the tests of the Python suite that open a local session, a terminal and a browser tab through the port, by the chunk routine; `drift check` is run before publication.

## Personal data and security

No personal data. The port holds the loopback rule for a local model's endpoint (`parse_endpoint`: no other host, no port 0) and the list of ports a page must never reach (`listening`): both are pinned by contract tests that are new, and both were run against mutants (the check of loopback removed; the list not de-duplicated).

## Manual inspection

No screen changes (the window's `local_rows` names the port through its new crate; the behaviour is the same). The check is the real run of the Python tests that open a local session and the terminal and browser operations.

## Risks, said to the owner

- 94 uses in 34 files change a prefix: mechanical and compiler-checked; no re-export is left.
- **The selection of tests gets narrower, and this is the design, not a loss.** A change of `driver.rs` selected the module and every module that used it, directly or not (67 test prefixes of the host and the window, nearly the whole host: they all reach the port through `core` or `session`; and 185 of the Python test files). A change of `lico-driver` selects its own 16 tests, the host modules that name the component and the window (17 test prefixes: `core`, `session`, `folders`, `ipc`, `new_session`, `pane`, `registry`, `lifecycle`, `host`, `board_ops`, `terminal`, `local`, `agy`, `browser`, the two hub tests and `gui`; 181 of the Python test files), because the rule of `tests/testmap.toml` is that a component is tested by its own tests and its consumers run theirs. The hubs through the port stay checked (`driver_hubs_tests`, `ops_hubs_tests` and the modules above), and the whole suite still runs on a change of `Cargo.lock` or of the host's own manifest. I first wrote here that no selection gets narrower; that was wrong and is corrected.
- A new crate is a new cost in the cold build of the host's test binary: measured against the commit before, in the same session, and said whatever it is.
- The renumbering of P06 is mine, from the survey; it adds no work to the milestone.
