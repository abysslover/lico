# M28-P06f Plan: What A Program Offers For Its Model And Effort Becomes A Component (`lico-offered`), Before The Adapter That Names It Five Times

- Status: done (local; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the steps checked; two corrections said under Steps)
- Branch: `phase/M28-P06f-offered-component`, on `phase/M28-P06e-local-component` (`6274e56`; P06e is local, P05b to P06d are published, PR #27)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P06e (`lico-local 0.0.1`); the survey of P06 is in [the plan of P06a](20261211_17_M28-P06a_procs_component_plan.md), its renumbering in [that of P06c](20261211_21_M28-P06c_driver_component_plan.md), and this phase renumbers it once more (below)
- Version of the program: raised by one patch (0.9.59) in the last step; the component starts at `lico-offered 0.0.1`

## Why this phase, and the renumbering

The next of the survey was `agy` (P06f). Reading it again, five of its edges to the host are one module: `offered` (the models and efforts a program says it takes, the check of a choice, the table of waiters for the answer of a program to a switch). `conn.rs` holds its type in the enum of effects and `mod.rs` calls its functions; the module's own header says "the module is a leaf: no process, no session, no other module of the host". It is the same shape as `lico-text` in P05b: a leaf that an adapter needs below it. So it goes first and the rest of the survey moves down one letter: **P06f `offered`, P06g `agy`, P06h `browser`**, then P07 and P08 as before.

What I saw of `agy` while looking (for P06g, not decided here): its 38 tests of `conn.rs`/`map.rs`/the queue are all pure (none builds a `Session` or a `Shared`), so they move with the component; the host's edge is the 90 lines of `Actor::apply` that put what the conversation decided into the session, and the start (the folder, the account's home, the grant of the tool `bot`). The port will be larger than `Surface` of `local`.

## What this phase is for

