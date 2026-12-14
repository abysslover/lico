# M29 Report - Remote Local LLM Over SSH Tunnel And MIT Sandbox Runner (`lico 0.9.76`)

- Date: 2026-12-14
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Base commit: `3b4ade1` (`lico 0.9.72`)
- Target release: `lico 0.9.76` (local branches `phase/M29-P01` through `phase/M29-P04`; push, PR, and merge held for owner G3/G4)

## 1. Summary

M29 delivered two tracks approved under owner decisions A1/A2/A3 on 2026-12-14 without violating Lico's loopback-only Local LLM HTTP invariant, remote no-install boundary, or public MIT repository hygiene:

1. **Track 1 — Remote Local LLM over per-session SSH loopback tunnels (`M29-P01` `398281d`, `M29-P02` `708961e`):**
   - Users can discover and start `local` sessions targeting OpenAI-compatible or Ollama servers on configured SSH hosts via host-managed `ssh -N -L 127.0.0.1:<local>:127.0.0.1:<remote>` loopback tunnels (`local/tunnel.rs`).
   - `lico-llm-http` stays strictly bound/connected to loopback addresses (`LLM-04`), while local OS keyring lookups are suppressed for tunneled endpoints so remote servers stay keyless-only (`LLM-05`).
   - Dual-API discovery (`llm.discover`) prioritizes `openai` when both `/v1/models` and `/api/tags` answer `200` unless the owning process is `ollama`; OpenAI endpoints probe `GET /v1/models` once at start for context window and tool support (`lico-llm-wire 0.1.1`).
   - `+ New session -> Local LLM` adds a Host picker (`This machine` plus configured SSH hosts), maps wildcard binds (`0.0.0.0`, `::`) to loopback with deduplication, and launches tunneled sessions asynchronously (`tests/test_local_ssh_window.py`).

2. **Track 2 — MIT generic Sandbox Runner (`M29-P03` `5c442f1`, `M29-P04` `0.9.76`):**
   - Added standalone MIT component `components/sandbox-runner` (`lico-sandbox-runner 0.0.1`) reading owner-only `<state_dir>/sandboxes.json` (`O_NOFOLLOW`, regular file, mode `0600`, validated non-symlink executable runners).
   - Bumped `lico-core` to `0.0.4` adding the 9 `sandbox.*` operations to `core::OPS`, enforced socket-only dispatch (`admin::SOCKET_ONLY_OPS` refuses `sandbox.*` over HTTP `POST /v1`), restricted `put`/`pull` transfer paths to absolute paths outside Lico state storage (`path_forbidden`), bounded subprocess stdout/stderr (`128 KiB` / `64 KiB`), timeouts with process-group cleanup, and `<= 4` concurrent `sandbox.run` jobs.
   - Added `lico sandbox ...` CLI subcommands (`tests/test_sandbox_cli.py`) and the administrator GUI modal (`More -> Tools -> Sandbox Runner...`, `sandbox_rows.rs`, `sandbox_ui.rs`) with explicit `SBX-05` transfer/clean confirmation and Terminal tab TUI launch via `TermJob::OpenAndRun` (`tests/test_sandbox_window.py`).

## 2. Architecture & Component Versions

| Item | Old | New | Notes |
|---|---|---|---|
| Program (`lico`, `lico-host`, `lico-gui`) | `0.9.72` | `0.9.76` | P01 `0.9.73`, P02 `0.9.74`, P03 `0.9.75`, P04 `0.9.76` |
| `lico-driver` | `0.0.1` | `0.0.2` | Optional `ssh_host` on `Target` |
| `lico-llm-wire` | `0.1.0` | `0.1.1` | OpenAI `/v1/models` context-window and tool probe |
| `lico-local` | `0.0.1` | `0.0.2` | `connect_addr` tunnel target and remote turn summary |
| `lico-core` | `0.0.3` | `0.0.4` | Added 9 `sandbox.*` ops to `core::OPS` |
| `lico-sandbox-runner` | — | `0.0.1` | Generic MIT sandbox runner CLI wrapper & output parsers |

## 3. Structural & Quality Invariants

- **Host module dependency graph:** `BIGGEST_CYCLE = 15`, `TWO_WAY_PAIRS = 7` preserved (`cargo xtask graph`).
- **800-line file ratchet:** `sandbox_rows.rs` (`<= 500` lines), `sandbox_ui.rs` (`<= 750` lines), `mod.rs` (`795`), `panel.rs` (`776`), `terminal/view.rs` (`752`), all `<= 800` lines (`tests/test_size_ratchet.py`).
- **Security & privacy invariants:** `LLM-04`, `LLM-05`, `LLM-08` unchanged; `SBX-01..05` enforced (owner-only config, socket-only IPC, outside-state-dir transfer paths, explicit GUI confirmation before push/pull/clean); zero host-specific private identifiers or formatting violations in tracked diffs.

## 4. Verification Scope

- Workspace build and GUI unit suite (`cargo check --workspace --offline`, `cargo test -p lico-gui --offline`, zero compiler warnings).
- Component checks, receipt verification, graph invariants, xtask self-tests, and system acceptance suite (`cargo xtask check`, `cargo xtask verify`, `cargo xtask graph`, `cargo test -p lico-xtask --offline`, `cargo xtask system`).
- Scoped Python suites (`tests/test_sandbox_window.py`, `tests/test_sandbox_cli.py`, `tests/test_local_ssh_window.py`, `tests/test_menu_tree.py`, `tests/test_control_parity.py`, `tests/test_single_executable.py`, `tests/test_selection.py`, `tests/test_size_ratchet.py`, `tests/test_version_rules.py`, `tests/test_no_hidden_characters.py`) and `python3 -m lico_measure.suite run --changed --receipts`.
- Clean release build of `lico 0.9.76` verified with isolated live smoke checks against configured owner hardware and sandbox runner tooling before holding at owner G3/G4.
