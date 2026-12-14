# M28-P10 Report: The Cycle Of 31 Modules, Group A (Leaves And Moves, No Port)

- Status: done
- Version: 1.0.0
- Plan: [20261212_08_M28-P10_cycle_leaves_plan.md](../../../plans/202612/20261212/20261212_08_M28-P10_cycle_leaves_plan.md) (1.0.1)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P10-cycle-leaves`
- Program version: 0.9.72
- Approved: OD-224 A (2026-12-12)

## What was done

Starting from `main` (`39d924b`, `31` modules in the biggest SCC, `23` total two-way pairs across cycles), thirteen pure leaves and owner moves with no new port cut the central host cycle down to `15` modules and `7` two-way pairs (`6` inside the 15-module SCC plus `1` separate `login`/`signin` pair). Along the chain, three gate/test fixes (`S1b`, `S1c`, `S4a`) repaired defects revealed by the commit hooks.

| # | Step | Commit | Cycle / pairs | Result |
|---|---|---|---|---|
| Plan | Phase plan (`OD-224 A`) | `01052a5` | `31 / 23` | Planned S1 to S14 (`lico 0.9.71` base). |
| S1 | `valid_session_id` to kernel `wire` (`lico-core 0.0.2`) | `15356aa` | `29 / 23` | `handoff`, `inbox_read`, `ssh_remote`, `worktree` dropped `registry` for `valid_session_id`. `lico-core 0.0.2` receipt: 79 passed (1.57 s, 38.3 MiB). `BIGGEST_CYCLE` and `TWO_WAY_PAIRS` pinned in `tools/xtask/tests/tools.rs`. |
| S1b | Tree-list receipt key and judged working-tree selection | `15f64d2` | `29 / 23` | `[tree]` receipt key for `tests/test_selection.py` (`suite.judged_selection`); 3 new tests, 13/13 mutations killed. |
| S2 | `check_folder` to leaf `folder_check` | `7fe1a5b` | `27 / 21` | `worktree` and `fsview` left the cycle; 18 use sites switched; 3 direct tests added, 9/9 mutations killed. |
| S1c | `#[path = "..."]` module filter resolution | `9ef927e` | `27 / 21` | `testmap.test_homes` resolves `#[path]` root submodules to declaring module filters (`pane::`, `slash::`, `parts::`, `folder_check::`); 2 new tests, 6/6 mutations killed. |
| S3 | `safe_open` and `png_head` leaves out of `clipboard` | `b9d4114` | `25 / 20` | `capture`, `pasted`, `computer` dropped `clipboard`; `clipboard` converts `png_head::PngFault`; 61 unit tests, 10/10 mutations killed. |
| S4a | `tests/test_sidebar_heals.py` race fix | `2487ccb` | `25 / 20` | Asserts `total_entries` before waiting for drawn `entries` of the same folder. |
| S4 | `host_settings` leaf and `admin::apply_settings` | `dae4516` | `23 / 19` | `clipboard` and `mcp` left the cycle; 11 host files + 3 window files switched; 99 unit tests, 12/12 mutations killed. |
| S5 | `settings_record` leaf out of `folders` | `564050e` | `22 / 18` | `registry` left the cycle; 4 moved + 1 new unit test (154 passed across modules), 15/15 mutations killed. |
| S6 | `native::unbound_codex_home` and `native_entries` | `247eec4` | `21 / 17` | `native` left the cycle (`native_entries` placed above `native` and `chats`); 207 unit tests + new `CODEX_HOME` Python test; 10/10 effective mutations killed (gate warning gate prevented broken builds from counting). |
| S7 | `start_provider_session` moved to `new_session` | `e7de92e` | `21 / 17` | `folders -> chats` cut cleanly with identical lock scope; 17/17 unit tests, 6/6 mutations killed. |
| S8 | SSH vs local preparation dispatch in `new_session` | `d56488b` | `19 / 17` | `ssh_remote` and `chats` left the cycle (`new_session` calls `folders::prepare` vs `ssh_remote::prepare_remote`); 9/9 unit tests; 5/5 `ssh_remote.rs` mutants + `s8_always_remote_prepare` killed (`s8_always_local_prepare` was `BROKEN` by warning gate). |
| S9 | `waits_for_person` and `starts_later` to `lico-core 0.0.3` | `db6d627` | `19 / 15` | `transfer -> pending` and `pending -> screentools` cut; `lico-core 0.0.3` receipt: 82 passed (73 unit + 9 contract, 1.57 s, 32.1 MiB); `guitest.sh` 78/78; 4/4 `pending.rs` mutants killed. |
| S10 | `capture_files` leaf out of `screentools` | `75d5797` | `19 / 15` | `computer` and `pane` dropped `screentools` (`capture_files -> pasted` only); `test_selection.py` 48/48, `guitest.sh` 50/50, 5/5 mutations killed. |
| S11 | `client` leaf and `real_screen_cli` out of `cli` / `computer::real` | `4ef85ad` | `16 / 13` | `cli` left the cycle and `memory`/`vdisplay` split off into their own 2-module SCC (`cycles: 3`); `test_selection.py` 48/48, `guitest.sh` 33/33, 4/4 `real_screen_cli.rs` + 3/3 `client.rs` mutants killed. |
| S12 | `vdisplay::info` lookup moved from `memory::annotate` into `parts::Memory` | `4c6f584` | `16 / 12` | `memory` dropped `vdisplay` and the `memory`/`vdisplay` SCC dissolved (`cycles: 2`); lock order `vdisplay::TABLE -> guard -> memory::cache()` preserved; `guitest.sh` 15/15; 5/5 `memory.rs` + 2/2 `parts.rs` (`tests/test_computer_use.py`) mutants killed. |
| S13 | `call_limits` true leaf out of `calls` and `transfer` | `d565602` | `15 / 7` | `create`, `history`, `llm::tool`, `computer`, `screentools`, `pane` dropped `calls`; `pane` left the cycle; `call_limits` has 0 hostd prod edges; `test_selection.py` 48/48, `guitest.sh` 2 + 194 = 196 passed, 9/9 mutants killed. |
| S14 | Version `0.9.72`, this report, plan/milestone docs, release rebuild | `this commit` | `15 / 7` | Version bumped cleanly across 8 files; `test_version_rules.py` passed; release binary rebuilt and verified. |

