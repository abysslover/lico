# M29-P06 Plan: Interactive SSH Remote Terminals and Local LLM Grounding

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P06-ssh-terminal-and-local-llm-grounding`
- Base: `phase/M29-P05-local-llm-host-picker-ux` (`167c09e`, `lico 0.9.78`)
- Target release: `0.9.79`

## Problem

1. When the left sidebar points at a configured SSH host, clicking the `Open terminal` toolbar button (`new_terminal`) or right-clicking a remote directory in `dirmenu` opens a local terminal or disables `Open terminal` as `"this machine only"` instead of launching an interactive SSH PTY session in that remote directory. Likewise, `lico terminal open` lacks `--ssh-host HOST`.
2. A Local LLM session's system prompt (`lico-local`) does not explicitly state that the session is chat-only with no attached working directory, filesystem access, or shell tools, so models asked about their current working directory can guess or invent a path. In the GUI, selecting an active `local` session leaves the bottom `path_bar` reflecting the sidebar folder instead of `local://... (chat only, no folder)`, and the New Session footer copy can be clearer.

## Deliverables

1. **Interactive SSH remote terminals (`lico-ssh 0.0.2`, `lico-terminal 0.0.2`, `hostd`, `lico-gui`):**
   - `components/ssh/src/ssh.rs`: add `ssh_terminal_command(shared, host, remote_cwd)` validating `host` and absolute `remote_cwd` shape and building `ssh -t` with `ControlMaster=no`, `ControlPath=none`, `ServerAliveInterval=30`, `ServerAliveCountMax=3`, and shell-quoted `cd -- <dir> || true; exec "${SHELL:-/bin/sh}" -l`.
   - `components/terminal`: add `SshOpen` hook on `Host`, `ssh_host` field validation (`--ssh-host` mutually exclusive with `--shell`) in `ops.rs`, and `ssh_host` metadata on `Tab::row()` in `tab.rs`.
   - `src/host/hostd/src/{terminal.rs,terminal_cli.rs,cli.rs}`: wire `ssh_terminal_command` into `terminal::Port`, add `--ssh-host HOST` to `lico terminal open`, and document it in `USAGE`.
   - `src/host/gui/src/gui/`: add `terminal_open_ssh` and `terminal_start_target` in `terminal/view.rs`, remote `ssh:<host>:<cwd>` formatting (`ssh_place`, `ssh_caption_place`) in `terminal/screen.rs`, enable `Open terminal` on listed SSH directories in `dirmenu.rs`, and show `ssh:<host>:<dir>` in `pathbar.rs`.
2. **Local LLM grounding and no-folder clarity (`lico-local 0.0.3`, `hostd`, `lico-gui`):**
   - `components/local/src/model.rs`: update `SYSTEM_PROMPT` to explicitly declare chat-only coordination with no attached working directory (`cwd`), no filesystem access, and no shell tools, and forbid guessing/inventing paths, hostnames, or file existence.
   - `src/host/hostd/src/folders.rs` & `src/host/gui/src/gui/{row.rs,pathbar.rs}`: expose `local_endpoint` on session rows and display `local://[ssh:<host>/]<endpoint> (chat only, no folder)` in `path_bar` for active `local` sessions.
   - `src/host/gui/src/gui/{newsession_local.rs,newsession_wizard.rs,newsession_tests.rs}`: align Local LLM footer copy (`"A local session is chat-only with no attached folder, file access, or shell (it talks to the chosen host's model server only)."`).
3. **Verification and release `0.9.79`:**
   - Bump `lico`, `lico-host`, `lico-gui` to `0.9.79` (`tests/test_control_parity.py`, `tests/test_single_executable.py`).
   - Add unit, contract, CLI (`tests/test_terminal_cli.py`), and real-window (`tests/test_local_ssh_window.py`) tests; run `cargo test -p lico-gui --lib --offline`, `cargo xtask {check,verify,stale,graph}`, and `lico_measure.suite run --changed --receipts`.
   - Build clean `0.9.79` release binary, install to `~/bin/lico`, and verify live SSH terminal + SSH Local LLM grounding smoke checks on an isolated socket.
