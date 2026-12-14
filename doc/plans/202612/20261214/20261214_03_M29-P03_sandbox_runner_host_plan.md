# M29-P03 - Sandbox Runner Component, Socket-Only Ops, and CLI

- Status: done (2026-12-14)
- Parent milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Target version: `0.9.75` (`lico-sandbox-runner 0.0.1`, `lico-core 0.0.4`)

## Scope

1. Add public MIT component `components/sandbox-runner` (`lico-sandbox-runner 0.0.1`) implementing `SBX-01..04`:
   - `config`: owner-only `<state_dir>/sandboxes.json` (`O_NOFOLLOW`, regular file, `uid == euid`, mode `& 0o077 == 0`, executable checks) with fail-closed error codes (`config_insecure`, `config_invalid`, `runner_invalid`).
   - `parse`: output parsers for generic positional `list` and `inspect` commands.
   - `exec`: generic CLI subcommand dispatch (`list`, `new`, `push`, `run`, `inspect`, `pull`, `clean`, POSIX-quoted `tui`/`shell` command builder), cleared env allow-list, bounded stdout/stderr caps (`128 KiB` / `64 KiB`), `setsid` + `PR_SET_PDEATHSIG` + process-group `SIGKILL` on timeout/stop (`stop_all`), and concurrent `run` cap (`<= 4`).
2. Bump `components/core` to `0.0.4` adding the 9 `sandbox.*` operation names to `core::OPS`.
3. Add `sandbox_ops` (plug-in via `lico_driver::register_ops`, socket-only in `admin::SOCKET_ONLY_OPS`, path boundary checks outside `<state_dir>`) and `sandbox_cli` (`lico sandbox ...`) without expanding the 15-module host cycle.
4. Update `spec/host-gui.md`, `tests/test_control_parity.py`, `tests/testmap.toml`, add `tests/test_sandbox_cli.py`, and bump `lico` to `0.9.75`.

## Verification

- `cargo xtask test lico-sandbox-runner --record`
- `cargo xtask test lico-core --record`
- `cargo xtask check && cargo xtask verify && cargo xtask graph` (`15` modules / `7` two-way pairs)
- `cargo test -p lico-xtask --offline`
- `cargo test -p lico-host --lib --offline -- sandbox`
- Release build + `tests/test_sandbox_cli.py`, `tests/test_control_parity.py`, `tests/test_single_executable.py`, `tests/test_selection.py`, `tests/test_size_ratchet.py`, `tests/test_version_rules.py`, `tests/test_no_hidden_characters.py`
