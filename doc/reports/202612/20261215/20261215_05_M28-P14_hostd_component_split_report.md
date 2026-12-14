# M28-P14 Report: Hostd Component Split (`lico-host` into 4 Focused Components)

- Status: done (holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_05_M28-P14_hostd_component_split_plan.md](../../../plans/202612/20261215/20261215_05_M28-P14_hostd_component_split_plan.md) (1.0.0)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P14-hostd-component-split` (base `7c7e5dd`, Wave 3A `b3eb696`, snapshot `backup/final-speedup-0-9-82`)
- Program version: `0.9.82`

## What was done

1. **Wave 3A (`b3eb696`): Extracted `lico-chats`, `lico-screen-tools`, and `lico-cli` (`0.0.1` each):**
   - `components/chats/` (`23` `.rs` files, `4,254` `.rs` LOC): moved `claude_home.rs`, `native.rs`, `native_entries.rs`, `native_entries_tests.rs`, `readback.rs`, `records/{mod,check,tests}.rs`, and `chats/{mod,agy,agy_history,follow,index,kin,kin_tests,latest,live,others,seed,turns}.rs` behind `AccountsPort` (`components/chats/src/port.rs`), implemented in `src/host/hostd/src/chats_port.rs`.
   - `components/screen-tools/` (`17` `.rs` files, `3,173` `.rs` LOC): moved `pasted.rs`, `testgate.rs`, `helper/{mod,tests}.rs`, `vdisplay.rs`, `computer/{mod,real,xact}.rs`, `screentools/{mod,work,tests}.rs`, `clipwrite/{mod,tests}.rs`, and `xjob.rs` behind `ScreenToolsHost`, implemented in `src/host/hostd/src/{screen_tools_host.rs,screen_tools_host_tests.rs}`.
   - `components/cli/` (`16` `.rs` files, `2,394` `.rs` LOC): moved `cli.rs`, `board_cli.rs`, `choices_cli.rs`, `continue_cli.rs`, `decision_cli.rs`, `find_cli.rs`, `login_cli.rs`, `real_screen_cli.rs`, `sandbox_cli.rs`, `settings_cli.rs`, `terminal_cli.rs`, `archive_cli.rs`, and `mcp_stdio/{mod,tests}.rs` behind `BrowserCliPort` and `DisplayCliPort`, wired in `src/host/hostd/src/cli.rs`.
   - Reconciled `tools/xtask/tests/tools.rs`, `src/host/hostd/src/host.rs` (`wanted_http_port` + unit test), `src/lico_measure/receipts.py` (`*_tests`/`test_shared` excluded from `domain_only_mods`), `tests/testmap.toml`, and `tests/test_selection.py`.
2. **Wave 3B: Extracted `lico-calls` (`0.0.1`):**
   - `components/calls/` (`21` `.rs` files, `6,135` `.rs` LOC): moved `transfer_words.rs`, `peer_reply.rs`, `mention.rs`, `mention_route.rs`, `pending.rs`, `input.rs`, `transfer/{mod,tests,conversation_tests}.rs`, `continuation/{mod,tests}.rs`, `call_room/{mod,ops}.rs`, `calls/{mod,tests}.rs`, and `history/{mod,tests}.rs` behind `CallsHost` (`components/calls/src/port.rs`), implemented in `src/host/hostd/src/calls_host.rs` with shared test builders in `components/calls/src/test_support.rs` and `src/host/hostd/src/test_shared.rs`.
   - Updated `tools/xtask/tests/tools.rs` (`the_kernel_of_the_host` allowlist + `call_room` path check).
3. **Version Bump (`0.9.81 -> 0.9.82`), Selection Map, and Tightened Ratchets:**
   - Bumped `src/host/{hostd,gui,lico}/Cargo.toml`, `Cargo.lock`, `tests/test_control_parity.py`, and `tests/test_single_executable.py` to `0.9.82`.
   - Updated `tests/testmap.toml` (mapped `calls_host = ["calls"]`; removed 11 moved `hostd` module keys) and `tests/test_selection.py` (`expected` crates, `lico-core`/`lico-text` dependents, and tightened downward fan-out ratchets: `components/ssh/src/ssh.rs` `75 -> 60`, `components/core/src/session.rs` `180 -> 170`).

## Destructive RED Checkpoints (observed prior to re-wiring)

- **Wave 3A (`lico-chats`):** deleting the 20 chat/record/native files from `src/host/hostd/src/` produced 6 `E0583` errors (`readback`, `native`, `native_entries`, `chats`, `claude_home`, `records` missing) in `cargo check -p lico-host --offline`, while standalone `cargo test -p lico-chats --offline` passed `66` unit + `2` contract = `68` tests.
- **Wave 3A (`lico-screen-tools`):** deleting the 14 screen-tools files produced `33` errors (`E0432`/`E0433` across `cli.rs`, `host.rs`, `input.rs`, `ipc.rs`, `lifecycle.rs`, `parts.rs`, `tools.rs`) in `cargo check -p lico-host --offline`, while standalone `cargo test -p lico-screen-tools --offline` passed `46` unit + `3` contract = `49` tests (`3.02 s`).
- **Wave 3A (`lico-cli`):** deleting the 14 CLI files produced `13` `E0583` errors (`board_cli`, `find_cli`, `decision_cli`, `choices_cli`, `cli`, `continue_cli`, `settings_cli`, `archive_cli`, `login_cli`, `mcp_stdio`, `real_screen_cli`, `sandbox_cli`, `terminal_cli`) in `cargo check -p lico-host -p lico --offline`, while standalone `cargo test -p lico-cli --offline` passed `34` unit + `2` contract = `36` tests (`0.10 s`).
- **Wave 3B (`lico-calls`):** moving the 17 calls/transfer/mention/pending/history/continuation files out of `src/host/hostd/src/` produced `68` errors (`E0432`/`E0433` on `calls`, `call_room`, `continuation`, `history`, `input`, `mention`, `mention_route`, `peer_reply`, `pending`, `transfer`, `transfer_words`) in `cargo check -p lico-host --offline`, while standalone `cargo test -p lico-calls --offline` passed `129` unit + `3` contract = `132` tests.

## Component Receipts (`cargo xtask test <crate> --record`)

| Component | Tests (unit + contract) | `wall_s` | `peak_mib` | `compile_s` | Receipt hash prefix |
|---|---|---|---|---|---|
| `lico-chats` | `68` (`66 + 2`) | `0.96 s` | `82.1 MiB` | `0.1 s` | `00bd87ce744795ba` |
| `lico-screen-tools` | `49` (`46 + 3`) | `3.01 s` | `8.8 MiB` | `0.1 s` | `d15487089de5bc20` |
| `lico-cli` | `36` (`34 + 2`) | `0.10 s` | `3.9 MiB` | `0.1 s` | `29a0c96344197cf1` |
| `lico-calls` | `132` (`129 + 3`) | `0.30 s` | `16.1 MiB` | `5.2 s` | `a09d5e3bbf52f7fd` |

## End-to-End Speedup Table (`Wave 0 -> Wave 1 -> Wave 2 -> Wave 3`)

| Metric | Wave 0 (`0.9.79`) | Wave 1 (`0.9.80`) | Wave 2 (`0.9.81`) | Wave 3 (`0.9.82`) | Net Change |
|---|---|---|---|---|---|
| `src/host/gui` `.rs` LOC | `52,111` | `52,111` | `42,406` (`127` files) | `42,406` (`127` files) | `-9,705` (`-18.6%`) |
| `src/host/hostd` `.rs` LOC | `36,979` (`149` files at `0.9.80`) | `36,979` (`149` files) | `36,979` (`149` files) | `22,486` (`89` files) | `-14,493` (`-39.2%`) |
| `components/` crates / `.rs` LOC | `43` / `78,548` (`0.9.80`) | `43` / `78,548` | `48` / `89,247` | `52` / `105,203` (`496` files) | `+9` crates / `+26,655` LOC |
| `xtask graph` modules / nodes / prod edges | `147 / 80 / 205` (`0.9.80`) | `147 / 80 / 205` | `147 / 80 / 205` | `87 / 47 / 100` (`0` cycles, `0` pairs) | `-40.8%` mods / `-51.2%` edges |
| `lico-gui --lib` unit tests | `951` (`21.38 s`) | `951` (`21.38 s`) | `707` (`18.83 s`) | `707` (`18.17 s`) | `-244` tests (`-15.0%` wall) |
| `lico-host --lib` unit tests | `666` (`27.83 s` at `0.9.77`) | - | - | `394` (`18.42 s`, `12` ignored) | `-272` tests (`-33.8%` wall vs `0.9.77`) |
| 1-comment `--profile gate` + `rust-lld` (`pathbar.rs`, jobs=4) | `24.37 s` (`--release`, `ld`) | `1.96 s` | `1.63 s` | `1.76 s` | `13.8x` faster vs `--release` |
| 1-comment `--profile gate` + `rust-lld` (`folders.rs`, jobs=4) | - | - | - | `2.17 s` | - |
| 1-comment `gui --lib --no-run` (`pathbar.rs`, `rust-lld`, jobs=4) | `3.84 s` (`ld`, jobs=2) | `3.05 s` | `2.48 s` | `2.81 s` | `-26.8%` vs baseline `ld` |
| 1-comment `host --lib --no-run` (`folders.rs`, `rust-lld`, jobs=4) | - | - | - | `1.63 s` | - |
| `target/release/lico` binary size | `16,525,896` B (`0.9.77`) | `16,542,696` B | `16,573,128` B | `16,776,672` B | `+1.52%` vs `0.9.77` |

### Domain Fan-out Across Waves (`testmap.select` out of `209` Python test files)

| Target file | Wave 0 (`0.9.79`) | Wave 1 (`0.9.80`) | Wave 3 (`0.9.82`) | Cargo filters (`0.9.82`) | Ratchet cap |
|---|---|---|---|---|---|
| `components/ssh/src/ssh.rs` | `192` | `75` | `60` | `12` | `<= 60` |
| `src/host/hostd/src/folders.rs` | `139` | `123` | `123` | `47` | `<= 123` |
| `src/host/gui/src/gui/pathbar.rs` | `67` | `11` | `11` | `1` | `<= 15` |
| `src/host/gui/src/gui/toolbar.rs` | `112` | `56` | `56` | `17` | `<= 56` |
| `components/local/src/model.rs` | `13` | `13` | `13` | `1` | `<= 15` |
| `components/terminal/src/ops.rs` | `6` | `8` | `8` | `2` | `<= 10` |
| `src/host/gui/src/gui/sandbox_ui.rs` | `6` | `6` | `6` | `1` | `<= 10` |
| `components/core/src/session.rs` | `192` | `180` | `170` | `57` | `<= 170` |

## Combined Integration Verification (`0.9.82`)

- `cargo check --workspace --all-targets --offline`: passed (`0` warnings, `9.40 s`).
- `cargo test -p lico-xtask --offline`: `29 passed; 0 failed; 0 ignored` (`3.71 s`).
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs`.
- `cargo xtask stale`: `0` stale components.
- `cargo xtask graph`: `87 modules, 47 nodes, 100 production edges, 73 test-only edges, 447 use sites; cycles: 0 (the biggest has 0 modules), two-way pairs in them: 0; layers (modules per layer): {0: 24, 1: 6, 2: 2, 3: 3, 4: 2, 5: 2, 6: 6, 7: 2}`.
- `LICO_BIN=target/release/lico cargo test -p lico-host -p lico-gui --lib --offline`: `lico-gui` `707 passed; 0 failed; 0 ignored` (`18.17 s`), `lico-host` `394 passed; 0 failed; 12 ignored` (`18.42 s`), `0` warnings.
- `private/venv/bin/pytest tests/test_selection.py -q`: `52 passed in 29.36s`.
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: `886 tests in 193 files on 4 worker(s): 886 passed; 1 skipped (receipt); 268.3 s; peak 847.6 MiB` (`build (release): 29.4 s (+ 13.4 s test build), its peak 1408.1 MiB`).
- `private/venv/bin/pytest tests/test_size_ratchet.py tests/test_single_executable.py -q`: `5 passed, 1 deselected in 1.62s`.
- `cargo build --release --locked --offline -p lico -p lico-host --bins`: `target/release/lico` (`16,776,672` bytes, `35.80 s` build wall time, clean `lico 0.9.82` verified post-commit).
- Every edited/created file is `<= 800` lines, `0` `U+00B7`, `0` private strings.
