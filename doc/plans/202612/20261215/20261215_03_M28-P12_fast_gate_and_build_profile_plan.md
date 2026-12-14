# M28-P12 Plan: Fast Gate Selection Narrowing and `[profile.gate]` + Bundled `rust-lld`

- Status: active
- Version: 1.0.0
- Branch: `phase/M28-P12-fast-gate-and-build-profile`
- Base: `phase/M29-P06-ssh-terminal-and-local-llm-grounding` (`53e33c5`, `lico 0.9.79`, snapshot `backup/pre-speedup-0-9-79`)
- Target release: `0.9.80`

## Problem

1. **Broad test fan-out on component and GUI/host submodule edits (`testmap`, `receipts`):** Editing focused modules such as `components/ssh/src/ssh.rs` (`192/209` test files), `components/core/src/session.rs` (`192/209`), `src/host/hostd/src/folders.rs` (`139/209`), `src/host/gui/src/gui/toolbar.rs` (`112/209`), or `src/host/gui/src/gui/pathbar.rs` (`67/209`) pulled in unrelated areas (`cli`, `terminal`, `gui_window`, `bot`, `host`) and treated `captures.py` / `GUI_SPINE_FILES` too broadly.
2. **Slow `--release` gate builds (`suite.py`, `Cargo.toml`):** Running `python -m lico_measure.suite run --changed --receipts` rebuilt `lico`, `lico-host`, `lico-synth-agent`, and `lico-fake-engine` using `--release` (`opt-level = 2`, `CARGO_BUILD_JOBS=2`, default `ld`: `171.66 s` cold, `24.37 s` 1-comment incremental) even when no release-sensitive performance/binary test was selected.

## Deliverables

1. **Wave 1A (`gate-fast`): Domain narrowing and downward fan-out ratchets:**
   - `src/lico_measure/testmap.py`: split `ipc/` submodules (`ipc_<submod>`) with `ipc_homes` and `rust_filter` support, extract `_submod_homes`, refine module/area resolution, and keep `testmap.py <= 800` lines.
   - `tests/testmap.toml`: split broad area tags across host, `ipc/*`, `gui/*`, and `tests/test_*.py` entries to narrow fan-out cleanly.
   - `src/lico_measure/receipts.py`: refine `GUI_SPINE_FILES` / `captures.py` closure handling and support `LICO_BUILD_PROFILE` in `receipts.binaries()`.
   - `tests/test_selection.py`: add downward fan-out ratchet tests (`ssh.rs <= 75`, `folders.rs <= 123`, `core/session.rs <= 180`, `pathbar.rs <= 15`, `toolbar.rs <= 56`, `sandbox_ui.rs <= 10`, `local/model.rs <= 15`, `terminal/ops.rs <= 10`) plus `LICO_BUILD_PROFILE` binary-key checks.
2. **Wave 1B (`build-fast`): `[profile.gate]` + bundled `rust-lld` + automatic profile switching:**
   - `Cargo.toml`: define `[profile.gate]` (`inherits = "dev"`, `opt-level = 0`, `debug = "line-tables-only"`, `incremental = true`, `codegen-units = 16`, `[profile.gate.package."*"] opt-level = 2`) without changing `[profile.release]`.
   - `src/lico_measure/{suite.py,p02.py,rig.py}`: add `select_build_profile(wanted, *, full=False, acceptance=False)` and `build_profile()` (`gate` for ordinary changed runs, `release` for full/acceptance/`RELEASE_SENSITIVE_TESTS`), set `CARGO_BUILD_JOBS=4` and bundled `rust-lld` (`-C link-arg=-B<sysroot>/lib/rustlib/<host>/bin/gcc-ld -C link-arg=-fuse-ld=lld`) for `gate`/`dev` builds only, maintain `lico-host`/`lico-cred`/`lico-candidate-a2` symlinks, and restore `LICO_BUILD_PROFILE` cleanly.
   - `tests/test_build_commit.py`: add RED-first unit tests for `suite.select_build_profile` and `[profile.gate]` in `Cargo.toml`.
3. **Integration, version bump (`0.9.80`), and snapshot (`backup/pre-gui-split-0-9-80`):**
   - Bump `lico-host`, `lico-gui`, `lico` (`Cargo.toml` + `Cargo.lock`) and pinned version expectations (`tests/test_control_parity.py`, `tests/test_single_executable.py`) to `0.9.80`.
   - Run `cargo check --workspace --all-targets --offline`, `cargo test -p lico-xtask --offline`, `cargo xtask {check,verify,stale,graph}`, targeted `pytest`, `suite run --changed --receipts`, `suite run tests/test_menu_bar.py --cold` (`gate` profile), and clean `--release` binary verification (`~/bin/lico --version`).
   - Record docs and create local snapshot branch `backup/pre-gui-split-0-9-80` at `HEAD`.
