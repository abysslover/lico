# M28-P06i Plan: The Browser Tab Adapter Becomes A Component (`lico-browser`), With The Two Things It Asks Of The Host Behind A Port The Component Owns

- Status: done (local; the owner's word of 2026-12-11 "진행", on "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the steps checked; the corrections said under Steps)
- Branch: `phase/M28-P06h-browser-component` (kept from P06h; the work of P06i is on the same branch, after `8bceb30`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06h (`lico-pages 0.0.1`, the remembered pages that the adapter writes)
- Version of the program: raised by one patch (0.9.62) in the last step; the component starts at `lico-browser 0.0.1`

## What this phase is for

`browser/` is the adapter of the browser tab (`M17-P06`, `M20`, `M22-P05c`): it starts the engine (Moli, a pinned release, hash-checked) only when a tab asks, behind `lico-sandbox` and the fetch guard `lico-proxy`, drives it with `lico-cdp`, keeps one `lico-browser-view` model per tab, installs the engine when it is absent, and plugs into the driver port (`lico_driver::register_ops`). It is 3,618 lines of code in 14 files and 1,296 lines of tests in 6 files (78 tests), and it is already shaped as a component: **no hub names it** (only `register()` is called, from `browser_cli.rs` and `main.rs`), and it names components for everything else (`lico-engine` 22 times, `lico-util`, `lico-browser-view`, `lico-frame`, `lico-driver`, `lico-sandbox`, `lico-cdp`, `lico-proxy`, `lico-png`, `lico-pages`).

## SEEN IN CODE (2026-12-11)

- **Two edges to the host, both in `ops.rs`**: (1) `state_dir_of` downcasts the opaque `shared` of the driver port to `crate::core::Shared` and takes `cfg.registry_dir.parent()` (the state directory, where the setting file `browser.json`, the remembered pages and the engine folder live); (2) `env!("CARGO_PKG_VERSION")` is the `lico_version` that the user agent carries (`Lico/<version> Moli/<release>`): moved as it is, the component would send its own `0.0.1`, the same trap as `initialize` in P06g.
- A third edge is in tests only: `ops::tests::world_with` builds a `Shared` with `crate::driver_hubs_tests::shared`; `system_tests.rs` uses `crate::cli::call_once` (the socket client) and the real executable (`LICO_BIN`) and the fake engine (`LICO_FAKE_ENGINE`), and `real_probe.rs` uses the rig of `system_tests`.
- The six system tests are named by path in `tests/system_tests.toml` (`browser::system_tests::...`) and are `#[ignore]` (run by `cargo xtask system`, which today runs no entry, a P08 item); the Python tests `test_browser_tab.py` and `test_browser_light_theme.py` run the real executable and stay.
- Tests: engine 11, fonts 2, installer 8, map 10, ops 13 (inside `ops.rs`, from line 500), ops install 3, pages ops 5, profile 6, reserved 1, search 4, sha256 2, watch 6 (71 pure or loopback tests), system 6 and real probe 1 (host).
- `ops.rs` is 782 lines of the 800 allowed (280 of them its test module): the port cannot be added there without moving the tests out (a move of the tests to `ops_tests.rs`, in its own commit).
- Four private `extern "C"` blocks (`installer.rs`, `supervisor.rs`, `engine.rs`, and the system test), one private `sha256` of 109 lines (a second copy beside `lico-archive`'s), external programs in tests and the installer: `tar`, `curl` (looked up by `find_tool`, a fake one in the tests) and `mkfifo`.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

**Purpose.** Run the browser tab: operations `browser.open`, `list`, `close`, `shot`, the window operations (`click`, `scroll`, `type`, `key`, `reload`, `back`, `forward`, `address`, `watch`, ...) and `browser.reopen`/`forget`, answering the driver port's `Ops`; start the engine only when a tab asks and end it with the last tab; install the pinned engine when it is absent (download, listing check, hash check, one file, never over a link); keep one model per tab and at most 8 tabs and two engines. It owns no session, account, hub or window: the host gives it the state directory and the version of the program through the port.

| Name | Meaning |
|---|---|
| `Browser::new(surface: Arc<dyn Surface>, version: &str) -> Arc<Browser>` | PROPOSED: the adapter; `version` is what the user agent says is Lico's (the host gives its own). Implements `lico_driver::Ops` (SEEN). |
| `trait Surface: Send + Sync` | PROPOSED: the host's side: `state_dir(&self, shared: &Opaque) -> Option<PathBuf>` (the state directory of the host the call came from; `None` when the handle is not the host's). |
| `Browser::stop()` | SEEN: ends the engines (the host's end of run). |
| `valid`, `valid_common`, `valid_tab_id`, `valid_shot_path` and the name lists | SEEN: the validation that `lico_driver` and the window ask; today `pub` inside the host; to be narrowed to what a user names (the compiler lists it). |
| `testing::{serve, Reply, ...}` | PROPOSED: only with the feature `testing`: the loopback server and the fake archive of the installer tests, for the system tests that stay in the host. |

**Invariants (SEEN, pinned by the moved tests).** The engine starts only when a tab asks and ends with the last tab; at most 8 tabs and 2 engines; the engine is hash-checked before it runs and is one file in an owner-only folder, never over a link; the fetch guard and the sandbox are always in front of it; a page never reaches an operation; the user agent is `Mozilla/5.0 (X11; Linux x86_64) Lico/<version> Moli/<release>` with the version the host gave. A new invariant (PROPOSED): **the version the host gave is the one in the user agent** (a contract test with a fake engine's recorded override, and a test of the glue).

**Dependencies.** `lico-driver`, `lico-engine`, `lico-browser-view`, `lico-frame`, `lico-cdp`, `lico-sandbox`, `lico-proxy`, `lico-png`, `lico-pages`, `lico-util`, `serde_json`; external programs `tar`, `curl`, `mkfifo` in tests (`external`). Nothing of the host.

**Versioning.** A change of an operation (its fields or answer), of a cap, of the fence, of what the engine is told (user agent, arguments) or of `Surface` is a new version. The host pins `=0.0.1`. The engine contract number stays in `lico-engine`.

**Pattern.** Dependency inversion with a port the component owns (`Surface`), as `lico-local` and `lico-agy`, but with one method: the adapter is already an `Ops` behind the driver port.

## Where each test goes

71 tests move with `git mv` into the component (the module's own unit tests; `ops::tests` first moved to `ops_tests.rs` in a commit of its own so that `ops.rs` has room); `world_with` is rewritten to build a `Surface` fake that answers a folder of the test (the test that read `driver_hubs_tests::shared` changes its fixture, not its assertions). The 7 tests that need the real executable (`system_tests`, `real_probe`) stay in the host under their paths (so `tests/system_tests.toml` is unchanged), using `lico_browser::testing`. New: the glue in the host (about 3 tests: the state directory is the parent of the registry folder; a handle that is not the host's gives none; the user agent reaches the engine with the program's own version) and `tests/contract.rs` (about 8: the operations answer through the `Ops` trait with a fake surface, a tab never opens without the engine's file hash-checked, the engine absent says how to install it, the limit of 8 tabs, `close` of the last tab stops the engine, the version in the user agent).

## Steps

1. [x] S1 `ops_tests.rs` split from `ops.rs` (a move, its own commit), so that the port has room.
2. [x] S2 `components/browser/` (manifest, `SPEC.md`, the 14 source files and 6 test files with `git mv` from `hostd/src/browser/`, `Surface`, `Browser::new(surface, version)`, `testing` module), `Cargo.lock`.
3. [x] S3 `tests/contract.rs`, then the receipt (`cargo xtask test lico-browser --record --offline`), `check`, `graph`, `verify`.
4. [x] S4 The host: `browser/mod.rs` as the glue (`register()`, `HostSurface`), `browser/tests.rs` for the glue and `system_tests.rs`, `real_probe.rs` kept with their paths; `hostd/Cargo.toml`, root `Cargo.toml`; `tests/testmap.toml`, `tests/test_selection.py`, the module name searched in `tools/`, `tests/`, `components/`; a graph guard in `tools/xtask/tests/tools.rs` (nothing but `host` names the component).
5. [x] S5 Mutants (the component against its tests, the glue against the host tests), measure (cold host test build against the commit before in the same session, host and window edit builds, tests, release program both ways, host graph), the Python tests of the browser tab against the release program, 0.9.62, CHANGELOG, the report, the milestone row.

   **Corrected after S5: 73 unit tests (71 moved, two new: the fence of a local or an ordinary engine, and the mode of the staging folder, besides three moved tests made stricter) and 7 contract tests were built (about 8 planned); the user agent's version is pinned by the host's system test run by hand and not by a contract test (an engine process is needed to see it); the glue has 2 tests (about 3 planned); one new file `testing.rs` and the feature `install_seam` (the plan did not see that the install seam of the system tests lives in the moved installer) are in the component; `fence_policy` was taken out of `bring_up` so that the fence of a local tab can be tested without an engine (no change of behaviour); the host dropped four dependencies it no longer names.**

## Acceptance

`lico-browser` builds and tests alone within its budget (256 MiB, 30 s; 71 tests with loopback servers and `tar`, measured, not assumed); every one of the 78 tests has an owner and the counts before and after are in the report; the host and window tests are green; `test_browser_tab.py` and `test_browser_light_theme.py` pass with the release program of the commit; the six system tests named in `tests/system_tests.toml` still resolve to a path (run by hand with `LICO_BIN` and `LICO_FAKE_ENGINE`, since `cargo xtask system` runs no entry yet); the user agent carries the program's version (a test); no file is over 800 lines; the cold host test build is compared with the commit before run again in the same session; `drift check` is run before publication.

## Personal data and security

No personal data in the tests (a private folder, a loopback server, a fake archive, a fake engine). The security properties of this adapter each have a test that moves with the code, and the mutants are run on them: the engine file is hash-checked and never over a link, the sandbox and the fetch guard are in front of every engine, a page's text never reaches an operation or a file, and a tab for this machine's own services (`--local`) never reaches another site and is never remembered.

## Risks, said before they happen

- **This is the biggest cut of P06** (4,914 lines): the plan keeps the host's side to one method and one string so that nothing of the logic is rewritten; the only rewritten test fixture is the one that built a host `Shared`.
- **The component's tests are slower than the others** (loopback servers, `tar`, a real sandbox in a few): measured against the 30 s budget first; if over, the answer is to say it and to split the slow ones into a second test program of the component, never to raise the budget.
- **The system tests stay in the host** and depend on a `testing` module of the component; if a test helper is private to the old module and needs `pub`, the compiler lists it.
- **The release program** may grow again from generics compiled in a new crate (P06h: +48 KB for a leaf of 195 lines); measured and said as it is, and one more number for the build-size item of P08.
- **`cargo xtask system` runs no entry** (a P08 item): the six system tests are run by hand against the release program and said so.
