# M28-P12 Report: Fast Gate Selection Narrowing and `[profile.gate]` + Bundled `rust-lld`

- Status: done (holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_03_M28-P12_fast_gate_and_build_profile_plan.md](../../../plans/202612/20261215/20261215_03_M28-P12_fast_gate_and_build_profile_plan.md) (1.0.0)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P12-fast-gate-and-build-profile` (base `53e33c5`, snapshot `backup/pre-gui-split-0-9-80`)
- Program version: `0.9.80`

## What was done

1. **Wave 1A: Domain narrowing & downward fan-out ratchets (`testmap.py`, `testmap.toml`, `receipts.py`, `test_selection.py`):**
   - `src/lico_measure/testmap.py`: split `src/host/hostd/src/ipc/` into `ipc_<submod>` modules with `_submod_homes`, `ipc_homes`, and `rust_filter` support so `ipc` handlers narrow independently of unrelated host domains.
   - `tests/testmap.toml`: narrowed module/test area mappings across `ssh`, `folders`, `core`, `gui/pathbar`, `gui/toolbar`, `gui/sandbox_ui`, `local`, and `terminal`.
   - `src/lico_measure/receipts.py`: scoped `GUI_SPINE_FILES` to `gui_*` areas or closures importing `captures.py`, and made `receipts.binaries()` resolve `host_hostd/<LICO_BUILD_PROFILE>/<exe>`.
   - `tests/test_selection.py`: added `test_domain_narrowing_keeps_component_and_gui_submodule_fanout_small` (ratchet caps) and `LICO_BUILD_PROFILE` binary-key assertions.
2. **Wave 1B: `[profile.gate]` + bundled `rust-lld` + automatic profile switching (`Cargo.toml`, `suite.py`, `p02.py`, `rig.py`, `test_build_commit.py`):**
   - `Cargo.toml`: added `[profile.gate]` (`inherits = "dev"`, `opt-level = 0`, `debug = "line-tables-only"`, `incremental = true`, `codegen-units = 16`, `[profile.gate.package."*"] opt-level = 2`); `[profile.release]` is untouched.
   - `src/lico_measure/suite.py`, `p02.py`, `rig.py`: added `select_build_profile(wanted, *, full=False, acceptance=False)` and `build_profile()`, defaulting ordinary changed/targeted runs to `gate` (with `CARGO_BUILD_JOBS=4` and bundled `rust-lld` via `-C link-arg=-B<sysroot>/lib/rustlib/<host>/bin/gcc-ld -C link-arg=-fuse-ld=lld`) while keeping `release` for `--full`, `acceptance`, and `RELEASE_SENSITIVE_TESTS`.
   - `tests/test_build_commit.py`: added `test_suite_select_build_profile_uses_gate_for_ordinary_changed_runs_and_release_only_when_needed` and `test_cargo_toml_defines_gate_profile_for_fast_workspace_builds`.
3. **Version bump (`0.9.79 -> 0.9.80`):**
   - Updated `src/host/{hostd,gui,lico}/Cargo.toml`, `Cargo.lock`, `tests/test_control_parity.py`, and `tests/test_single_executable.py`.

## RED checkpoints (observed prior to fixes)

- **Wave 1A (`pytest tests/test_selection.py` before map narrowing):**
  - `FAILED tests/test_selection.py::test_domain_narrowing_keeps_component_and_gui_submodule_fanout_small`
  - `AssertionError: fan-out exceeds downward ratchet: [('components/ssh/src/ssh.rs', 192, 70), ('src/host/hostd/src/folders.rs', 139, 78), ('src/host/gui/src/gui/pathbar.rs', 67, 15), ('src/host/gui/src/gui/toolbar.rs', 112, 56), ('components/core/src/session.rs', 192, 125)]`
- **Wave 1B (`pytest tests/test_build_commit.py` before `[profile.gate]` / `select_build_profile`):**
  - `2 failed, 8 passed in 0.64s`:
    - `test_suite_select_build_profile_uses_gate_for_ordinary_changed_runs_and_release_only_when_needed`: `AttributeError: module 'lico_measure.suite' has no attribute 'select_build_profile'`
    - `test_cargo_toml_defines_gate_profile_for_fast_workspace_builds`: `AssertionError: Cargo.toml must define [profile.gate]`

## Before / After Fan-out and Build/Link Benchmarks

### Fan-out narrowing (out of `209` test files)

| Target file | Before | After | Cargo filters | Ratchet cap |
|---|---|---|---|---|
| `components/ssh/src/ssh.rs` | `192` | `75` | `13` | `<= 75` |
| `src/host/hostd/src/folders.rs` | `139` | `123` | `49` | `<= 123` |
| `src/host/gui/src/gui/pathbar.rs` | `67` | `11` | `1` | `<= 15` |
| `src/host/gui/src/gui/toolbar.rs` | `112` | `56` | `16` | `<= 56` |
| `components/local/src/model.rs` | `13` | `13` | `1` | `<= 15` |
| `components/terminal/src/ops.rs` | `6` | `8` | `3` | `<= 10` |
| `src/host/gui/src/gui/sandbox_ui.rs` | `6` | `6` | `1` | `<= 10` |
| `components/core/src/session.rs` | `192` | `180` | `77` | `<= 180` |

### Build, link, and peak RSS benchmarks (1-comment touch in `src/host/gui/src/gui/pathbar.rs`, reverted)

| Build mode | Cold wall | Cold peak RSS | 1-comment incremental wall | Incremental peak RSS |
|---|---|---|---|---|
| Baseline `--release` (`CARGO_BUILD_JOBS=2`, default `ld`) | `171.66 s` | `867.2 MiB` (max proc) | `24.37 s` | `876.9 MiB` (max proc) |
| Baseline `cargo test -p lico-gui --lib --offline --no-run` (`jobs=2`, default `ld`) | `100.62 s` | `1102.6 MiB` (max proc) | `3.84 s` | `718.4 MiB` (max proc) |
| `--profile gate` (`CARGO_BUILD_JOBS=4`, default `ld`) | `90.93 s` | `1973.7 MiB` (tree) | `2.59 s` | `702.0 MiB` (tree) |
| `--profile gate` + bundled `rust-lld` (`CARGO_BUILD_JOBS=4`, warm `lld`) | `79.8 s` (integrated cold `suite run tests/test_menu_bar.py --cold`) | `2045.8 MiB` (tree) | `1.96 s` (`12.4x` vs `--release`) | `578.4 MiB` (tree) |
| `lico-gui --lib --no-run` + bundled `rust-lld` (`jobs=4`, warm `lld`) | - | - | `3.05 s` | `1009.5 MiB` (tree) |

## Combined Integration Verification (`0.9.80`)

- `cargo check --workspace --all-targets --offline`: passed (`0` warnings, `14.23 s`).
- `cargo test -p lico-xtask --offline`: `29` passed, `0` failed (`4.44 s`).
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs`.
- `cargo xtask stale`: `0` stale components.
- `cargo xtask graph`: `147 modules, 80 nodes, 205 production edges, 112 test-only edges, 932 use sites; cycles: 0 (the biggest has 0 modules), two-way pairs in them: 0`.
- Targeted `pytest` (`test_build_commit.py`, `test_selection.py`, `test_receipt_at_once.py`, `test_version_rules.py`, `test_no_hidden_characters.py`, `test_size_ratchet.py`): `78 passed in 69.28s`.
- `private/venv/bin/python -m lico_measure.suite run --changed --receipts` (auto-selected `release` because `tests/test_single_executable.py` and `Cargo.toml` changed):
  - `976 tests in 202 files on 4 worker(s): 976 passed; 43 skipped (receipt); 282.0 s; peak 993.3 MiB`
  - `build (release): 37.4 s (+ 57.8 s test build), its peak 1788.7 MiB` (`<= 3072 MiB` build limit, `<= 1536 MiB` runtime limit).
- `private/venv/bin/python -m lico_measure.suite run tests/test_menu_bar.py --cold` (auto-selected `gate` profile + bundled `rust-lld`):
  - `build (gate): 79.8 s, its peak 2045.8 MiB`; `5 tests in 1 files on 1 worker(s): 5 passed; 9.9 s; peak 252.1 MiB`.
- `cargo build --release --locked --offline -p lico -p lico-host --bins`: `target/release/lico` (`16,542,696` bytes; `+0.10%` over `0.9.77` `16,525,896` bytes), `private/venv/bin/pytest tests/test_size_ratchet.py tests/test_single_executable.py -q` -> `5 passed, 1 deselected in 1.63s`.
- Every edited/created file is `<= 800` lines (`tests/test_selection.py` `792`, `src/lico_measure/testmap.py` `761`, `tests/testmap.toml` `697`, `src/lico_measure/suite.py` `689`).
