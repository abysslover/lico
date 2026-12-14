# M29-P06 Report: Interactive SSH Remote Terminals and Local LLM Chat-Only Grounding

- Status: done (holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_02_M29-P06_ssh_terminal_and_local_llm_grounding_plan.md](../../../plans/202612/20261215/20261215_02_M29-P06_ssh_terminal_and_local_llm_grounding_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P06-ssh-terminal-and-local-llm-grounding`
- Program version: `0.9.79`

## What was done

1. **Interactive SSH remote terminal spawning (`lico-ssh 0.0.2`, `lico-terminal 0.0.2`, `hostd`):**
   - `components/ssh/src/ssh.rs`: added `ssh_terminal_command(shared, host, remote_cwd)` which validates `host` via `valid_ssh_host` and any explicit non-`~` `remote_cwd` via absolute `valid_path_shape`, builds `ssh -t` (`ControlMaster=no`, `ControlPath=none`, `ServerAliveInterval=30`, `ServerAliveCountMax=3`, `-- <host>`), and appends shell-quoted `cd -- <dir> || true; exec "${SHELL:-/bin/sh}" -l` when a target directory is given.
   - `components/terminal/src/{lib.rs,ops.rs,tab.rs}`: added `SshOpen` and `Host::with_ssh`, extended `terminal.open` validation with `ssh_host` (enforcing mutual exclusion with `--shell`), spawned SSH PTYs via the injected `ssh_open` hook, and preserved `ssh_host` in `Tab::row()` and `terminal.open` replies.
   - `src/host/hostd/src/{terminal.rs,terminal_cli.rs,cli.rs}`: wired `ssh::ssh_terminal_command` into `terminal::Port`, added `--ssh-host HOST` to `lico terminal open`, and updated `USAGE`.
2. **GUI remote SSH terminal launch and directory menu (`lico-gui`):**
   - `src/host/gui/src/gui/terminal/{view.rs,screen.rs}`: added `terminal_open_ssh` and `terminal_start_target` so toolbar `Open terminal` opens an interactive SSH PTY in a listed remote sidebar directory or a selected non-local SSH session's directory (never redirecting a local sidebar terminal via a chat-only SSH `local` session), and formatted headers/captions via `ssh_place` and `ssh_caption_place`.
   - `src/host/gui/src/gui/dirmenu.rs`: enabled `Open terminal` on listed SSH directories while keeping file operations disabled (`this machine only`).
   - `src/host/gui/src/gui/pathbar.rs`: showed `ssh:<host>:<dir>` in `path_bar` for active SSH terminal tabs.
3. **Local LLM chat-only grounding and `path_bar` clarity (`lico-local 0.0.3`, `hostd`, `lico-gui`):**
   - `components/local/src/model.rs`: updated `SYSTEM_PROMPT` to explicitly declare that Local LLM sessions are chat-only for coordination with no attached working directory (`cwd`), no filesystem access, and no shell tools, and to forbid guessing, inventing, or claiming any directory path, hostname, or file existence.
   - `src/host/hostd/src/folders.rs` & `src/host/gui/src/gui/{row.rs,pathbar.rs}`: exposed `local_endpoint` on session status rows and displayed `local://[ssh:<host>/]<endpoint> (chat only, no folder)` in `path_bar` for active `local` sessions.
   - `src/host/gui/src/gui/{newsession_local.rs,newsession_wizard.rs,newsession_tests.rs}`: aligned Local LLM footer copy (`"A local session is chat-only with no attached folder, file access, or shell (it talks to the chosen host's model server only)."`).
   - `tests/test_login_window.py`: updated the stale 5-tile wizard assertion (`Terminal` tile removed in `M29-P05` `OD-226 B`) to match the 4-tile wizard (`[False, True, True]`).

## Verification

- `cargo check --workspace --all-targets --offline`: passed (`0` warnings, `5.03 s`).
- `cargo test -p lico-gui --lib --offline`: `951` passed, `0` failed, `0` ignored (`21.38 s` test run; `12.69 s` compile; `34 s` total).
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: passed (exit `0`).
- `cargo xtask graph`: `147` modules, `80` nodes, `205` production edges, `112` test-only edges, `932` use sites, `cycles: 0 (the biggest has 0 modules)`, `two-way pairs in them: 0`.
- Component receipts (`RECEIPT.json`):
  - `lico-local 0.0.3`: `20` passed, `0` failed (`compile_s: 3.6`, `wall_s: 0.7`, `peak_mib: 8.0`).
  - `lico-ssh 0.0.2`: `29` passed, `0` failed (`compile_s: 3.9`, `wall_s: 2.51`, `peak_mib: 16.5`).
  - `lico-terminal 0.0.2`: `46` passed, `0` failed (`compile_s: 1.7`, `wall_s: 7.53`, `peak_mib: 9.2`).
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts`:
  - Full changed run (including `cargo test -p lico-host -p lico-gui ...` in `33.7 s` and `cargo xtask verify` in `2.6 s`): `833` passed in `191` files + `3` skipped (receipt) in `260.8 s`, runtime peak `940.6 MiB` (4 workers), build `41.8 s` (`+ 22.9 s` test build, peak `2076.1 MiB`), with `1` pre-existing stale-tile failure in `tests/test_login_window.py` (`OD-226 B` 4-tile wizard).
  - Re-run after fixing `tests/test_login_window.py`: `26` passed in `10` files, `187` skipped (receipt), `8.4 s`, runtime peak `620.2 MiB` (4 workers), build skipped (`42.8 MiB` peak).
- Every edited Rust and Python file remains `<= 800` lines (`src/host/gui/src/gui/terminal/view.rs` `791` lines, `components/ssh/src/ssh.rs` `777` lines, `components/terminal/src/tests.rs` `759` lines).
