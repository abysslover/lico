# M28-P11 Report: Destructive Modular Split, Cycle Elimination, and Gate Receipt Overhaul

- Status: done
- Version: 1.0.0
- Plan: [20261214_05_M28-P11_destructive_modular_split_plan.md](../../../plans/202612/20261214/20261214_05_M28-P11_destructive_modular_split_plan.md) (1.0.0)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P11-destructive-modular-split` (base `f2b6fc8`, backup `backup/pre-split-0-9-76-f2b6fc8`)
- Program version: `0.9.77`

## What was done

M28-P11 executed a full destructive modular split across four Wave 1 lanes and Wave 2 integration:

1. **Zero remaining `hostd` module cycles (`15 / 7 -> 0 / 0`):**
   - `lico-core` bumped `0.0.4 -> 0.0.5` adding `Part` hooks and argument structs (`AccountIssueNotice`, `LoginCommandInput`, `CreatePromptInput`, `HistoryTransferContext`, `PendingCloseResult`, `PendingResumeResult`, `Part::{report_account_issue, login_command, format_create_prompt, history_transfer_context, on_pending_close, on_pending_resume}`) plus `wire::format_lines_word`.
   - `src/host/hostd/src/` split multi-concern hubs into `mention_route.rs`, `peer_reply.rs`, `transfer_words.rs`, `parts_tests.rs`, moved `ask_signed_in` into `signin.rs`, and eliminated both the 15-module central cycle and the `login`/`signin` 2-module cycle (`cycles: 0`, `two-way pairs: 0`).
   - `tools/xtask/tests/tools.rs` lowered pinned bounds to `BIGGEST_CYCLE = 0`, `TWO_WAY_PAIRS = 0`, updated `files.len() > 20`, and updated the `lico-core` consumer assertion to cover the extracted host-domain components (`hostd`, `host-fs`, `host-guard`, `ssh`).
2. **Five new domain components (`0.0.1`) extracted with RED-first verification:**
   - `lico-creds` (`0.0.1`, `components/creds/`): `credcmd`, `creds`, `dbus`, `keyring` (`4` unit/contract tests; `0.09 s`, `2.8 MiB` initial / `1.81 s`, `2.8 MiB` `--record`).
   - `lico-host-fs` (`0.0.1`, `components/host-fs/`): `capture_files`, `folder_check`, `fsview`, `host_settings`, `png_head`, `safe_open`, `settings_record`, `worktree` (`55` tests; `2.63 s`, `13.8 MiB`).
   - `lico-screen` (`0.0.1`, `components/screen/`): `capture`, `clipboard` (plus `testing` feature for `x_support`), `pasted`, `vdisplay`, `xjob` (`49` tests; `22.89 s`, `204.8 MiB`).
   - `lico-host-guard` (`0.0.1`, `components/host-guard/`): `account_issue`, `broker`, `call_limits` (`Window::held` exposed under `testing`), `client`, `guard`, `handoff` (`testing` feature), `held`, `inbox_read`, `offered_probe`, `quota`, `slash`, `tokens` (`91` passed, `1` ignored; `1.31 s`, `13.1 MiB`).
   - `lico-ssh` (`0.0.1`, `components/ssh/`): `ssh`, `ssh_remote` (decoupled via `policy::HostPort` trait), `llm` (`28` tests; `2.51 s`, `16.7 MiB`).
   - Confirmed RED checkpoint on `cargo check -p lico --offline` (`40` compile errors in `lico-host` after deleting the `67` extracted files) while `cargo xtask check` and all five new component suites passed independently.
   - Re-attached cleanly via `pub use` re-exports in `src/host/hostd/src/lib.rs`, thin host adapters (`pasted.rs`, `vdisplay.rs`, `xjob.rs`, `llm/mod.rs`, `ssh_port.rs`), retained IPC tests in `src/host/hostd/src/ipc.rs`, direct `lico_host_fs` / `lico_screen` imports in `src/host/gui/src/gui/`, and updated `spec/host-gui.md`.
3. **Gate, receipt, and selection overhaul:**
   - `tools/xtask`: added `cargo xtask stale [--root DIR]` (`components::verify_stale`), consolidated shared component build target under `target/components`, and guarded empty `g.sccs` with `.max().unwrap_or(0)` in `tools.rs`.
   - `src/lico_measure/suite.py`: skips unchanged components via `cargo xtask stale` (`skipped (component receipt)`), caches `xtask`/`verify` receipts under `private/receipts/`, and checks `build_peak_rss_mib` (`3072`) separately from `peak_rss_mib` (`1536`) in `tests/budget.toml`.
   - `src/lico_measure/testmap.py` & `tests/testmap.toml`: narrows version/member/internal-path manifest diffs (`Cargo.toml`, `Cargo.lock`, `src/host/{hostd,gui,lico}/Cargo.toml`), tracks GUI submodules (`gui_<submod>` + `gui_homes`), adds 21 domain area tags, and treats deleted non-`.rs` files of removed `hostd` submodules (`capture/ref_shrink.py`) as removed-module inert.
   - `src/lico_measure/receipts.py`: uses domain-scoped source keys for narrow domain tests while retaining binary hash keys for broad spine tests.

## Verification

| Check | Result |
|---|---|
| `cargo check --workspace --all-targets --offline` | `0` warnings, `0` errors |
| `cargo xtask check` | `the components are in order` |
| `cargo xtask verify` | `every receipt matches its inputs` |
| `cargo xtask stale` | empty output (0 stale components) |
| `cargo xtask graph` | `147 modules, 80 nodes, 205 production edges, 112 test-only edges, 932 use sites`; `cycles: 0 (the biggest has 0 modules), two-way pairs in them: 0` |
| `cargo test -p lico-xtask --offline` | `29 passed; 0 failed` (0 warnings) |
| `cargo test -p lico-host -p lico-gui --lib --offline` | `lico-gui`: `942 passed; 0 failed; 0 ignored` (`19.85 s`); `lico-host`: `666 passed; 0 failed; 12 ignored` (`27.83 s`) |
| `cargo xtask test` (`--record` on changed/new components) | `lico-core`: `83 passed` (`1.56 s`, `34.2 MiB`); `lico-creds`: `4 passed` (`1.81 s`, `2.8 MiB`); `lico-host-fs`: `55 passed` (`2.63 s`, `13.8 MiB`); `lico-screen`: `49 passed` (`22.89 s`, `204.8 MiB`); `lico-host-guard`: `91 passed, 1 ignored` (`1.31 s`, `13.1 MiB`); `lico-ssh`: `28 passed` (`2.51 s`, `16.7 MiB`) |
| `python -m lico_measure.suite run --changed --receipts` | exit `0`: `897 passed; 7 skipped (receipt); 280.7 s; peak 935.4 MiB`; re-run: `nothing to run: 195 file(s) skipped by receipt (+ 9 rust/verify skipped)` |
| Fan-out proof (`testmap.select`) | `Cargo.toml`: `7/209` (`verify=True`); `src/host/lico/Cargo.toml`: `7/209` (`verify=True`); `src/host/gui/src/gui/sandbox_ui.rs`: `6/209` (`cargo=['gui::sandbox_ui::']`); `src/host/hostd/src/ssh_port.rs`: `139/209` (`everything=False`) |
| Release binary `target/release/lico` (`0.9.77`) | `16,525,896` bytes vs `16,195,248` baseline (`+330,648` bytes / `+2.04%`, within `+5%` / `+800 KiB`) |
| Diff privacy & hidden-character scan (`git diff f2b6fc8`) | `CLEAN` (zero `U+00B7`, zero private strings/paths) |

## Honest notes and unchosen items

- During initial 4-worker parallel suite runs, `tests/test_selection.py::test_build_peak_uses_its_own_bound_and_domain_receipt_ignores_unrelated_components` exceeded `15 s` (`15.6 s` / `15.3 s`, `13.51 s` solo) because four `receipts.key(...)` calls each re-hashed the repository from empty dicts; sharing the computed digest dictionary in that test reduced it to `4.55 s` without altering any assertion, after which `suite run --changed --receipts` passed cleanly (`0` failures, `0` budget overruns).
- `src/host/hostd/src/capture/ref_shrink.py` (included by `components/screen/src/capture/tests.rs`) was deleted from `hostd` as part of moving `capture/` to `components/screen/`; `testmap.py` was extended so deleted non-`.rs` files inside removed `hostd` module folders do not trip `default-deny`.
- Push, PR, and merge to `main` remain held for explicit owner approval.
