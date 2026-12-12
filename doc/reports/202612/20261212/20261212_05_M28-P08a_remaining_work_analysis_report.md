# M28-P08a Analysis Report: What Remains Of The Module Refactor, Measured And Read From The Code

- Status: done (analysis only; no code changed)
- Version: 1.0.1 (the two cold runs added as section 7; 1.0.0 named them as still running)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: [the closing report of P08](20261212_04_M28-P08_host_tests_and_close_report.md) (which this report corrects in three places)
- Tree: `0dbb8e8` (lico 0.9.70), clean
- Asked by the owner (2026-12-12): do not leave the open items as known limits; analyse them precisely, with sub-agents where it helps

## How this was made

Six analysts read the code in parallel, each with a written brief, read-only (no tracked file changed, no build except one analyst's timing runs in a target folder of its own): three designed the cuts of the cycle (one Opus at medium effort for the cluster around `calls`, two Sonnet at high effort for the clusters around `pending` and around the screen and folder modules), one classified all 92 modules of the host (Haiku at maximum effort), one analysed the test gate under load and one the selection of tests (Sonnet at high effort). Their full texts, scripts and raw data are in the private scratch folder of the day (`00006_m28_remaining_analysis`). What is in this report was checked by the lead: the claims marked **verified** were reproduced by hand or by a script of the lead; the others are an analyst's reading (SEEN with file and line in their text) or a proposal, and are marked so.

## Corrections of the P08 report

| The P08 report says | What is true | How it was checked |
|---|---|---|
| "A change of `lico-core` selects the whole host suite" | **False for the Rust tests.** The selection gives the cargo filter `unified::`, which matches none of the 854 host tests; the gate fails a filtered run in which no test ran (`suite.py`, `selected_nothing`). So a commit that changes only `components/core` is refused by construction. It fails closed (nothing passes untested), and no such commit was made since P07f, which is why it was not seen. The assertion of `tests/test_selection.py` checks the name of the filter, not that it selects a test. | verified: `testmap.select` on `components/core/src/session.rs` gives `cargo = {'unified::'}`; the analyst ran the test binary with that filter: 0 passed, 854 filtered out |
| "a selection map by use site is a rewrite of about 1,000 use sites" | 433 use sites in 62 of 94 host modules, and 14 in the window. No rewrite is needed: the scan can read the re-export list of the host's root (about 25 lines of `testmap.py`, proposed). | analyst's count by script; the 25 lines are an estimate |
| "The cold run of everything was not measured again as one number" | By the records it is **not inside 180 s**: the last recorded seconds of the 202 Python test files sum to about 1,025 s, about 250 s on four workers before the Rust runs. The whole suite has been run in six chunks for that reason. Two cold runs (temporary files on NVMe, then on the HDD) are being measured; see "Measures still running". | the sum is the analyst's from the receipts; the chunk estimates of the hook logs agree (six chunks of about 204 s of test time each) |

## 1. Where the host stands (all 92 top-level modules classified)

48,888 lines and 854 tests are still in the host library. Read module by module (the analyst's table has one row per module with file and line):

| Class | Modules | Lines | Tests | What it means for the goal |
|---|---|---|---|---|
| In the cycle | 31 | 25,494 | 416 | cannot move before the cycle is cut (section 2) |
| Above the cycle | 15 | 11,542 | 191 | commands, the socket server, the start; `ipc` alone is 6,675 lines and 140 tests |
| **A leaf today** | **27** | **7,293** | **149** | names no other host module: could be a component now, the cycle does not hold it |
| Glue of a component | 6 | 2,582 | 45 | the host's own side of a port; stays |
| Below the cycle, not a leaf | 5 | 813 | 6 | follows the leaves it names |
| Test-only | 8 | 1,164 | 47 | |

So the milestone's first "done when" line (every module group is a component, or is shown by a measure to be better left) is open for **73 modules** (31 + 15 + 27), not only for the 22 pairs the P08 report listed.

The leaves, largest first: `board_ops` 724, `helper` 697, `ssh` 667, `guard` 586, `dbus` 453, `mcp_stdio` 445, `offered_probe` 430, `clipwrite` 411, `held` 409, `quota` 366, `slash` 292, `tokens` 281, `board_cli` 254, `http` 186, `terminal_cli` 152, `browser_cli` 142, `account_issue` 114, `creds` 106, `testgate` 97, `continue_cli` 85, `ident` 77, `login_cli` 72, `settings_cli` 70, `broker` 53, `choices_cli` 53, `find_cli` 39, `tools_sessions` 32. Nine are command fronts of 39 to 254 lines: whether each is a component or one group, or stays in the host, is a choice to make by a measure, not by rule. Several leaves keep process-wide state (`guard`, `quota`, `tokens`, `slash`, `offered_probe`): a move carries the state with it. `ident` carries a build step (`build.rs`) and is named by the window.

The class of a module was assigned by Haiku from the graph table and the top of each file; the lead checked the totals against the graph (92 modules, 31 in the cycle, the layers) and a sample of rows, not every row.

## 2. The cycle of 31 modules can be cut to nothing (a design, simulated on the graph)

The three analysts found the same thing from three sides: **the pairs are not 22 separate problems.** A few modules hold several unrelated things, and most edges of the cycle name the part that does not belong:

- `calls.rs` is four things (rate limits and card helpers, the dispatch of an approved card, the tool `send`, the delivery of a peer's reply). The dispatch (`perform`, `calls.rs:415`) names `create`, `history`, `screentools`, `computer` and `llm` directly (**verified**), and those name `calls` back only for the rate window and the card line.
- `clipboard` is mostly not the clipboard: `clipboard/settings.rs` (680 lines) is the host's settings file and `open.rs` a safe file open. Seven edges of the cycle into `clipboard` name only those.
- `folders` is five things (the check of a folder, the codec of a registry record, the start of a provider session, the delete and the rename).
- `mention.rs` is two layers (resolving names, lines 1 to 515; routing, 516 to 724).
- `transfer` is the words of a transfer (about 60 use sites) and the operation that delivers one.

The lead put the three proposals into one order and applied them to the saved graph with one script (`combined_scc.py` in the scratch folder; **verified** in the sense that the script was run, see the caveat below):

| Group | Steps | What | Biggest cycle | Two-way pairs |
|---|---|---|---|---|
| | | today | 31 | 22 |
| A. Leaves and moves (no port, the lowest risk) | 13 | `valid_session_id` to the kernel's `wire`; a leaf for the folder check; leaves for the safe open and the PNG header; the settings file as a leaf and `apply_settings` to `admin`; the codec of a registry record as a leaf; two functions moved between `native` and `chats`; `start_provider_session` to its only caller; the helpers of `ssh_remote`; `waits` and `is_tool` to the kernel; a leaf for the capture folders; a leaf for the socket client; `memory::annotate` into its part; a leaf for the rate limits and card lines of `calls` | 15 | 6 |
| B. Four methods of the registry of parts (`Part`) | 4 | what `folders` does at a delete and a rename; the dispatch `perform`; "is the program on the tool connection now" for `transfer`; the notice of `pending` | 6 | 5 |
| C. Splits of the modules that are several things | 4 | a leaf for the deferred peer replies and a module for their delivery; `mention` and `mention_route`; `route_person_input` as a part and `approval_answer` into `pending`; `transfer` split with its three peer hooks as parts | **0** | **0** |

The step that frees most at once is the single call `transfer.rs:232` (`crate::tools::works(to)`, **verified**): `computer`, `create`, `history`, `llm`, `screentools` and `tools` leave the cycle with it once the steps before it are done. The analyst proposed to answer it through the existing `offers_tool`; the lead's reading is that this is not the same question (`works` says the program has joined the tool connection now, `offers_tool` says a tool is offered to a session), so it needs an arm or a method of its own. The second small cycle, `login` and `signin`, goes by moving one function (`ask_signed_in`, which has no direct test today) into `signin`.

Where the analysts differ from the graph tool's "best cut" of 25 edges: in several places the tool cuts the edge that points down to the lower module (for example `calls->mention`, `chats->native` with 11 uses, `screentools->pending` with 14); the designs cut the other direction, which is the upward one and has fewer uses.

**Caveat, said plainly.** The simulation removes an edge when an analyst read that all its uses go away with the move; new edges that a move creates were modelled only for the splits. It shows that the plan is consistent, not that every step works: each step has to be confirmed by the graph tool on the real code, as in P07. Risks the analysts named: a lock held across a call that becomes a part (the accounts lock across ssh calls), the order in which the parts answer at a delete, a trait method with too many arguments (argument structs, not a lint suppression), `pending.rs` at 715 lines (its tests move out first), and tests that replace the parts and would now get a different answer.

**Components after the cut** (proposed, sizes estimated): `capture` (641 production lines, no port needed), the host settings store (about 670), `handoff` with `inbox_read` (about 760), `clipboard` (about 950 after the settings leave), `pasted` with `input`, `pending`, `transfer`, `mcp`, `llm` (a port to ask the person and to run ssh), `fsview` (one port), and `chats` (3,383 lines, about five ports). `native`, `registry`, `cli` and `pane` are said to stay host modules, with reasons in the analyst's text.

## 3. The selection of tests

- **The defect above** (a kernel-only commit is refused) is the first thing to fix. Fix proposed: the scan reads `pub use lico_core::{...}` of the host's root, so that a change of the kernel selects the host modules that name it (667 of the 854 host tests, and the window's, which names the kernel in 8 files), with a test that the filters of a kernel change match at least one test of the real test binary.
- **For all 37 components the Rust selection is exact**: the component and its direct dependents, and the host modules that name the crate (analyst's script over one source file of each).
- **The Python selection is wide and is where the time is.** 27 of the 37 components select 180 to 186 of the 202 Python test files (last recorded seconds: 988 of 1,025 s), because every file that starts the executable has the area `host` and almost every host module has it too. No map by module can say that a test of the executable does not reach a given module; a narrower Python selection would need a measured link from test file to module (coverage of the executable per test file), a new tool.
- **Seven components select too little, not too much**: `cdp`, `cdp-fake`, `llm-http`, `proxy`, `sandbox`, `toolloop` and `ws` are linked into the executable through other components, and a change of one of them runs none of the Python tests that start the executable (3 guard files only). That is "direct users only" read literally; whether it is wanted is a decision.

## 4. The gate under load

- **Every limit is wall time** (per test 15 s, a component 30 or 60 s, the suite 180 s, the hook 300 s) or memory. Nothing measures CPU time, so every limit is exactly as sensitive to other users as the machine is. The hook's 300 s includes both builds. A killed run keeps no progress (receipts are written at the end). The history of the heavy lane has 450 hook-style runs since 2026-12-10, 19 of them timeouts; successful runs have a median of 42 s.
- **A large part of the cost is the disk, not computation (verified).** `lico-board` opens SQLite with `synchronous=FULL` (`components/board/src/db.rs:26`), so every test waits for the disk. The temporary folder of a test job follows `TMPDIR` (`suite.py`), which in an agent session is on the rotational HDD and in a person's shell is not. The lead's own run of the same eight tests of `lico-board` (one test binary, one thread): **1.21 s with the temporary folder on NVMe, 25.03 s on the HDD, CPU time 0.08 to 0.10 s both ways** (taken while the I/O pressure of the machine was about 40%, so the ratio is of a loaded disk). The analyst measured the same for `lico-pages` (0.7 s against 61.1 s, also under load) and found the same pattern (`sync_all` on a save) in `bots`, `search`, `archive` and others. The receipt of `lico-board` (29.97 s against a budget of 60 s) is therefore a figure of the HDD.
- **The nine budgets of 60 s** have no recorded reason; by today's receipts all nine fit the default 30 s, `lico-board` by 0.03 s on the HDD and by a wide margin on NVMe.
- **Load-sensitive tests** (pattern scans, not a review of each): 79 upper bounds on elapsed time and 66 short read timeouts in the Rust tests, about 8 upper bounds in the Python tests, and one shared `wait_for` with a fixed 10 s used at 1,843 call sites. Failures that were load and not code are in the retained logs (`lico-board` "the change did not end the wait: 11.9 s", a 60 ms guard of `lico-records`, the speed test of `llm discover`).
- **Options (proposed; none raises a limit or skips a test):** (A) the temporary folder of a gate job on NVMe, or the disk sync as a seam of the stores that tests turn off except where durability is the thing tested; (F) a receipt per finished file, so that a killed run keeps its progress; (D) the worst timing tests made deterministic (an event in place of a sleep, a given clock); (E) the slow tests of `lico-board` split; (G) the thread count of component runs fixed; (B) a verdict "machine busy, not judged" from the pressure figures; (C) CPU time recorded beside wall time. B and C change what a red result means and A1 changes where temporary files live (the machine's rule puts them under the data volume, with Rust builds as the one exception): **these three need the owner's word.**

## 5. Small items

- **The three dead-code warnings are test helpers defined in production code (verified):** `encode_target` (`create.rs:107`) is used only by `create/tests.rs` (production uses `encode_target_with`); `luminance` and `contrast` (`sidebar_tabs.rs:29`, `:38`) only by the tests of that file. Moving them into the test modules removes the warnings with no change of behaviour.
- **The middle dot (U+00B7) is in existing program text**: the title of a call (`mention.rs:580`) and the help text of the call rooms. The machine's rule forbids it in new or edited text; replacing it changes what a person sees, so it is a change of behaviour with its own commit and the owner's word. A move keeps the bytes.
- **The build profile**: the P08 table has sizes only. A run-time measure of the four variants (the same commands on the same synthetic data, CPU time and wall, on a quiet machine) is not done yet; candidates are the word search over a synthetic corpus (index build and query), the reader of a compressed record, the start of the host to its first answer, and the idle memory of the host and the window.

## 6. A proposed order of work (for the owner's decision)

| Phase | What | Why here |
|---|---|---|
| P09 | The gate tells the truth: the selection defect fixed with its test; the temporary folder or the sync seam (after the owner's word); a receipt per finished file; the three test helpers moved; the nine budgets looked at again on the faster disk | cheap, and every later phase commits through this gate |
| P10 | The cycle, group A (13 leaves and moves): 31 to 15 modules | no port, lowest risk, each step checked by the graph tool |
| P11 | The cycle, group B (4 methods of `Part`): 15 to 6 | one kernel version each time a method is added |
| P12 | The cycle, group C (the splits of `calls`, `mention`, `transfer`) and `login`/`signin`: no cycle left | the only steps that reshape modules |
| P13 | The 27 leaves: components where a measure says so (grouped, not 27 crates), the command fronts decided as a group | independent of the cycle; could also run before P10 |
| P14 | The freed modules as components, smallest first (`capture`, the settings store, `handoff`, `clipboard`, ...), `chats` last | needs P10 to P12 |
| P15 | The top (`ipc`, 6,675 lines and 140 tests): what of it is the host's own logic | last, it names everything |
| Close | One cold run of everything against 180 s, the build profile with a run-time measure, the milestone's four lines checked again | |

## 7. Two cold runs of everything (measured, added in 1.0.1)

Both runs are `suite run --cold` (receipts ignored) on four workers: 950 Python tests in 202 files, the Rust tests of the host and the window, the tools' tests and the 37 component jobs. A script waited for a quiet machine before each (I/O pressure below 8, CPU pressure below 15); the machine did not stay quiet.

| | Run 1: job temporary folder on NVMe | Run 2: on the HDD |
|---|---|---|
| Machine at the start / load average at the end | I/O 2, CPU 0 / 53.1 | I/O 0, CPU 14 / 18.7 |
| Wall time of the run | **442.7 s** (and 77.5 s of test build before it) | **435.8 s** (the test build was fresh, 0.3 s) |
| Peak memory, all workers together | 994.5 MiB (the test build before it 1,396.8 MiB) | 908.7 MiB |
| Sum of the wall time of the 950 Python tests | 1,296.8 s | 1,325.7 s (1,119.4 s without the one test of 206.3 s) |
| Python tests failed | 8 | 2 |
| Rust tests failed | 1 (`lico-terminal`) | 3 (1 of the window, 2 of `lico-terminal`) |
| Tests over their 15 s | none | 1 (206.3 s) |
| Guard | "the cold run took 443 s, the limit is 180 s" | the same with 436 s, and the test over budget |

What these two runs say, and what they do not:

- **The cold run of everything does not fit 180 s, and not because of the disk.** The Python tests alone are about 1,300 s of wall time; on four workers that is at least 325 s with perfect packing. The 180 s line of the milestone's goal is met today only through receipts and chunks, never by one cold run. The estimate of version 1.0.0 (about 1,025 s from recorded times) was low.
- **The two runs do not measure the disk.** The foreign load differed (the first run ended at a load average of 53), and for the 949 tests both runs share the run on NVMe was the slower one in sum (1,295.8 s against 1,119.4 s). The statement about the disk rests on the measures of one binary in section 4 and on the one below, not on these runs.
- **No test failed in both runs.** Run 1: `test_directories_menu` (a second archive waits), `test_terminal_tab` (copy, paste, scroll), `test_peer_reply_copy_and_dir_nav`, `test_collapsible_tools_and_create_tab`, `test_two_tabs_home_chats` (all five "condition not reached", the shared wait of 10 s), `test_llm_discover_speed` (median 400 ms against a bound of 300 ms), `test_agy_scroll_rows_window` (the page above was not read at once), `test_unicode_clients[a2]`, and in `lico-terminal` "the reader is still there just after the end". Run 2: `test_call_rooms_and_mentions`, `test_session_comms_and_ux_fixes`, and the three Rust tests below. All of them pass in the commit gate's ordinary runs. Of the fourteen failures three are the path length (next item); the other eleven moved between two runs of one tree, which points to timing under load and is not a proof for each of them (they were not examined one by one). One is not a timeout at all: **`test_unicode_clients[a2]` lost two characters of a Hebrew word** (four letters typed, two arrived); a race of the input path under load is not excluded and was not examined.
- **Three failures of run 2 come from the length of the temporary path, not from the disk (reproduced).** The folder this measure used made the job folder 60 characters long. (1) Two tests of `lico-terminal` (`components/terminal/src/tests.rs:336` and `:395`) compare the first line of the screen with the folder's path; the terminal is 80 columns wide, and the two tests **fail every time when the temporary root is 59 or 60 characters (a folder path of 79 or 80) and pass every time when it is 40** (run twice each, one binary, a quiet machine). (2) A test of the window builds a socket path in the temporary folder (`src/host/gui/src/gui/update_tests.rs:20`) and failed with "path must be shorter than SUN_LEN". With the temporary root an agent session has by default (27 characters, a job folder of 45) all three pass. So three tests depend on how long the temporary root is: a limit on where OD-225 A may put the job folders (a short root), and three tests to make independent of it.
- **One test shows the disk effect outside the stores.** `test_selection.py::test_a_run_measures_with_one_tree_and_one_sampler_started_before_the_build` runs the suite runner on one small test file (no build, no store, no `fsync` in the Python code). It took 1.0 s in run 1, **206.3 s in run 2**, and 132.6 s in a chunk run of P08. Alone on a quiet machine: 7.6 and 9.0 s with the temporary folder on the HDD, 2.9 s for the whole `pytest` call with it on NVMe; the profile shows the difference as the wait for the nested `pytest` process. So a job that only creates a few files in its temporary folder is several times slower on the HDD when the machine is quiet and two orders of magnitude slower under I/O pressure. A seam that turns the disk sync of the stores off (OD-225 B) would not reach this test; the job folder on NVMe (OD-225 A) does.

## Not verified

- The class of every one of the 92 modules (totals and a sample were checked).
- That each proposed cut removes every use of its edge, and the sizes of new files and tests (estimates).
- The analyst's timings were taken at a load average of 57 to 76; the lead's own timing at an I/O pressure of about 40%. The direction is certain (CPU time equal, wall time different by the disk); the ratios are not quiet-machine figures.
- The counts of load-sensitive tests come from pattern scans.
- Which Python tests reach the modules that would be split.
- Why `test_unicode_clients[a2]` lost two characters in the first cold run (seen once, not reproduced, not examined).
- The two cold runs were taken under foreign load that differed between them; neither is a quiet-machine figure.
