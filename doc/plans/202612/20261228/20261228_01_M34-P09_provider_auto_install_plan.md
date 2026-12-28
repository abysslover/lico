# M34-P09 Plan — On-Demand Provider CLI Auto-Installer (Claude Code, Codex CLI, Antigravity CLI)

- Status: in progress
- Version: 1.0.0
- Branch: `phase/M34-P09-install-backend` (stacked on `phase/M34-P08-win11-real-fix-landed`)
- Scope: Backend (`lico-host`, `lico-os`, `lico-gui-terminal`, `lico-core`, `lico-cli`, `lico_protocol`) and GUI (`lico-gui`, `lico-gui-primitives`)

## Goal

When the person tries to add an account or start a new session for a provider (`claude`, `codex`, or `agy`) that is not yet installed on this machine, Lico offers an explicit on-demand install flow using only the provider's official user-space HTTPS installer. Lico never installs anything at startup, never reinstalls or upgrades an already-installed provider, never requires administrator/sudo privileges, and immediately detects the newly installed binary without restarting Lico.

## Official Sources and Verified User-Space Paths

Inspected from the live official installer scripts:

| Provider | Linux / Unix URL & Shell | Windows URL & Shell | Verified Default User Bin Directory | Non-Interactive & Integrity |
|---|---|---|---|---|
| `claude` | `https://claude.ai/install.sh` (`bash`) | `https://claude.ai/install.ps1` (`powershell.exe -NoProfile -ExecutionPolicy Bypass -File`) | Linux: `~/.local/bin` / Windows: `%USERPROFILE%\.local\bin` | Non-interactive by default; refuses `sudo`; built-in SHA-256 manifest verification |
| `codex` | `https://chatgpt.com/codex/install.sh` (`sh`) | `https://chatgpt.com/codex/install.ps1` (`powershell.exe -NoProfile -ExecutionPolicy Bypass -File`) | Linux: `~/.local/bin` / Windows: `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin` | `CODEX_NON_INTERACTIVE=1` skips prompts; built-in SHA-256 verification; signed `.ps1` |
| `agy` | `https://antigravity.google/cli/install.sh` (`bash`) | `https://antigravity.google/cli/install.ps1` (`powershell.exe -NoProfile -ExecutionPolicy Bypass -File`) | Linux: `~/.local/bin` / Windows: `%LOCALAPPDATA%\agy\bin` | Non-interactive by default; built-in SHA-512 manifest verification |

## Architecture and Security Rules

1. **Zero new external crates**: downloads use system `curl` (`--proto =https --proto-redir =https --tlsv1.2 --fail --silent --show-error --location`) on Unix and PowerShell TLS 1.2 `Invoke-WebRequest` on Windows, following the `components/browser/src/installer.rs` precedent.
2. **Strict HTTPS-only URLs**: production URLs are compiled-in constants; non-HTTPS URLs are rejected unconditionally. Loopback `http://127.0.0.1:<port>/...` is accepted only inside `#[cfg(test)]` for offline fake-server tests.
3. **Private staging and clean teardown**: each install runs inside an owner-only (`0700` / protected NTFS DACL) staging folder `<state_dir>/install_tmp/<provider>`. An RAII guard removes the staging folder on completion, failure, cancellation, or host shutdown so no half-installed scripts or temporary files remain.
4. **No privilege escalation and no personal data**: installers run strictly as the current user with `stdin` closed (`/dev/null` / `Stdio::null()`), `SUDO_USER` stripped, no elevation, and without touching `.claude`, `.codex`, or `.gemini`.
5. **Never overwrite an existing install**: if `lico_os::find_program` already resolves the provider binary, `provider.install` immediately returns `status: "already_installed"` with `installed_path` and never fetches or runs the installer.
6. **Clean cancellation**: the download/install child runs in its own process group (`CommandExt::process_group(0)`, which maps to `CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW` on Windows). `provider.install.cancel` and `Ops::stop` terminate the full process tree, clean up the staging folder, and record state `"cancelled"`.
7. **Immediate discovery without restart**:
   - `lico_os::resolve_program` and `lico_os::find_program` probe `PATH` plus user bin directories (`~/.local/bin`, `~/bin` on Unix; `%USERPROFILE%\.local\bin`, `%USERPROFILE%\bin`, `%LOCALAPPDATA%\agy\bin`, `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`, `%APPDATA%\npm` on Windows).
   - `lico_gui_terminal::agy::installed` and `installed_here` also probe `%LOCALAPPDATA%\agy\bin` on Windows.
   - `status` replies include freshly probed `providers_installed: {claude, codex, agy}`.

## Owner-Socket-Only IPC Contract

All three operations are registered in `core::OPS`, `admin::SOCKET_ONLY_OPS`, `capabilities`, `lico_driver::register_ops`, and `src/lico_protocol/v1_provider.py`:

- `provider.install` (`provider: "claude" | "codex" | "agy"`)
  -> `{ok: 1, provider, status: "already_installed" | "installing", url, target_dir, manual_cmd, installed, installed_path}`
- `provider.install.status` (optional `provider`)
  - with `provider` -> `{ok: 1, provider, state: "idle" | "downloading" | "running" | "done" | "cancelled" | "failed", url, target_dir, stage, detail, manual_cmd, installed, installed_path}`
  - without `provider` -> `{ok: 1, installed: {claude, codex, agy}, installs: {claude: ..., codex: ..., agy: ...}}`
- `provider.install.cancel` (`provider`)
  -> `{ok: 1, provider, state: "cancelled" | "done" | "failed", url, target_dir, stage, detail, manual_cmd, installed, installed_path}`
- `status` adds optional `providers_installed: {claude, codex, agy}`.
- Optional CLI subcommands: `lico provider install <provider>`, `lico provider status [provider]`, `lico provider cancel <provider>`.

## Verification Plan

1. Offline loopback fake-server unit/integration tests in `src/host/hostd/src/provider_install_tests.rs` (zero real internet downloads):
   - Happy path: download fake script, install fake binary in temp user bin dir, staging dir cleaned, immediate discovery by `find_program` / `resolve_program` without restart.
   - Already installed: returns `already_installed` with zero HTTP hits.
   - Cancel mid-install: kills child process tree cleanly, cleans staging dir, reports `cancelled`.
   - Server HTTP error and non-zero installer exit: cleans staging dir, reports `failed` with clear reason and official `manual_cmd`.
   - Non-HTTPS URL rejection and duplicate-install idempotency.
   - IPC validation, `SOCKET_ONLY_OPS` enforcement, and `status` `providers_installed`.
2. Full repository gates:
   - `cargo xtask check`, `cargo xtask test --stale --record`, `cargo xtask verify`
   - `python3 -m lico_measure.solid list` (77/0 stale)
   - `cargo test --offline -p lico-host --lib -- --test-threads=4`
   - Windows release cross-compile check (`cargo check --offline --locked --release --target x86_64-pc-windows-gnu -p lico`)
   - `public_guard.py` and `<= 800` lines per file.
