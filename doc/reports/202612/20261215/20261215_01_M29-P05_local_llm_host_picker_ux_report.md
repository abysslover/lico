# M29-P05 Report: Local LLM SSH Host Picker UX, Step 2 Server Card Advance, and Terminal Toolbar Icon (`OD-226 B`)

- Status: done (holding push and merge for owner approval)
- Version: 1.0.1
- Plan: [20261215_01_M29-P05_local_llm_host_picker_ux_plan.md](../../../plans/202612/20261215/20261215_01_M29-P05_local_llm_host_picker_ux_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P05-local-llm-host-picker-ux`
- Program version: `0.9.78`

## What was done

1. **Overflow host chip window and scrollable dropdown in New Session wizard (`wizard_cards.rs`, `newsession_local.rs`, `newsession_wizard.rs`, `toolbar.rs`, `ui.rs`, `ui_compose.rs`):**
   - Added `chip_window` so overflowing chip rows render `<` and `>` step controls and always keep the chosen chip inside the visible span instead of dropping every item past `x_max`.
   - Added an `[ All (N) v ]` host button and a 12-row scrollable dropdown popup (`WizardHostPopup` / `WizardHostItem`, supporting `Up`/`Down`/page-flip `PageUp`/`PageDown`/wheel/`Enter`/`Esc`) anchored to `Field::Host` (with matching page-flip scrolling in `sidebar.rs` and `llm_find.rs`).
2. **Sidebar `ssh_host` context inheritance (`newsession.rs`, `newsession_local.rs`, `llm_find.rs`):**
   - `form_open_from` and `form_open_at_host` inherit `self.ui.sidebar.ssh_host` into `local_host_idx` (while clearing mismatched `This machine` remembered server rows).
   - `llm_find_open` inherits `self.ui.sidebar.ssh_host` and opens `Find Local LLM servers...` directly on that host.
3. **Keyboard `Field::Host` auto-scan and Step 2 server card click-to-advance (`newsession.rs`, `newsession_local.rs`):**
   - `form_cycle` triggers `self.form_scan()` whenever `Field::Host` cycles to a host, matching chip/popup click behavior.
   - `candidate_click` in Wizard Step 2 selects the clicked discovered server card (including index `0` when already selected) and immediately calls `self.wizard_next()`, advancing to Step 3 when ready or showing the Step 2 refusal notice when blocked (e.g., key-needed server with no listed models).
4. **Clickable host selector and dropdown in `Find Local LLM servers...` (`llm_find.rs`):**
   - Added `<`, `host (k/N) v`, and `>` buttons plus a 12-row scrollable host dropdown (`LlmHostPrev`, `LlmHostNext`, `LlmHostPopup`, `LlmHostItem`), allowing mouse and keyboard navigation across 20+ hosts without auto-scanning until `Scan` is triggered.
5. **Terminal toolbar icon per `OD-226 B` (`menu.rs`, `toolbar.rs`, `controls.rs`, `newsession_wizard.rs`, `picker.rs`):**
   - Added `Cmd::NewTerminal` (`Place::Key`) and placed `Open terminal` (`new_terminal`, `Icon::Terminal`) in the top toolbar right after `Open browser` (`Search words`, `Open browser`, `Open terminal`), closing any open panel before calling `terminal_open_here()`.
   - Removed the `Terminal` tile from `New session` Step 1 (4 tiles remain: `Claude`, `agy`, `Codex`, `Local LLM`).
   - Added responsive `group_gap` compression and secondary tight spacing in `toolbar.rs` plus adaptive text centering in `controls.rs::Controls::button` so the 8-icon toolbar keeps `theme` visible at `14px` and keeps all Files panel controls (`Host`, `+ New here`, `Refresh`, `Hidden`, `< Prev`, `Next >`) inside `1200x800` at `20px`.

## Verification

- `cargo test -p lico-gui --lib --offline`: `949` passed, `0` failed (`20.91 s`).
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`).
- `cargo xtask stale`: passed.
- `cargo xtask graph`: `147` modules, `80` nodes, `205` production edges, `cycles: 0`, `two-way pairs: 0`.
- `python -m lico_measure.suite run --changed --receipts`: `232` tests in `80` files on `4` workers: `232` passed, `86` skipped (receipt), `128.4 s`, runtime peak `913.7 MiB` (all workers together), build peak `1037.8 MiB` (`24.6 s + 7.7 s`). Every edited Rust and Python file remains `<= 800` lines.
