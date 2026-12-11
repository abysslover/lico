# M28-P06g Report: The agy Session Is A Component (`lico-agy`), And The Host Keeps A Glue Of 238 Lines

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_29_M28-P06g_agy_component_plan.md](../../../plans/202612/20261211/20261211_29_M28-P06g_agy_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06g-agy-component`, on `phase/M28-P06f-offered-component` (`b3a4601`); the plan is `d1b22b2`
- Program version: 0.9.60

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/agy/` (`lico-agy 0.0.1`; dependencies `lico-agy-store`, `lico-driver`, `lico-offered`, `lico-procs`, `lico-text`, `lico-util`, `serde_json`; feature `testing`): `src/lib.rs` (377 lines: the port `Surface`, `Begin`, `Applied`, `Wire`, the adapter `Agy`, the handle, the actor with its threads), `src/conn.rs` (444) and `src/map.rs` (475) moved with `git mv`, `src/tests.rs` (738), `src/tests/note.rs` (78) and `src/tests/servers.rs` (41) moved with the tests of the conversation, `tests/contract.rs` (474, 18 tests), `SPEC.md`, `RECEIPT.json`. |
| S2 the host | `agy/mod.rs` is the glue: 238 lines (was 455 in the module and 2,229 in the whole of `agy/`): `Port` (the driver port: two downcasts and `start`), `HostSurface` (what the component asks of one session: `begin`, `attach`, `note`, `apply`, `ended`), `bot_server` and `ToolKey`. `host.rs` names `agy::Port::new(..)`; nothing else names the module. |
| S3 the tests | The 37 unit tests of the conversation moved with the code; the test that holds the mapping to the three files of the Python reference stayed in the host (it reads `tests/fixtures/agy_acp/`), and 12 tests of the glue were written (below). |
| S4 selection and guards | `tests/test_selection.py` knows `lico-agy` (and a change in `lico-text` now selects it too); `tools/xtask/tests/tools.rs` has a guard that the glue is outside the cycle, that only `host` names it and that `conn.rs` and `map.rs` do not come back; four paths in comments and documents that named the moved files are corrected. |
| S5 the rest | mutants (below), measure (below), 0.9.60 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## The port the component owns

`Surface` (five methods) is implemented by the host for one session. The one decision that carries the cut: **the effects of a turn are given to the host in one call** (`Surface::apply(wire, pid, heard, effects) -> Applied`), so the host applies them under one lock of its session, in order, exactly as the module did; the guard `agent_pid != pid` covers the whole batch. What the host decides at once (an approval in the mode `auto`, one over the cap of 64 waiting) comes back as `Applied::answers` and the component feeds it to the conversation and applies what comes of it, as before. `Wire` (`send`, `turn_ended`, `ask`, `forget_asked`) is the part of the component the host touches while it holds that lock, so no call takes another lock of the host.

One thing had to be made explicit: `initialize` carried `env!("CARGO_PKG_VERSION")` of the host. Moved as it was, it would have told the program the version of the component (0.0.1). The host now gives it (`Begin::client_version`), and a contract test and a test of the host pin it.

## Where each of the 38 tests went

| Today (38) | Component | Host |
|---|---|---|
| the mapping, its bounds, records, approvals and answers (11) | all | |
| the order of the conversation, the queue, the deadlines (13) | all | |
| the note of the place and the servers (6) | all | |
| the environment of the program and the queue of the handle (7) | all | |
| the mapping against the three files of the Python reference (1) | | kept (`agy::tests::each_fixture_maps_to_...`) |

37 moved, one stayed, none dropped. New: 2 unit tests (an empty model name, an id the program uses again in a later turn) and the literal values of the two deadlines in an existing one; 18 contract tests (11 first, 7 more after the mutants); 12 tests of the glue in the host (one of them the fixture test above). Component 39 + 18 = 57, host `agy::` 13, so the total moves by -25 + 57 = +32.

The 12 new tests of the host, each with a host built by hand and no real program except one: the start (folder, stored conversation, version of the program, no account home, no tool, a note that names no tool), the refused starts (a deleted session, an account removed under a session) and the home of an account, the tool `bot` (its key ends with the surface; named in the note only then), the process that becomes the session's (and a deleted session takes none), what a batch of effects does to the log, the wire and the state (and only for the process that is the session's), a switch that reaches the call that waits, the end of a turn, an approval (auto, put to the person with numbers, denied over the cap of 64), the end of the process, the Port (kind, folder, no model of the host's), and one real round of a turn through the component and the driver port with a shell script as the program, which also checks the version the program is told.

## Measured (one run each unless said, said as it is)

| | Before (the commit before, built again in this session with the same script) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,088 MiB | 1,051 MiB (485 MiB under the bound of 1,536) |
| Build after a host edit (host tests) | | 706 MiB |
| Build after a host edit (window tests) | | 689 MiB |
| Build after a window edit | | 685 MiB (686 in the second run) |
| Component test build | | `lico-agy` 222 MiB |
| `lico-agy` alone | | 57 tests in 0.34 s, peak 21.0 MiB (budget 256 MiB, 30 s) |
| Tests | 2,572 | 2,604 (926 window + 950 host + 57 `lico-agy` + the other components as before) |
| Release program (built fresh the same way, the commit before in a worktree) | 15,670,160 bytes | 15,744,656 bytes (+74,496, +0.48%) |
| Release program of the committed tree (the one the owner runs, built in the repository's own target folder after the commit) | | 15,725,552 bytes (+55,392, +0.35% over the commit before; 19,104 bytes smaller than the staged tree built above) |
| Release build (wall, peak) | 2:24.95, peak 818 MiB | 2:22.17, peak 815 MiB |
| Host graph | 207 modules, biggest cycle 52 | 203 modules, 411 production edges, biggest cycle 52 |
| Test selection for a change inside it | the whole host: 67 prefixes, 185 Python files | `lico-agy`: its 57 tests, and what names `agy::` (see the plan) |

The cycle did not shrink, as for `lico-offered`: the module was never in it (`host` is the only module that names it), so the guard added to `tools/xtask/tests/tools.rs` says so and the ratchet stays an equality at 52.

## Changes of the code tried against the tests

`private/scratch/202612/20261211/00016_m28_p06g_mutants/mutants.sh`, one change at a time, each restored after.

- **The component (54).** 42 failed the tests at once. 12 survived; ten were pinned with a test each (the two deadlines as literal values, an empty model name, the telemetry flag and the folder of the program, a refused input that kept its place counted, the stop of the handle, what was said and not ended and the inputs that never reached the program at the end of the output, a switch nobody answered, a line over the limit that is no whole message, a permission request the reader cut, and an id the program uses again in a later turn that was answered from the request the turn had left); all ten now fail the tests. **Two stay alive and are the same behaviour by design:** `Conn::answer` asks `mapper.waiting(id)` besides the list it holds, and the list and the mapper's pending set are the same set once the list is cleared at the end of a turn (the clearing is pinned by the test above), so the second check cannot be seen from outside; and `forget_asked` at the end of the process only frees memory, because `alive` is already false and `Handle::answer` answers `session_disconnected` before it looks at the table. The code moved without a change of behaviour, so they were left as they are.
- **The glue (29).** 27 failed the tests at once, two survived (the note named the tool whether or not the program was given it, and `Port::accepts` took any target) and were pinned; 29 of 29 now fail.
- **The mapping (`map.rs`) was not mutated again.** It moved byte for byte with its tests and the three fixtures; what the 37 tests held in M25 they hold now.

## Deviations, said plainly

1. **The plan counted 11 contract tests of its own and about nine tests of the glue; 18 and 12 were built**, because the mutants found seven behaviours of the component that nothing watched and two of the glue.
2. **The hub test for "a ninth approval waiting is denied" is really a test of the host's cap of 64 (`MAX_APPROVALS`)**; the component's own cap is 8 (`MAX_PENDING`, in `map.rs`), and it is held by the unit tests of the mapping. The plan named the wrong one.
3. **The release program grew more than the two phases before.** The release program grew by 74,496 bytes (+0.48%), more than the +19,264 of P06f and about the +76,288 of P06e, and said as it is. Built again with the symbols kept and compared symbol by symbol (`private/scratch/202612/20261211/00017_m28_p06g_symbols/`): the sized symbols grew by only 35,740 bytes; the functions of the adapter together (the old module's 83,933 bytes; the component and the host's glue now 88,847) by +4,914; the rest is generic code of the standard library (the instantiations move between units: `mpmc::Sender::send` +28,977, `mpmc::zero::Channel::send` -16,406, `mpmc::array::Channel::send` -11,950, a B-tree node handle -31,080 and `VacantEntry::insert_entry` +24,855), and the old module's functions that left the host were replaced by the component's. By section the growth is `.text` +61,856, the unwind tables +4,840, the relocations +3,336, the relocated read-only data +2,872 and the strings +1,408; about 26 KB of the `.text` growth belongs to no sized symbol and I did not look for a reason beyond this. The same code built from the committed tree in the repository's own target folder (the program the owner runs) is 15,725,552 bytes, 19,104 smaller than the staged tree built in a fresh folder, so **the growth is +55,392 to +74,496 bytes (+0.35% to +0.48%) by how the tree is built**, and I do not know why one build of the same code is 19 KB unlike another (P05f saw the same, in the other direction). The commit before was built in a worktree of another path, so its program is 32 bytes unlike the P06f release of the same code (15,670,192).
4. **The cycle did not shrink** (above); the module count of the whole graph went from 207 to 203, none of them in the cycle.
5. **A wrong test of my own deadlocked** (one expression took the lock of the session twice, so the test of the end of a process waited forever); it was found by running each new test alone with a timeout of 30 s, and fixed in the test.
6. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budget its 256 MiB and 30 s, the build guard 1,536 MiB, the 800-line limit holds (the largest file touched is the component's `tests.rs` at 738 lines).

## Open observations (not done here)

- Everything from the P06b, P06d, P06e and P06f reports that was left open is still open (`bytes_text`, five private `O_NOFOLLOW` copies, the `external` line of `lico-util`, the 30 s `agy` process of the moved terminal test, the `cargo xtask system` runner, the notice at the end of a turn).
- `lico-agy` keeps its own `extern "C" fn kill`, as `lico-procs` has its own: one `kill_group` in `lico-procs` could serve both.
- The two equivalent mutants above are a second check each; either could be removed in a later change that is allowed to change nothing but code size.
- The positive path of the key of the tool (`bot_server`) is tried in the host with `tools::reset` on the process-wide table; the Python test `test_agy_bot_tool.py` holds it against the real program.

## Not done

- Publication: P06e, P06f and P06g are local; the drift check, the scans and the acceptance run come with the next publication.
- P06h `browser`, P07, P08.