No compiler warnings were permitted on any commit, no limit or budget was raised, no file exceeds 800 lines, and no behaviour of `lico` changed.

## Graph result: `15` modules and `7` two-way pairs (`6` inside + `1` separate)

The Phase 0 analysis simulation predicted `15` modules and `6` two-way pairs inside the central SCC (against `22` counted in the saved graph snapshot of `0dbb8e8`). On the real `39d924b` tree, `cargo xtask graph` counts two-way pairs across all cycles: `22` inside the main cycle plus `1` separate pair (`login`/`signin`) = `23`.

At `d565602` (S13), `cargo xtask graph` reports:
- `201 modules, 102 nodes, 323 production edges, 151 test-only edges, 1367 use sites`
- `cycles: 2 (the biggest has 15 modules), two-way pairs in them: 7`
  1. Main SCC (`15` modules, `6` two-way pairs inside): `call_room`, `calls`, `computer`, `create`, `folders`, `history`, `input`, `llm`, `mention`, `new_session`, `notify`, `pending`, `screentools`, `tools`, `transfer`.
  2. Separate SCC (`2` modules, `1` two-way pair): `login`, `signin`.

The simulation target for group A (`15` modules and `6` pairs in the main cycle) is therefore met cleanly; `login`/`signin` stays tracked in `TWO_WAY_PAIRS = 7` until P12.

## Deviations from the initial plan and honest gaps

1. **S6 (`native_entries`):** Instead of moving `entries` and `counted` into `chats`, they were placed in `native_entries` above `native` and `chats` (used only by `parts`), cutting the same `native -> chats` edge without putting account-listing logic into `chats`.
2. **S8 (`new_session` dispatch):** `fsview` had already left the cycle in S2 (`folder_check`). Dispatching `folders::prepare` vs `ssh_remote::prepare_remote` in `new_session` removed `ssh_remote -> folders` cleanly, moving both `ssh_remote` and `chats` out of the cycle (`21 -> 19`). One of the two `mutate_rs_py.py` mutants (`s8_always_local_prepare`) was marked `BROKEN` by the gate's warning check because bypassing `ssh_remote::prepare_remote` made it unused; `s8_always_remote_prepare` and all 5 `ssh_remote.rs` unit mutants were `KILLED`.
3. **S11 (`19/15 -> 16/13` intermediate state):** Extracting `client` and `real_screen_cli` immediately cut `cli` out and detached `memory` + `vdisplay` into their own 2-module SCC (`16 / 13`, `cycles: 3`) one step before S12 dissolved it (`16 / 12`, `cycles: 2`).
4. **Gate IO waits:** Under external `/data` IO spikes (`test_size_ratchet.py` tripped its 15 s budget at `48.9 s` under `avg10=35.41` during the first S12 attempt), running `chain.sh` with `QUIET_IO=8` waited for IO to settle below `8` before running the chunked suite, keeping all limits intact.

## Acceptance

| Plan criterion | Result |
|---|---|
| Biggest cycle `<= 15` modules and pairs `<= 6` (or explained) | `15` modules; `6` pairs in main cycle + `1` separate `login`/`signin` pair = `7` (`cargo xtask graph` total) |
| Every moved test passes unchanged (with direct unit tests added before/alongside moves) | yes |
| No behaviour of the program changed | yes |
| No file over 800 lines, no lint suppressed, no gate limit raised | yes |
| Release binary rebuilt cleanly (`lico 0.9.72`) and clean-clone acceptance green | verified in S14 |

## Not done, said as it is

- **Group B, Group C, and duplicated helpers (M28-P11 to P15):** the four `Part` methods (`P11`), the splits of `calls`, `mention`, `transfer`, and the `login`/`signin` pair (`P12`), component splits of remaining host modules (`P13`-`P15`), and unifying the four file-stamp readers noted in P09.
- **Release binary size choices (from M28-P08):** runtime/size trade-offs of `codegen-units = 1` / `opt-level = "s"` remain unchosen.
- **Open UI / backlog items:** Projects / terminal icon placement and open decision cards (`OD-226`, `OD-227`).
