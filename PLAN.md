# Lico status

Updated: 2026-12-31

Current version: `0.11.1` (MIT; Pure Rust; Linux shipping, Windows port in progress).

## Current focus

| Track | Status | Notes |
|---|---|---|
| Pure-Rust workspace (`0.11.1`) | Implemented | 59 workspace components under `components/`, host crates under `src/host/`, `cargo xtask` tooling, and `tests/stage` Rust test suite |
| Public docs and `spec/` consolidation | In progress | Core specs live in [spec/](spec/README.md); user docs live in [doc/](doc/README.md); historical phase logs were removed from the public tree |
| Windows port (M34) | In progress | Platform boundary crate `lico-os` established; cross-platform build and QA ongoing |
| Exit and Continue lifecycle (M36) | In progress | Preserves background work across context resets for supported provider CLIs |
| Remote PQC access and on-device voice | Draft | Proposal only: [spec/proposals/remote_pqc_relay_and_voice.md](spec/proposals/remote_pqc_relay_and_voice.md) |

## Shipped foundation

- Decoupled background host (`lico-host`), lightweight native GUI (`lico-gui`), and single-executable CLI (`lico`).
- Supervised sessions for installed provider CLIs (`claude`, `codex`, `agy`), opt-in local loopback model servers (OpenAI-compatible / Ollama), SSH remote workspaces and search, Relay tabs, Decision Dashboard cards, on-demand local Voice dictation (`[voice]` class + hands-free `send`/`clear`/`undo`), built-in `lico catalog` CLI, terminal tabs, and an optional sandboxed browser tab.
- Full-text conversation search over a local owner-only FM-index (`lico find`).
- Official provider sign-in flows only; Lico-owned secrets stored strictly in the OS keyring.
- Automated component receipt checks (`cargo xtask check`), module dependency guards, and reproducible release builds.

## Where to read more

- Release notes and full milestone history: [CHANGELOG.md](CHANGELOG.md)
- Product and technical specifications: [spec/README.md](spec/README.md)
- User documentation and end-to-end guide: [doc/README.md](doc/README.md)
- Contribution and approval gates (G1 to G4): [CONTRIBUTING.md](CONTRIBUTING.md)
