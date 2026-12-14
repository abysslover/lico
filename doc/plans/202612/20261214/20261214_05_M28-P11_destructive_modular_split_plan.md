# M28-P11 Plan: Destructive Modular Split, Cycle Elimination, and Gate Receipt Overhaul

- Status: in_progress
- Version: 1.0.0
- Branch: `phase/M28-P11-destructive-modular-split` (stacked on `f2b6fc8`, `lico 0.9.76`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: [the remaining work analysis report](../../../reports/202612/20261212/20261212_05_M28-P08a_remaining_work_analysis_report.md)
- Version of the program: raised by one patch (`0.9.76` -> `0.9.77`) at green completion

## Goal

1. Eliminate both remaining cycles in `src/host/hostd` (`15` modules / `7` two-way pairs -> `0` / `0`) by adding port hooks in `lico-core` (`0.0.4` -> `0.0.5`) and splitting the multi-concern hub files (`calls`, `mention`, `transfer`, `login`/`signin`).
2. Extract cohesive domain crates into `components/` (`lico-creds`, `lico-host-fs`, `lico-screen`, `lico-host-guard`, `lico-ssh`, all starting at `0.0.1` with `SPEC.md` and `RECEIPT.json`), confirm a genuine RED state on the unwired host crate while each component passes independently, and re-attach cleanly to `lico-host`, `lico-gui`, and `lico`.
3. Overhaul `tools/xtask` and `src/lico_measure/{suite,testmap,receipts}.py` + `tests/testmap.toml` so `suite` trusts matching component `RECEIPT.json` files via `cargo xtask stale`, version-only manifest bumps do not fan out to `[rust].everything`, GUI submodules and domain areas narrow selection, and domain receipt keys stay stable across unrelated edits.

## Acceptance

- `cargo xtask graph`: `cycles: 0`, `two-way pairs: 0`.
- `cargo xtask check`: `the components are in order`.
- `cargo xtask verify`: `every receipt matches its inputs` (`cargo xtask stale` prints nothing).
- `cargo test -p lico-xtask --offline`, `cargo test -p lico-host -p lico-gui --lib --offline`, and `private/venv/bin/python -m lico_measure.suite run --changed --receipts`: all pass with 0 compiler warnings, every source/test file `<= 800` lines, and real git hooks (`public_guard.py`, `pre-commit-cycle`, `pre-commit-suite`) green.
- Push, PR, and merge to `main` stay held for explicit owner approval.
