# Tests

The suite is `tests/test_*.py` (pytest) and the Rust unit tests (`cargo test --bin lico`). Tests use synthetic fixtures and
meaningful failure conditions: host and window lifetime, snapshot and delta continuity, account isolation, an unavailable keyring,
secret canaries in every sink. Unit, integration and acceptance evidence stay distinct: the **acceptance** group (a clean clone
builds the same executable twice) has its own command and its own triggers; the daily run leaves it out. (The retired prototype clients and hosts were deleted in M16-P01; git history keeps them at `6712fe5`.)

## Commands

Run them in the heavy lane (`pri-heavy --label lico --cap 5G --wait 3600 -- …`); `PYTHONPATH=src:.` and `LICO_BUILD_ROOT` are set by the runner.

The suite needs Python 3.11 or newer: `requires-python = ">=3.11"` in `pyproject.toml`, because five files import `tomllib`; `tests/test_python_requirement.py` pins the bound.

| | |
|---|---|
| `python -m lico_measure.suite run` | build once (not when the sources hash to the one the binary was built from), then every test file on up to 15 workers |
| `… run --changed [BASE]` | only what `git diff` needs (staged, unstaged, new, and committed since BASE) |
| `… run --receipts` | skip a file whose receipt is current: it prints `skipped (receipt)`; a file that failed last time always runs. With `--changed` it also skips a file that passed in the last such run when no change since that tree needs it (`src/lico_measure/lastpass.py`, M31-P14): a correction of one file runs the tests of that file, not of the whole phase again |
| `… run --cold` | ignore receipts (the cold run is the whole suite with none skipped) |
| `… select --changed [BASE]` | print what a change needs, run nothing |
| `cargo xtask graph [--cut] [--json OUT]` | (M15) the module graph of the crate read from its source: edges, test-only uses, the cycles, the layers; run it from the repository root |
| `cargo xtask check` / `verify` / `test NAME [--record]` / `test --stale [--record]` / `test --all [--record]` / `surface-check` / `hash NAME` | (M15, M30-P22) the components under `components/`: the manifests and the dependency graph; the receipts against both `hash` and `surface_hash` (under Option B, a dependent hashes its dependency's `surface_hash`, so held edits inside a fresh `tests/solid.toml` record leave dependents valid while unrecorded, promise, literal, or test-line edits mark them stale); isolated or batched parallel (`--stale` / `--all`, `--jobs N`) component runs against their budget writing `RECEIPT.json` with `--record`; `surface-check` prints what it reads of each file with a record |
| `cargo xtask test lico-png` | (M15-P03) the first component's own tests, each test binary alone against its budget; `suite select` names it when a file under `components/png/` changes, with the cargo tests of the program modules that name it |
| `cargo xtask solid measure PATH…` / `survey COMPONENT_DIR…` / `verify [--since REV]` / `again` / `list` | (M30-P13; with `--times` the seconds of each part of a measure and of its longest changes, and a change that was noticed only because the tests did not end is named with those tests, M30-P20) is a source file of a component held by the tests of its own component? Every small change of the file (a comparison swapped, `&&` for `\|\|`, `true` for `false`, `+` for `-` and the like) is made in a copy of the tree and the component's tests are run: a file every change of which is noticed is solid and gets a record in `tests/solid.toml` (the hash of the file and of the test code of its component). `suite select` then leaves out the tests of the modules that use the component for a change inside that file, as long as the record is of the file as it is, only bodies of functions changed, no text, character or number in them changed (the measure tries no such change), and no line of the component's tests was taken away. A fault in a check is what lets a test do what the check was there to stop, so the build and the tests of a changed source run in a cage (`tools/xtask/src/cage.rs`, `tools/xtask/tests/cage.rs`; Linux on x86_64): they write only under the build and scratch folders of the measure, a signal reaches only what was started inside, the home, the temporary folder and the folder of sockets are empty folders of the scratch, each test program has 4 GiB and a limit of time, and what is left behind is ended. The scratch is taken away before each run and when the measure ends, also a folder a test locked (M30-P14; what cannot be taken away is an error). A component whose unchanged tests do not pass in the cage, or pass once and not when they are run again, is refused, not guessed. A record of another content of the file or of other tests is stale, and no commit holds one (the guard in `tests/stage/tests/all/tree/solid.rs`): after a change of a solid file or of the tests of its component, `again` measures the stale records again, keeps those that still hold and drops the others. For a changed source the measure runs the tests inside the library first and the tests beside it and the examples of its documents only when those noticed nothing (M30-P17). A record is measured once: the publication asks that none is stale (`list` says `0 to measure again`) and measures nothing again; `verify` stays for a doubt. It runs the guard tests on the tree as committed (M30-P18: a test that asked the real tree about a file with a record passed only before each commit). The tests of the records are among those of the tree, which run at every commit; the tests of the tool (`tools/xtask/tests/solid_*.rs`) run when the tool changes (M30-P19). What a measure found of each change is kept (`tools/xtask/src/solid_kept.rs`; private files under the build root) and taken again, the change not run, while the function the change stands in has the text it had to the character, the file promises what it promised, and the tests of the component hold every line they held: a change inside one function runs the changes of that function, and a test that was added runs none (the tests as they are still run once). A change that went unnoticed is never kept. Nothing is said by this of what the other functions of the file do now, as a record says nothing of the other files of its component; `measure --whole` and `verify` take nothing from the last measure and run every change (M30-P21). In M30-P22, the cage links with `rust-lld` when available, and unchanged tests run once (pure test execution time parsed from `finished in X.XXs` lines) instead of twice. `changes PATH…` prints what a measure of a file would try and runs nothing; a cage whose starter is gone ends what it holds |
| `[component_areas]` of `tests/testmap.toml` | (M31-P02b) the area of a component: a change of one of its sources that leaves what other crates can name of it as it was (`src/lico_measure/inside.py`: the plain `pub` items, the public types and traits whole, the `impl` of a trait; read by lines, a doubt counts as public) or only adds to it (M31-P03: every line that was shown still is, in its order), runs the component's own tests and the tests of that area, and no test of the other modules that use the component. A component with no line there is selected by the modules that use it, as before. `suite select --changed` says which rule was taken |
| `cargo xtask accept` | two clean clones build the same executable; due when a trigger of `testmap.toml` changes, and before a merge or a release |
| `cargo xtask notices [--write]` | whether the third-party notices in the program are what its crates say; `--write` writes them again |
| `cargo test -p lico-xtask` | the tools' own tests; the runner runs them as a job of its own (`suite run`), and `suite select` names them when `tools/xtask/**` or the workspace manifest changes |
| `pytest -p lico_measure.ledger --ledger FILE tests` | the ledger: per test wall time and peak memory of the whole process tree |

`budget.toml`: 15 s per test unless an entry gives more with a written reason; the cold run fails over 180 s and the memory over 4 GiB
(all workers together); the summary names every test over its budget. `testmap.toml`: what each test file starts and where each
Rust module runs; a changed file nobody declared selects everything. `size_allowlist.toml`: no `.rs` or `.py` file under `src/` or
`tests/` over 800 lines, except the listed ones, which may not grow.

## Before you add a test

1. **Does a smaller test already cover it?** A unit test in the module, or a test of the host alone, comes before a window test.
   If a stronger test covers a weaker one, delete the weaker one and say which covers it.
2. **Which module does it map to?** Name the Rust modules and Python sources whose change should run it. A test file starts in
   `testmap.toml` under `[areas]` (`gui`, `host`, `cred`, `cli`, `synth`, or none); without that line it runs for every Rust change.
3. **Which class is it, and what does it cost?** Class from the ledger (`python -m lico_measure.ledger_report LEDGER.json`):
   L0 unit (no process), L1 protocol (a host, no display), L2 a window client without a display, L3 end to end on an X server,
   A acceptance (a build or a clone). A new L3 test needs a reason; the ledger gives its seconds and peak MiB. Over 15 s needs an
   entry in `budget.toml`. The only client row is `a2` (the product under its old name).
4. **Can it share a fixture?** One X server, one host or one input method per module (`captures.ProductWindow`,
   `ime.CompositionRig`) instead of one per test, without making a test depend on the one before it. Wait for a condition
   (the frame counter, a line in the log, a state in the status), never for a fixed sleep.
5. **Is it a main-path test or an exhaustive check?** The suite holds what a change must keep true on the main path. An exhaustive
   differential (millions of lines, every codepoint) stays outside the suite, in a measurement script (the `exp/` experiments were removed in M15-P02), and the suite
   keeps a sample of it.

Each test has its own socket, run directory and display (`rig.private_dir()`, `Xvfb` on `-displayfd`); the parallel runner gives each
worker its own client home (`LICO_WORKER`). A test that needs something global (a fixed port, a fixed path under `private/`, a
process found by name) cannot run beside others: make it unique per test.

## Rust unit tests that start the real program

A few Rust tests start the real `lico` (the helper process, `helper::tests`: a real capture on a private Xvfb). They find it in the environment
variable `LICO_BIN`; the suite sets it to the release binary it has just built (`<build root>/host_hostd/release/lico`). Without the variable they use
`private/build/host_hostd/release/lico` of the repository, and a binary that is not there is a failure with the path in the message, never a skip. By
hand: build it first (`cargo build --release --locked --offline --bins`), then `LICO_BIN=... cargo test --bin lico helper::`. The test of the property
"a host is unchanged after jobs" reads `/proc` and so runs in a process of its own: the test binary starts itself again on an `#[ignore]`d driver test.
