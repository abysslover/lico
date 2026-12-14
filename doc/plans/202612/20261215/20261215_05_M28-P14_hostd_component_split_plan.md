# M28-P14 Plan: Hostd Component Split (`lico-host` into 4 Focused Components)

- Status: active
- Version: 1.0.0
- Branch: `phase/M28-P14-hostd-component-split`
- Base: `phase/M28-P13-gui-component-split` (`7c7e5dd`, `lico 0.9.81`, snapshot `backup/pre-hostd-split-0-9-81`)
- Target release: `0.9.82`

## Problem

After M28-P13 split `src/host/gui` into 5 components (`52,111 -> 42,406` LOC), `src/host/hostd` still held `36,979` `.rs` LOC across `149` files (including chats/records/readback, CLI subcommands/`mcp-stdio`, screen/computer/xjob tools, and calls/transfer/mention/pending/history/continuation) in one crate, causing edits in one domain to recompile and re-test the entire host library and pulling `lico-core` / `lico-text` / `lico-ssh` consumers into wide fan-out.

## Deliverables

1. **Wave 3A (`b3eb696`): Extract `lico-chats`, `lico-screen-tools`, and `lico-cli` (`0.0.1` each):**
   - `components/chats` (`lico-chats 0.0.1`): extract `claude_home.rs`, `native.rs`, `native_entries.rs`, `native_entries_tests.rs`, `readback.rs`, `records/{mod,check,tests}.rs`, and `chats/{mod,agy,agy_history,follow,index,kin,kin_tests,latest,live,others,seed,turns}.rs` behind `AccountsPort` (`components/chats/src/port.rs`), wired in `src/host/hostd/src/chats_port.rs` (`ZERO` dep on `lico-host`, `ZERO` edits to `components/core`).
   - `components/screen-tools` (`lico-screen-tools 0.0.1`): extract `pasted.rs`, `testgate.rs`, `helper/{mod,tests}.rs`, `vdisplay.rs`, `computer/{mod,real,xact}.rs`, `screentools/{mod,work,tests}.rs`, `clipwrite/{mod,tests}.rs`, and `xjob.rs` behind `ScreenToolsHost` (`components/screen-tools/src/lib.rs`), wired in `src/host/hostd/src/{screen_tools_host.rs,screen_tools_host_tests.rs}`.
   - `components/cli` (`lico-cli 0.0.1`): extract `cli.rs`, `board_cli.rs`, `choices_cli.rs`, `continue_cli.rs`, `decision_cli.rs`, `find_cli.rs`, `login_cli.rs`, `real_screen_cli.rs`, `sandbox_cli.rs`, `settings_cli.rs`, `terminal_cli.rs`, `archive_cli.rs`, and `mcp_stdio/{mod,tests}.rs` behind `BrowserCliPort` and `DisplayCliPort`, wired by a thin `src/host/hostd/src/cli.rs` wrapper.
   - Reconcile `Cargo.toml`, `src/host/hostd/{Cargo.toml,src/lib.rs,src/host.rs}`, `tools/xtask/tests/tools.rs`, `src/lico_measure/receipts.py`, `tests/testmap.toml`, and `tests/test_selection.py` while keeping `cycles: 0, two-way pairs: 0`.
2. **Wave 3B: Extract `lico-calls` (`0.0.1`):**
   - `components/calls` (`lico-calls 0.0.1`): extract `transfer_words.rs`, `peer_reply.rs`, `mention.rs`, `mention_route.rs`, `pending.rs`, `input.rs`, `transfer/{mod,tests,conversation_tests}.rs`, `continuation/{mod,tests}.rs`, `call_room/{mod,ops}.rs`, `calls/{mod,tests}.rs`, and `history/{mod,tests}.rs` behind `CallsHost` (`components/calls/src/port.rs`), wired in `src/host/hostd/src/calls_host.rs` with centralized `test_support` / `test_shared` helpers (`ZERO` dep on `lico-host`, `ZERO` edits to `components/core`).
   - Update `tools/xtask/tests/tools.rs` (`the_kernel_of_the_host` allowlist + `call_room` path check).
3. **Integration, Version Bump (`0.9.82`), Tightened Ratchets, and Final Benchmarks:**
   - Bump `0.9.81 -> 0.9.82` (`src/host/{hostd,gui,lico}/Cargo.toml`, `Cargo.lock`, `tests/test_control_parity.py`, `tests/test_single_executable.py`).
   - Update `tests/testmap.toml` (map `calls_host`, drop 11 moved `hostd` module keys) and `tests/test_selection.py` (`expected` list, `lico-core`/`lico-text` dependents, tighten downward ratchets for `ssh.rs` `75 -> 60` and `core/session.rs` `180 -> 170`).
   - Record all component receipts (`lico-chats`, `lico-screen-tools`, `lico-cli`, `lico-calls`), verify `xtask` (`0` stale, `0` cycles, `0` pairs), run `lico-host` + `lico-gui` `--lib` tests, run `lico_measure.suite run --changed --receipts`, build clean `--release` binary (`~/bin/lico --version` == `0.9.82`, no `-dirty`), verify `test_size_ratchet.py` + `test_single_executable.py`, measure final Wave 0 -> Wave 1 -> Wave 2 -> Wave 3 benchmarks, commit locally through all hooks, and tag `backup/final-speedup-0-9-82`.
