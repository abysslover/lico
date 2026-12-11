# M28-P06e Plan: The Local LLM Session Becomes A Component (`lico-local`), With Its Port To The Host Owned By The Component

- Status: done (local; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (steps marked, deviations at the end; the report says the rest)
- Branch: `phase/M28-P06e-local-component`, on `main` (`b87f233`: P05b to P06d are published, PR #27)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06d (`lico-terminal 0.0.1`); the survey of P06 is in [the plan of P06a](20261211_17_M28-P06a_procs_component_plan.md) and its renumbering in [that of P06c](20261211_21_M28-P06c_driver_component_plan.md)
- Version of the program: raised by one patch (0.9.58) in the last step; the component starts at `lico-local 0.0.1`

## What this phase is for

`local/` is the adapter of the session kind `local` (`M16-P06`): a model server on this machine as a session of its own. It asks the model itself (`lico-llm-http`, `lico-llm-wire`), keeps the conversation in an owner-only record (`lico-convo`) and runs the tool loop (`lico-toolloop`) with the tools and approvals every session has. It is 633 lines of code in four files (`mod.rs` 349, `model.rs` 200, `hosttools.rs` 43, `keys.rs` 41) and 557 lines of tests (`tests.rs` 369 with 13 tests, `system_tests.rs` 188 with 4). Of the three hubs of the host that the survey of P06a listed as its edges (`session`/`core`, the keyring, the tools), the session is the one this cut has to look at.

The module is already built on ports: the loop takes `ModelPort`, `ToolPort`, `RecordPort` and `Env` from `lico-toolloop`, the types of the target and the handle come from `lico-driver`. What is left that names the host is a short list (below), and every item is "something the host does for one session", so the cut is a port that the component owns and the host implements, not a change of behaviour.

## SEEN IN CODE (2026-12-11)

- The edges to the host (`grep crate::` over the four files, production code only):
  - `mod.rs`: `core::Shared` and `session::{Session, State}` (the downcast of the two type-erased handles in `Driver::start`; `s.settings.target`, `s.model`, `s.id`, `shared.cfg.registry_dir`); `codex::note(&mut s, text)` (a line of the host, `note`); `s.peer_turn.push_line` and `s.append(lico_text::leads::agent_record(..))` (a line the model said, `agent_line`); in `Worker::finish`, under one lock: `codex::note` for each end line, `transfer::session_label`, `s.peer_turn.finish/drop_active`, `s.mark_finished()`, `s.set_busy(false)`, `calls::flush_deferred`, then outside the lock `calls::deliver_peer_reply` and `notify::on_turn_finished`; `keyring::{Error, wipe_secret}` (the command `lico local-key`).
  - `model.rs`: `session::Session` (only for its own `note`, which is `codex::note` again).
  - `hosttools.rs`: `core::Shared`, `mcp::{Answer, Switches, list}`, `ipc::offers_the_decision_tool`, `tools::run`.
  - `keys.rs`: `keyring::{Store, Error, wipe_secret}` for the `Keyring` that reads and writes the key of a server in the person's keyring; the trait `Keys` (one method, `get`) is the seam the tests already use.
- Everything else is pure: `end_lines` (the plain words for the end of a turn, 24 arms), `describe` (a record error in words), `Clock`, `Record`, `Handle: Link`, `HostModel` (fit to the window by whole turns, the key only when the server asks, tools off for a server that cannot call them, the Ollama `show` asked once), the queue of 16.
- Users of `local` outside it: `main.rs` (`local::register()`, `local::key_command`), `lib.rs` (`pub mod local`), the graph test of the tools (`tools/xtask/tests/tools.rs:331`: the adapter is outside the cycle, no module of the library names it, `main.rs` names `local::register()`), `tests/system_tests.toml` (four paths `local::system_tests::...`, run by `cargo xtask system` with the real executable). The window's `gui::newsession::local` and `local_rows` share only the name.
- The tests (`local/tests.rs`, 13): they build a `Shared` by hand and a session through `new_session::session_create`, send input through `core::input`, read the log through `core::history`, close through `lifecycle` and resume through `core::session_resume`, against the fake server of `lico-llm-fake`. Of the 13, none tests a pure function alone; each tests the wiring, and each has an assertion on the model's side (what was sent, what the record holds) and an assertion on the host's side (what the log shows, what the state is). The four system tests start the real executable and stay as they are.
- `tests/testmap.toml`: `local = ["host"]`.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Run a model server on this machine as a session: ask it over loopback (OpenAI or Ollama), keep the conversation in an owner-only record that survives a stop and a resume, run the tool loop with a limit on rounds, calls, time and answer size, fit the conversation to the model's window by whole turns and say so, send a key only when the server asks for one and never write it anywhere, say in plain words how a turn ended. It owns no session, account, socket, log or keyring: whatever has to reach the person (a line, a tool, the end of a turn) goes through the port `Surface` that the host implements for one session. |
| Public API (PROPOSED; the names `pub` today inside a private module and the ones the host needs) | `Local` (`new(keys: Arc<dyn Keys>)`, `accepts(Option<&Target>) -> Result<(), &'static str>`, `start(Arc<dyn Surface>) -> Result<Box<dyn Link>, &'static str>`), `trait Keys { fn get(&self, SocketAddr) -> Option<String> }` (as it is), `trait Surface: Send + Sync`: `begin() -> Result<Begin, &'static str>` (`Begin { target: Target, record: PathBuf }`; the host also names the model in the status here), `note(&str)` (a line of the host, `[...]`; nothing when the session is purged), `agent_line(&str)` (a line the model said), `tools() -> Vec<ToolDef>` (the tools offered now), `call(name, &Map<String, Value>) -> Result<Answer, String>`, `finish(ok: bool, lines: &[String])` (the end of a turn: the lines, then everything the host does when a turn ends); `enum Answer { Text(String), Blocks }`. `Target`, `Api` and `Link` are the port types of `lico-driver`, which the host and the component share. `Worker`, `Handle`, `HostModel`, `end_lines`, `describe`, `Clock` and `Record` stay private. |
| Invariants and errors | `accepts` refuses no target and a target with no model (`bad_request`). `start` with no target is `bad_request`; a record that cannot be opened (damaged, readable by others, not a regular file, full) is `bad_request` after a line that says which; a torn last line of the record is cut off and said; the thread that runs the turns not starting is `busy`. A message goes to a queue of 16 (`busy` when full, `session_disconnected` after a stop); a stop cancels the open connection (the turn ends within about a second and says `[turn stopped]`) and ends the worker after the turn it is in; `purge` removes the record. A turn never writes a half answer to the record (the cut answer of a stopped stream is not kept); the record holds both sides of every finished round. The key is looked for only after the server said it wants one, goes only into an `Authorization` header and is wiped after the request; it is in no line, no record and no error. A tool call whose arguments are not a JSON object is refused without asking the host; an answer that says `"status": "pending"` ends the turn waiting. The end of a turn is always said once, through `finish`, with `ok` true for a finished or waiting turn and false for every other end. |
| Dependencies | `lico-driver` (`Link`, `Target`, `Api`), `lico-convo`, `lico-llm-http`, `lico-llm-wire`, `lico-toolloop`, `serde_json`; dev: `lico-llm-fake`. Nothing of the host. The keyring, the command `lico local-key`, the session, the tools and the notices stay in the host. |
| Versioning | A change of what is sent to a server, of the record format, of the words of an end line, of the limits or of what `Surface` is asked is a new version; the host pins `=0.0.1`. |
| Contract tests | Against the fake server and a `Surface` that records what it was told (`tests/contract.rs`, about 12): a message streams the answer line by line to `agent_line` and both sides into the record, the first request has the system message, the user message, the tools the surface offered and no `Authorization`; a tool round runs through `call` and its result is in the record and in the second request; a waiting answer ends the turn after one request and the next message starts the next; a key is asked for only after a `401`, is sent as `Bearer`, and is in no line or record, and with none stored the line says `lico local-key set ADDRESS:PORT`; a server that closes, that is gone, and that recovers on the next message; a stop cancels the stream within about a second and keeps the record without the cut answer, and `purge` removes it; a second `start` on the same record shows the model the earlier turns; a torn last line is cut and said and a damaged record is refused and said; a model that cannot call tools is asked again without them and stays text only; the oldest whole turns that no longer fit are left out and said, and a message too big for the window is refused; an Ollama server is asked its window and its tools once, a window the person chose is not overruled. Unit tests: `end_lines` for every kind of end (a table of the 24 arms, the words pinned), `describe`, `accepts`. |
| Pattern | A move with **dependency inversion**: the component owns the port (`Surface`), the host implements it for one session (`HostSurface`) and plugs the component into the driver port with a small `Driver` (`Port`) that does the two downcasts, as `terminal` does. The host's `finish` is one method of the surface, so that what runs under one lock today (the end lines, the peer turn, idle, the deferred replies) still runs under one lock. |

### What stays in the host (`local/`, about 200 lines)

`mod.rs`: `register()`, `Port` (a `Driver`: `kind`, `accepts` by the component, `start` that downcasts the two handles, makes the `HostSurface` and hands it to the component; `with_kind` for the tests), `HostSurface` (the six methods over `Shared` and the session: `begin` reads the target, names the model, makes the path under `registry_dir`; `note` and `agent_line` as today; `tools` from `mcp`/`ipc`; `call` from `tools::run`; `finish` as `Worker::finish` is today), the command `key_command`; `keys.rs`: `Keyring` and the two functions of the command; `hosttools.rs` shrinks to the two functions over `mcp`/`ipc`/`tools`. The four system tests and the tests of the wiring stay (below).

### Where each of today's 13 tests goes (nothing is dropped; each assertion has one owner)

| Today | Component (`lico-local`) | Host (hub test) |
|---|---|---|
| model named from the start | | stays: the status names the model (`begin` of the surface) |
| a message streams the answer | lines to `agent_line`, the record, the request, no key | the real log shows the lines and `[turn completed]`; the tools offered are the host's, in its order |
| a tool round | the call goes through `call`, the record, the second request | the real tool `sessions` answers |
| a tool that needs a card | waiting ends the turn, one request, the next message continues | the real card tool leaves its card and the decision message of the host starts the next turn |
| a key only when asked | all of it | |
| a server that is gone | the lines, the recovery | the session stays running and idle after a failed turn |
| a close cancels | the cancel within a second, the record without the cut answer, `purge` | the real close ends in `Disconnected` and says `[turn stopped]` in the log |
| a resume | a second start sees the earlier turns | the real resume reads the record again and a purge removes it |
| a damaged record | the torn line cut and said, the damaged one refused and said | the real resume of a damaged record is `bad_request` and the log says why |
| chat only, window, Ollama | all of it | |
| the key command refuses | | stays |

## Steps

1. [x] S1 `components/local/` (manifest, `SPEC.md`, `model.rs` and the pure parts of `mod.rs` moved, `lib.rs` with `Local`, `Handle`, `Worker`, `Surface`, `Begin`, `Answer`, `Keys`), the unit tests (`end_lines` table, `describe`, `accepts`).
2. [x] S2 `tests/contract.rs` (about 12, with a recording `Surface`), then the receipt (`cargo xtask test lico-local --record --offline`), `check`, `graph`, `verify`.
3. [x] S3 The host: `local/mod.rs` as the glue (`Port`, `HostSurface`, `register`, `key_command`), `keys.rs` loses the trait, `hosttools.rs` shrinks, `tests.rs` becomes the hub tests above (nine), `system_tests.rs` unchanged; `hostd/Cargo.toml`, root `Cargo.toml`, `Cargo.lock`.
4. [x] S4 Testmap (a line for each new host file, if any), `tests/test_selection.py` (the set for a `Cargo.lock` change), the classifier of staged paths names no file that would select everything; `tools/`, `tests/` and `components/` searched for what names the module before staging.
5. [x] S5 Mutants (the component's code against its tests; the host's glue against the hub tests), measure (cold host test build against the commit before run again in the same session, builds after an edit of a host and a window source, tests, release program, host graph), the four system tests of `local` against the release program, patch 0.9.58, CHANGELOG, the report, the milestone row.

## Acceptance

`lico-local` builds and tests alone within its budget (256 MiB, 30 s); every one of the 13 tests has an owner (the table above) and the counts before and after are in the report; the host and window tests are green; the four system tests of `local` pass with the release program of the commit (`cargo xtask system`, `LICO_BIN`); the graph test of the tools still holds (the adapter is outside the cycle and is named only by `main.rs`); the cold host test build is compared with the commit before run again in the same session; the release program links at 0.9.58; `drift check` is run before publication.

## Personal data and security

No personal data; the tests use a private folder and the fake server on loopback, no real server, no real keyring (a store in memory), no billable turn. The security property of this adapter is the key: it is read from the keyring only after the server asks, sent only as an `Authorization` header, wiped after the request, and in no line and no record; the test that pins it moves with the code and gets a mutant (the key written to a note). The loopback-only rule is `lico-llm-http`'s and does not move.

## Manual inspection

No screen changes. The check is the real run: the four system tests (a message streams into the log of a real host, a tool card waits and the answer ends, a stop cancels within about a second, a vanished server is said and the session recovers) against the release program, and `tests/test_menu_tree.py` and the other Python tests that create a `local` session through the window or the socket, by the chunk routine.

## Risks, said to the owner

- **The port is the largest of the adapters so far** (six methods) because `Worker::finish` does eight things under one lock; it stays one method of the surface so that no ordering changes. If a mutant or a test shows that the split changes what the log shows, the phase stops there and says so.
- **The tests multiply**: 13 tests become about 12 in the component and 9 in the host, each with fewer assertions; the total moves up and the selection for a change inside the component gets narrower (its own tests, the host's `local::` prefix and the Python tests that create a `local` session). The report says by how much.
- `Local::with_kind` (a test registers its own kind) stays in the host's `Port`; a second registration replaces the table, so the hub tests build their own `Port` and only the registration test goes through `register()`.
- The `Keyring` and `lico local-key` stay in the host: the keyring is the host's own module (`keyring.rs`, also used by accounts); moving it is not this phase.

## Deviations from this plan (1.0.1)

1. **The host has 12 hub tests, not nine.** Nine are the nine of the former 13 that stay. Three are new, added after the first round of changes of the glue showed six survivors: the driver refuses a session with no target or an empty model (and the mapping of a tool's answer, a picture is not text, became a function of its own so that a test can say it); the answer of a turn that ended well goes back to the session that asked and the words of a failed turn do not; a reply that waited for the turn is sent when the turn ends. One change of the glue still survives, the notice at the end of a turn, which does nothing under test; it is said in the report and not pinned.
2. **The selection of tests does not get narrower** (the plan expected it to): the module was already named by one prefix (`local::`) and 180 Python files, and so is the component, plus its own 18 tests.
3. **The release program grew by 76,288 bytes** (+0.49%), the first move to change it by more than a few hundred bytes; the symbols of two unstripped builds are in the report. Not changed here.
4. **`cargo xtask system` does not run any entry** (it picks the test program of the package `lico`, which has no tests): the four system tests were run directly with `LICO_BIN` set to the release program of the commit and passed. Left for the re-look of the host's tests in P08.

