# M29-P01 Plan: Remote Local LLM Host Support Over SSH Loopback Tunnel

- Status: in_progress
- Version: 1.0.0
- Branch: `phase/M29-P01-remote-local-llm-host` (from `main` `3b4ade1`, `lico 0.9.72`)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Version of the program: `0.9.73` (`+1` patch)

## Goal

Enable `local` sessions to connect to Local LLM servers on configured SSH hosts via a host-managed per-session SSH loopback tunnel (`ssh -N -L`), prefer the `openai` API on dual-API servers whose process is not `ollama`, and read OpenAI `/v1/models` context-window / tool-capability metadata automatically.

## Steps

1. Bump `lico-driver` `0.0.1 -> 0.0.2`: add `pub ssh_host: Option<String>` to `Target`, update `SPEC.md` and workspace callers, record receipt.
2. Bump `lico-llm-wire` `0.1.0 -> 0.1.1`: add `read_openai_models(body, model) -> Show`, add unit/contract tests, update `SPEC.md`, record receipt.
3. Bump `lico-local` `0.0.1 -> 0.0.2`: probe OpenAI `/v1/models` in `HostModel::prepare()`, suppress keyring lookups and adjust endpoint formatting when `target.ssh_host.is_some()`, add contract tests, update `SPEC.md`, record receipts for `lico-local` and affected dependents.
4. Prefer `openai` over `ollama` on dual-API servers in `hostd/src/llm/mod.rs` and `remote_script.rs` when `process != Some("ollama")`, with unit tests.
5. Add `ssh::ssh_tunnel_command` and `local/tunnel.rs` (`Tunnel` with ephemeral local port, process-group cleanup, retry, and `TunneledLink` in `local/mod.rs`), tested against a mock `ssh` TCP forwarder + `lico-llm-fake`.
6. Wire `ssh_host` across `ipc.rs`, `new_session.rs`, `folders.rs`, `settings_record.rs`, `cli.rs`, and `src/lico_protocol/v1.py`, bump `lico` `0.9.72 -> 0.9.73`, and verify `xtask check`, `xtask verify`, `xtask graph`, and tests.
