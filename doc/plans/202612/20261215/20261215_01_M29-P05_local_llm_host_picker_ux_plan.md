# M29-P05 Plan: Local LLM SSH Host Picker UX, Sidebar Context Inheritance, and Keyboard Auto-Scan

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P05-local-llm-host-picker-ux`
- Base: `main` (`2748997`, `lico 0.9.77`)
- Target release: `0.9.78`

## Problem

When `~/.ssh/config` defines many SSH host aliases (e.g. 20 hosts), a target SSH host beyond the first row width cannot be selected or discovered cleanly in the GUI:

1. `Field::Host` renders every `local_hosts` item as a single un-wrapped row of chips (`wizard_cards.rs:box_rects`); chips past `x_max` are dropped, and the chosen chip is invisible whenever its index sits beyond the first screenful.
2. Opening `+ New session -> Local LLM` or `Find Local LLM servers...` does not inherit the left sidebar's active `ssh_host` (`self.ui.sidebar.ssh_host`), nor does `form_open_at_host` sync `local_host_idx`.
3. Cycling `Field::Host` with Left/Right/Space (`newsession.rs:form_cycle`) changes `local_host_idx` without calling `form_scan()`.
4. `Find Local LLM servers...` (`llm_find.rs`) relies only on Left/Right arrows for host switching without a clickable host selector or dropdown list.

## Deliverables

1. Windowed overflow chip strip (`[ < ]`, active chip always kept visible via `chip_window`, `[ > ]`, plus `[ All (N) v ]` scrollable host dropdown anchored at `Field::Host`) in `wizard_cards.rs`, `newsession_local.rs`, `newsession_wizard.rs`, `ui.rs`, and `ui_compose.rs`, with `PageUp`/`PageDown` full page-flips across wizard, `Find Local LLM servers...`, and sidebar host popups.
2. Inherit `self.ui.sidebar.ssh_host` in `form_open_from`, `form_open_at_host`, and `llm_find_open`.
3. Trigger `form_scan()` on `Field::Host` keyboard cycling (`form_cycle`), and advance straight to Step 3 (`wizard_next()`) when clicking a discovered server card in Step 2 (`candidate_click`).
4. Clickable host selector (`< host (k/N) v >`) and scrollable dropdown in `Find Local LLM servers...`.
5. Implement approved owner decision `OD-226 B`: place `Open terminal` (`new_terminal`, `Cmd::NewTerminal`) in the top toolbar directly after `Open browser`, remove the `Terminal` tile from the New session wizard (4 tiles: `Claude`, `agy`, `Codex`, `Local LLM`), and keep `theme` visible at `14px` and all Files panel controls visible at `20px` via tight-toolbar spacing (`controls.rs`, `toolbar.rs`).
6. Rust unit tests + 20-host / terminal-icon / tight-toolbar real-window tests (`tests/test_local_ssh_window.py`, `tests/test_terminal_tab.py`, `tests/test_workspace_files.py`, `tests/test_directory_pagination.py`, etc.) + release `0.9.78`.
