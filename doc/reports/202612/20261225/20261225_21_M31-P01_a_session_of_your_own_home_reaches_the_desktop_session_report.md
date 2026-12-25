# M31-P01 Report: A session of your own home reaches the desktop session

- Status: done (2026-12-25)
- Version: 1.0.1
- Plan: [M31-P01 plan](../../../plans/202612/20261225/20261225_20_M31-P01_a_session_of_your_own_home_reaches_the_desktop_session_plan.md) (1.0.1)
- Branch: `phase/M31-P01-own-home-session-names`
- Verdict: pending (nothing of the window changed; the logs of the tests and of the trials are the evidence, and the measure inside a real session is owed, see below)
- Published: 2026-12-25, pull request #66, main at 0499a5d4

## What a person sees

Nothing in the window. A Claude Code or Codex session of your own home (`Native`) can now use what the same program can use in a terminal: a tool that reads the keyring, a job started in a user scope, a push over the ssh agent. Before, each of the three failed inside such a session.

## What was asked, and what was found

The owner's word of 2026-12-25: every limit found in the take-over trial is repaired as the next milestone, and nothing is stopped before that. This is the first of them.

The trial of that day (Lico 0.10.24, a throwaway conversation) found that a Claude session of the person's own home held none of `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS` and `SSH_AUTH_SOCK`: the host starts the program with an emptied environment and gives back `PATH`, `LANG` and the home. In that session the keyring bus answered exit 1, a user scope exit 1 and the heavy-job wrapper exit 78, while the same three answered 0 in an agy session of Lico and in a terminal.

## What was built

- **A session with no account is given three more names, when the host has them, unchanged**: the runtime folder of the login, the session bus, the socket of the ssh agent. At the start of Claude Code (`src/host/hostd/src/claude.rs`) and of Codex (`codex.rs`), in the branch that already gave the home. Nothing else of the host's environment is passed.
- **Each program has its own list.** The first cut kept the three names in one constant: in `accounts.rs` it made the change select 187 test files, and in `claude.rs` the guard of the architecture refused it (`the_two_provider_programs_are_outside_the_cycle_of_the_hubs_and_no_module_names_them`: Codex may not name Claude). The two programs already state the rest of their environment each for itself, so the names stand in both lists, and the tests of both pin them. The change selects 19 test files.
- **A session bound to a Lico account gets none of them**, as before: that branch is not touched.
- The `Native` entry is this branch: the host resolves the reserved ids `native-claude` and `native-codex` to no account before a program starts (`new_session.rs`, `resolve_account`).

## The tests

| Test | What it pins |
|---|---|
| `tests/test_claude_adapter.py::test_a_session_of_the_persons_own_home_is_given_the_three_names_of_the_desktop_session_and_one_bound_to_an_account_none_of_them` | the process of a Claude session with no account holds the three names with the host's values; the process of a session bound to an account holds none, and its provider home is under the accounts folder |
| the test of the same name in `tests/test_codex_adapter.py` | the same of Codex |
| `tests/test_provider_isolation.py::test_provider_environment_is_an_allowlist_and_the_workspace_is_private` (changed) | the allowlist of a session with no account is the old five names and the three; the two canaries of the host still reach no program |

The host of each new test is given made-up values under the test's private folder; nothing listens behind them, and no test reaches the real session bus, the real keyring or the real ssh agent. The host of the changed allowlist test inherits the environment of the run, as before: its fake program may hold the three real names and uses none of them.

## The numbers

| Run | What was in the tree | Selected | Result | Time |
|---|---|---|---|---|
| `gate_1.log` | the names as one constant in `accounts.rs`, a parameter added to a helper that 170 test files import | 777 tests in 187 files | 2 failed, 775 passed: the allowlist test that did not yet know the three names, and the test of the next section | 210.7 s, peak 1,196.7 MiB |
| `gate_2.log` | the constant in `claude.rs`, the helper as it was | 115 tests in 19 files | 115 passed; the guard of the architecture refused the constant (Codex named Claude) | 23.5 s, peak 584.2 MiB |
| `gate_3.log` | as committed, with the version and the documents | 122 tests in 22 files | 122 passed, the guard passed, every receipt matches its inputs | 24.2 s, peak 685.2 MiB; 83.4 s with the build of the new version |

The limits of the suite are as they were (180 s, 1,536 MiB); no file is over 800 lines (`claude.rs` 693, `codex.rs` 735).

**Red before** (`red_before.log`): the two new tests against a program built from `main` before this phase (`lico 0.10.23`, commit `81d458b`): 2 failed in 0.51 s, each at the line that asks for the three names (`None` where the host's value is expected). No source was changed for this.

**Not run**: the second condition taken out (the three names also given to a session bound to an account). It needs a program built from a source changed on purpose, which is only built and run inside the cage of the solid measure, and that cage is made for the tests of a component, not for a test of the whole host. The line that pins it is the assertion on the bound session in both tests.

## A test that failed once, and why

In the first gate run of this phase `tests/test_tool_create.py::test_the_card_says_the_model_and_the_effort_of_the_caller_and_the_program_of_the_new_session_is_started_with_them` failed once (`gate_1.log`), and passed alone three times of three.

- **Found**: the test's reader `program_of` looked for the `CWD` line of a program two lines after its `ARGV` line, in a file that every program of the test host writes to. The file of a failing world was kept (`kept_load5_0_*.received.txt`, lines 25 to 28): the `ARGV` of the new program, then a `get_usage` request that the caller's program had just been sent, then the `SESSION` and `CWD` of the new program. From then on the reader answered nothing for good and the test waited out its ten seconds.
- **How it was shown**: the file of the tests as it is, 200 times in eight copies with every core kept busy (`tool_create_pytest_loop.py`, `tool_create_under_load.sh`): 1 failure of 200, the same test, the same place. The same steps alone, 390 times, and with the test before it, 360 times, did not show it (`tool_create_lines.py`): the request to the caller is sent at its own time.
- **It is not of this phase**: the reader read by position before this change, and the program that failed is the simulator, which uses none of the three names.
- **Repaired**: the argument list is still found by the tool file of the session, which no other program is given, and the folder is asked of the system (the link of the process to its folder), not read by position. No wait was added and nothing the test asks was taken out.

## What is owed

- **The measure inside a real session** (acceptance 5). The live host of the owner runs the program it was started with, and it is not restarted by an agent. After the owner starts Lico again, `measure_after.sh` of the scratch folder makes a throwaway conversation, takes it over and asks the three probes.
- **Shown meanwhile, without a session** (`shell_measure.sh`, `shell_measure.log`): the probes in a shell that has exactly what the host gave before (the path, the language, the home) answered keyring bus 1, user scope 1, heavy-job wrapper 78, ssh agent 2 (not reached): the same 1, 1 and 78 the trial read inside the session. With the three names added they answered 0, 0, 0 and 0.
- **A session that runs keeps the environment it was started with**: the owner's own sessions get the names when Lico is started again.

## Files

- Scratch (not tracked): `private/scratch/202612/20261225/00026_m31_p01_own_home_session_names/` (`gate_1.log` to `gate_N.log`, `red_before.sh`, `red_before.log`, the three `tool_create_*` scripts, the kept files of the failing world, `measure_after.sh`).
- The trial that found the limit: `private/scratch/202612/20261225/00025_lico_takes_over_from_orca/`.
