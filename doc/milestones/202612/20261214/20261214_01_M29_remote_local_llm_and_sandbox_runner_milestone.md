# M29 - Remote Local LLM Over SSH Tunnel And MIT Sandbox Runner

- Status: implemented through M29-P19 (2026-12-22; P01..P16 published on `main` at `a59c5ad`, pull request #34 of 2026-12-22, P17 at `93f1973`, pull request #35, P18 at `432c692`, pull request #36, both of 2026-12-22; each later phase is published by the publication routine when it is done, by the owner's word of 2026-12-22)
- Version: 1.0.3
- Project: Lico
- Updated: 2026-12-22
- Follows: M28-P10 (`3b4ade1`, `lico 0.9.72`)
- Next gate: G3 (owner inspection and acceptance); G4 (push, pull request, merge) is done phase by phase with the publication routine

## Goal

Let a person use a Local LLM server running on an SSH host directly from Lico (GUI and CLI) without relaxing Lico's loopback-only HTTP invariant or installing Lico remotely, and let Lico drive an owner-configured local/remote sandbox CLI (`sandboxes.json`) for isolated delegated tasks, interactive Terminal TUI sessions, egress inspection, and SHA-256 verified file push/pull.

## Done when

1. A `local` session can target either this machine or a configured SSH host via a host-managed per-session SSH loopback tunnel (`ssh -N -L`), keeping `lico-llm-http` strictly loopback-only and suppressing local keyring lookups for tunneled endpoints (LLM-04, LLM-05).
2. Dual-API endpoints (`openai` and `ollama`) default to `openai` unless the owning process is `ollama`, and OpenAI `/v1/models` context-window and tool-support metadata are detected best-effort (`lico-llm-wire`, `lico-local`).
3. `+ New session -> Local LLM` lists configured SSH hosts alongside `This machine`, allows `bind: "all"` (`0.0.0.0` / `::`) endpoints via loopback mapping, and connects asynchronously when launching over an SSH tunnel.
4. A standalone public component `lico-sandbox-runner 0.0.1` reads an owner-only `<state_dir>/sandboxes.json` config, serves socket-only `sandbox.*` operations through `lico_driver::register_ops`, exposes `lico sandbox ...` CLI subcommands, and renders an admin modal in the GUI with profile selection, job lifecycle (`new`, `push`, `run`, `tui`, `inspect`, `pull`, `clean`), and Terminal tab TUI launch.
5. Host module cycle stays at `15` modules / `7` pairs (`cargo xtask graph`), every file remains `<= 800` lines, component receipts verify (`cargo xtask check`, `cargo xtask verify`), publication leak scan reports zero hits, and live smoke checks succeed locally before stopping for owner G3/G4.

## Out of scope

- Remote `lico host --stdio` binary installation (M18).
- Remote Local LLM servers that require bearer API keys over SSH (keyless remote servers only).
- Passing Lico's own host filesystem/shell tools to `local` sessions (LLM-08 remains unchanged).
- Auto-merge, push, PR creation, or modifying global Git/SSH configs.

## Phases

| Phase | Scope | Target version | Status |
|---|---|---|---|
| M29-P01 | Components (`lico-driver 0.0.2`, `lico-llm-wire 0.1.1`, `lico-local 0.0.2`), dual-API `openai` priority, host SSH loopback tunnel (`local/tunnel.rs`), CLI/registry/IPC/spec updates | `0.9.73` | done (`398281d`) |
| M29-P02 | GUI Local LLM host picker (`local_rows`, `newsession_local`, `newsession_wizard`), async SSH Local session start, `tests/test_local_ssh_window.py`, live remote probe | `0.9.74` | done (`708961e`) |
| M29-P03 | Component `lico-sandbox-runner 0.0.1`, socket-only `sandbox_ops`, CLI `sandbox_cli`, `tests/test_sandbox_cli.py`, `lico-core 0.0.4` (`OPS`) | `0.9.75` | done (`5c442f1`) |
| M29-P04 | GUI Sandbox Runner modal (`sandbox_ui`, `sandbox_rows`), `TermJob::OpenAndRun` TUI launch, `tests/test_sandbox_window.py`, manual, PLAN, M29 reports, release build & live checks | `0.9.76` | done (`f2b6fc8`, on `main` at `2748997`) |
| M29-P05 | Overflow host chip window (`chip_window`), `[ All (N) v ]` dropdown with `PageUp`/`PageDown` page-flips, sidebar `ssh_host` inheritance, keyboard `Field::Host` auto-scan, Step 2 server card click-to-advance (`candidate_click`), `Find Local LLM servers...` host dropdown, and `OD-226 B` Terminal toolbar icon (`new_terminal`) | `0.9.78` | done (`167c09e`) |
| M29-P06 | Interactive SSH remote terminals (`lico-ssh 0.0.2`, `lico-terminal 0.0.2`, `lico terminal open --ssh-host`, `Open terminal` toolbar & dirmenu in remote SSH directories) and Local LLM chat-only grounding (`lico-local 0.0.3` `SYSTEM_PROMPT`, `local://... (chat only, no folder)` `path_bar`, aligned wizard/form footer copy) | `0.9.79` | done (`53e33c5`, local) |
| M29-P07 | Local LLM `[tool <name>] ...` transcript folding & badge styling (`lico-gui-transcript 0.0.2`), `"tool "` stem reservation (`lico-text 0.0.2`), continuation alignment (`lico-calls 0.0.2`), and pre-tool buffer flush (`lico-local 0.0.4`) | `0.9.83` | done (`b62f790`, local) |
| M29-P08 | Expandable Local LLM tool arguments/results (`lico-toolloop 0.1.1`, `lico-local 0.0.5`, `lico-gui-transcript 0.0.3`) and `chat_verbosity` toggle icon left of `Theme` (`lico-gui-primitives 0.0.2`, `lico-host-fs 0.0.2`, `"chat"` default vs `"detail"`) | `0.9.84` | done (on `main`, pull request #34) |
| M29-P09 | Local LLM `ssh_host`/`cwd` context grounding (`lico-driver 0.0.3`, `lico-local 0.0.6`), blocking text-only vision hallucination (`capture`/`computer` + `Answer::Blocks`), and SSH-aware `pane open terminal` | `0.9.85` | done (on `main`, pull request #34) |
| M29-P10 | Default expanded chat-only (`fold_answers: false`, `lico-host-fs 0.0.3`), toolbar `fold_answers` toggle beside `chat_verbosity` (`lico-gui-primitives 0.0.3`), and hiding `[waiting for the person]` control marker (`lico-gui-transcript 0.0.4`) ([report](../../../reports/202612/20261215/20261215_09_M29-P10_fold_answers_toolbar_and_waiting_note_report.md)) | `0.9.86` | done (on `main`, pull request #34) |
| M29-P11 | Build/link unification (`host_hostd` + `rust-lld` + `--profile gate`), test-selection blast-radius reduction (`tests/*_helpers.py`, AST receipts, `#[cfg(test)]` & component scoping, `scan_index`), `lico-gui` / `lico-screen 0.0.2` / `lico-png 1.0.1` / `Xvfb` / `p02.py` / slow-test speedups, and `--workers 5` default ([report](../../../reports/202612/20261215/20261215_10_M29-P11_build_test_speed_and_resources_report.md)) | `0.9.87` | done (on `main`, pull request #34) |
| M29-P12 | Local LLM vision/multimodal support & capability probing (`lico-llm-wire 0.1.2`, `lico-convo 0.1.1`, `lico-toolloop 0.1.2`, `lico-local 0.0.7`), CLI `--image` + `--wait` (`lico-cli 0.0.2`, `lico-calls 0.0.3`, `lico-screen 0.0.3`), `--llm-ssh-host` / `--pane-host` separation (`lico-driver 0.0.4`, `lico-host-fs 0.0.4`), inference controls (`--effort`/`--thinking`/`--response-format`), CLI `--help`/`history latest`/live `turn_start` fixes, and `suite.py` separate `ensure_cargo_test_build` RSS fix ([report](../../../reports/202612/20261215/20261215_11_M29-P12_local_llm_vision_qa_and_cli_fixes_report.md)) | `0.9.88` | done (on `main`, pull request #34) |
| M29-P13 | Start cost and memory of the tests (`lico-core` and `lico-gui-primitives` optimized in the test profiles, regular faces for the `lico-gui` unit tests, memory sampler, selection cache, `summary.json` of every suite run) and the shared-file race of the `agy` simulator ([report](../../../reports/202612/20261215/20261215_12_M29-P13_gate_start_cost_and_test_resources_report.md)) | `0.9.89` | done (on `main`, pull request #34) |
| M29-P14 | Pictures, files and text dragged from another program onto the chat (own XDND receiver in `lico-screen 0.0.4`, the kind of a picture by its header in `lico-host-fs 0.0.5`, blue frame, one rule for the chats that take pictures; X11) ([report](../../../reports/202612/20261215/20261215_13_M29-P14_drag_and_drop_into_the_chat_report.md)) | `0.9.90` | done (on `main`, pull request #34) |
| M29-P15 | Files dropped onto a chat that works on another computer are copied there over ssh (`files.place`, `ssh_put` in `lico-ssh 0.0.3`) and a dropped picture over 3 MiB is made smaller (`fit` in `lico-screen 0.0.5`) ([report](../../../reports/202612/20261215/20261215_14_M29-P15_drop_for_ssh_and_large_pictures_report.md)) | `0.9.91` | done (on `main`, pull request #34) |
| M29-P16 | A pasted picture over 3 MiB is made smaller like a dropped one (`clipboard::read_picture` in `lico-screen 0.0.6`), a copy refused for its size is taken to its end so that the other program keeps answering, and a change of the ssh component selects the ssh tests (the host's one door to it is `ssh_port`; fan-out 57 -> 45) ([report](../../../reports/202612/20261222/20261222_01_M29-P16_paste_large_pictures_and_ssh_selection_report.md)) | `0.9.92` | done (on `main`, pull request #34) |
| M29-P17 | A tab keeps its place: the tabs stand in the order in which their sessions were opened (the order of the host's list), nothing a session says or does moves one, only a pinned Bot goes to the front; the owner's answer to the card OD-227 ([report](../../../reports/202612/20261222/20261222_02_M29-P17_tabs_keep_their_place_report.md)) | `0.9.93` | done (on `main`, pull request #35) |
| M29-P18 | A tab is moved by dragging it: a bar in the gap shows where it lands, the host keeps the order (`session.place`, `lico session place ID [BEFORE]`; `lico-core 0.0.8`, `lico-cli 0.0.3`), a pinned Bot is not dragged and nothing lands before one; the second half of the owner's answer to the card OD-227 ([report](../../../reports/202612/20261222/20261222_03_M29-P18_drag_a_tab_report.md)) | `0.9.94` | done (on `main`, pull request #36) |
| M29-P19 | The strip shows the tabs of the folder on the left: its conversations, terminals and browser pages, the tab in front and the tabs of no folder; the host says the folder of every tab in one word (`workspace`: the root of the project, the machine for an ssh host), a box at the right end says how many conversations wait in other folders; the owner's words of 2026-12-22 ([report](../../../reports/202612/20261222/20261222_04_M29-P19_tabs_of_the_folder_report.md)) | `0.9.95` | done |

## Gate record

- 2026-12-14: Owner approved A1 (host-managed SSH loopback tunnel + `openai` priority + `/v1/models` context auto-detection), A2 (2-track M29: Remote Local LLM + MIT generic Sandbox Runner), and A3 (G1/G2 approved, `phase/M29-` prefix added to local `public_guard.py`, stop before push/PR/merge).
- 2026-12-22: The owner said in the chat to push and merge without waiting for an approval and to go on. P05..P16 (18 commits on `2748997`) were published as pull request #34 after the author, message and added-line scans and the clean-clone acceptance run; `main` is at `a59c5ad`. No tag.
- 2026-12-22: M29-P17 follows the owner's answer of 2026-12-12 to the card OD-227 (the place of a tab is fixed in the order of opening, only the pin of a Bot goes to the front, dragging a tab if possible). The dragging is the next phase.
- 2026-12-22: M29-P17 was published as pull request #35 after the same scans and the clean-clone acceptance run (1 passed, 138.0 s); `main` is at `93f1973`. No tag. M29-P18 is the dragging, which closes the card OD-227; the card OD-235 (where a tab that is opened again stands) is open.
- 2026-12-22: M29-P18 was published as pull request #36 after the same scans and the clean-clone acceptance run; `main` is at `432c692`. No tag. The card OD-227 is closed.
- 2026-12-22: M29-P19 follows the owner's chat message of 2026-12-22 (the tabs of other work places are all shown together; once the folder is decided, only its sessions, browser tabs and terminals are to be shown). The card OD-237 asks whether the tabs of conversations in no folder stay in every folder (as built) or get a place of their own.