`offered.rs` (276 lines, 30 tests in `offered/tests.rs`, 344 lines) is what a live session offers for its model and effort (`M25-P14`). The three programs say it in three shapes (Claude's help names aliases and levels, Codex's `model/list` lists models with the efforts each takes, agy's `session/new` lists families and the levels of `thought_level`); the module cleans and caps each into one shape (`Model`, `Offered`), checks a choice against it (`check`) and keeps the other half: the table of waiters, by which a host call that sent a request to a program waits on one thread and the reader thread of the program delivers the answer with the token of the request (`lico-opt-N`).

## SEEN IN CODE (2026-12-11)

- The module names nothing of the host: its imports are `serde_json` and the standard library; `grep crate:: offered.rs offered/tests.rs` finds nothing. It keeps one process-wide state: the table of waiters and the counter of tokens.
- Used outside it (every file, by the name given): `session.rs` (the type `Offered` in a field of `Session`), `offered_probe.rs` (`Model`, `MAX_MODELS`, `from_claude_init`, `from_codex`), `ipc/choices.rs` (`Model`, `DEFAULT`, `check`, `from_claude`, `id_ok`, `union`, `waiter`, `wait`, `forget`), `ipc/choices_tests.rs` (`Offered`, `answer`, `waiter`, `wait`, `waiting`), `folders.rs` (`DEFAULT`), `codex.rs` (`MAX_MODELS`, `from_codex`), `claude.rs` (`DEFAULT`, `TOKEN`, `from_claude_reply`, `answer`), `agy/mod.rs` (`agy_switched`, `agy_model_id`, `answer`), `agy/conn.rs` (`Offered`, `from_agy`) and `agy/tests.rs` (`Offered`). The window does not name it.
- Public and used only inside the module (and by its own tests): `LEVELS`, `CLAUDE_LIVE`, `MAX_EFFORTS`, `MAX_TEXT`, `WAIT`, `level_ok`, `clean`, `sorted`, `agy_now`; `wait_for` is used by its own tests only (with a short limit), and `wait` calls it.
- One test reads outside the module: `an_id_follows_the_rule_of_a_model_name_of_session_create` includes `tests/fixtures/model_names.json`, the table the Python test `tests/test_model_names.py` and `folders.rs` share (`tests/testmap.toml` names the source with `cargo = ["folders::", "offered::"]`). The other 29 read nothing.
- `tests/testmap.toml`: `offered = ["host"]`, `offered_probe = ["host"]`.

## Specification of the component (each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Say, in one cleaned and capped shape, what each of the three programs offers for its model and effort, check a choice of the person against it, and hold the table of waiters for the answers of a program to a switch. It owns no process, no session and no policy of any program; a text that comes from a program is never trusted (an id keeps the rule of a model name, a name keeps letters, digits and a few marks, the lists have caps). |
| Public API (SEEN IN CODE, narrowed) | `Model`, `Offered`, `DEFAULT`, `TOKEN`, `MAX_MODELS`, `id_ok`, `from_claude`, `from_claude_init`, `from_claude_reply`, `from_codex`, `from_agy`, `agy_switched`, `agy_model_id`, `union`, `check`, `waiter`, `answer`, `wait`, `wait_for`, `forget`, `waiting`. `LEVELS`, `CLAUDE_LIVE`, `MAX_EFFORTS`, `MAX_TEXT`, `WAIT`, `level_ok`, `clean`, `sorted`, `agy_now` become private (nothing outside names them). |
| Invariants and errors | An id is letters, digits, dot, underscore and dash and at most 128 characters (`id_ok`); a level is lower-case letters and short; a list is capped at 64 models and 8 efforts per model; a model that is not listed is not offered, except for Claude; an effort is checked against the model it is for; levels are sorted weakest first and a word that is not known follows in the order given. A token is `lico-opt-N` and not repeated; an answer reaches the one that waits for its token exactly once, its words are cleaned on the way, a waiter that gets no answer is forgotten and a late answer finds nobody, a token whose request could not be sent is forgotten. No panic on a text of any shape. |
| Dependencies | `serde_json` only. Nothing of the host. |
| Versioning | A change of what a program's answer is made into, of the caps, of the rule of an id or of a check is a new version; the host pins `=0.0.1`. |
| Contract tests | By the public names only (`tests/contract.rs`): the three shapes offered by the fixtures of the programs (as the unit tests have them), the check of a choice, the switch of agy (`agy_switched`, `agy_model_id`), and the waiters (an answer reaches the one that waits, the words of a refusal are cleaned, a waiter with no answer is forgotten, tokens are not repeated). The unit tests that need a private name (`level_ok`, `clean`, `sorted`, `agy_now`, `LEVELS`) stay inside the crate (`src/tests.rs`). |
| Pattern | A move of a leaf. No port: the module has no edge to cut. The type `Offered` is the one the session holds; it stays a plain value (`Clone, Debug, Default, PartialEq`) that the host stores in `Session` and the adapters fill. |

### Where each of today's 30 tests goes (nothing is dropped)

29 move with the module: those that need a private name to `src/tests.rs`, the rest to `src/tests.rs` as they are (the module's unit tests are kept together, as in P05b), and a contract test per public name is added in `tests/contract.rs` (about 8, through the public API only, so that a narrowing of a name breaks a test and not only a build). The one test that reads the shared table of model names stays in the host: it moves to `folders.rs`, next to its sibling `valid_model_agrees_with_the_shared_table_of_model_names`, naming `lico_offered::id_ok`, so that a change of the component selects it (selection follows naming). The testmap source line for the table drops `offered::` from its `cargo` list.

## Steps

1. [x] S1 `components/offered/` (manifest, `SPEC.md`, `lib.rs` from `offered.rs` with `git mv`, `src/tests.rs` from `offered/tests.rs` minus the one test, `tests/contract.rs`), the nine names narrowed to private, `Cargo.lock`.
2. [x] S2 The host: `offered.rs` and `offered/` gone, `lib.rs` loses `mod offered`, every user names `lico_offered::` (by prefix, no re-export; `use lico_offered::{self as offered, Model}` where the file uses `offered::` many times), the model-names test in `folders.rs` (folded into the existing test of the table: a test of its own took the file over 800 lines); `hostd/Cargo.toml`, root `Cargo.toml`, `tests/testmap.toml` (the line `offered = ["host"]` goes, the source line is narrowed), `tests/test_selection.py` (the set for a `Cargo.lock` change).
3. [x] S3 The receipt (`cargo xtask test lico-offered --record --offline`), `check`, `graph`, `verify`; the module name searched in `tools/`, `tests/` and `components/` before staging; the cycle of the host is measured (the module is in it through `session`, so the ratchet in `tools/xtask/tests/tools.rs` may go from 52 to 51: it is an equality, tighten it if so). **Corrected: the module is a leaf and cannot be in a cycle; the biggest cycle is 52 modules before and after and the ratchet stays.**
4. [x] S4 Mutants (about ten were planned and 37 were tried; four survived and were pinned by three new contract tests and three assertions in the test of the check; the planned ones: a cap of 65, the rule of an id with a space allowed, a level with a capital, `check` that accepts any effort, a token repeated, a waiter not forgotten, a refusal not cleaned, an agy switch that keeps the old family), measure (cold host test build against the commit before in the same session, builds after a host and a window edit, tests, release program both ways, host graph), 0.9.59, CHANGELOG, the report, the milestone row (and the two renumbered rows).

## Acceptance

`lico-offered` builds and tests alone within its budget (256 MiB, 30 s); every one of the 30 tests has an owner (29 in the component, one in the host); the host and window tests are green; the cycle of the host is measured and the ratchet stays an equality; the cold host test build is compared with the commit before run again in the same session; the release program is compared with the commit before built the same way and the difference is said as it is; `drift check` is run before publication.

## Personal data and security

None. The module takes text from a program and does not trust it; the tests that pin that (the rule of an id, the cleaning of a refusal, the caps) move with it and get mutants.

## Manual inspection

No screen changes. The choice of a model and an effort in the window and through `session.choices` is the observable: `tests/test_session_choices.py`, `tests/test_model_effort_window.py` and the other Python tests that name the choices run by the chunk routine.

## Risks, said to the owner

- **The process-wide table of waiters** lives in the component; the host's `ipc/choices_tests.rs` and `claude.rs` reach it through `lico_offered::`. Two test binaries (the component's and the host's) each have their own table; nothing shares it across a process.
- **Many callers (ten files)**: a mechanical rewrite of the names; the compiler lists every one. No behaviour change is allowed in this commit.
- The count of host tests and the selection change as in every move; the report says by how much.
