# M31-P02a Report: The home of a Claude process of another program is read

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #68, main at 3114e7d0
- Version: 1.0.1
- Plan: [M31-P02a plan](../../../plans/202612/20261225/20261225_24_M31-P02a_the_home_of_a_claude_process_of_another_program_is_read_plan.md) (1.0.0)
- Branch: `phase/M31-P02a-home-of-a-process`
- Approved: OD-243, answer A (2026-12-25)
- Verdict: pending (nothing of the window's look changed; the inspection in the installed program is owed until the owner starts Lico again)

## What a person sees

While a Claude session of another program (Orca) runs in a folder, a conversation of that folder that ended a moment ago opens in Lico at once. Before, every later conversation of the folder was refused while that session ran. A conversation that session holds, also an old one it took up again, is refused, as it should be.

## What was built

- `components/chats/src/chats/held.rs`: `home_in` takes the values of `CLAUDE_CONFIG_DIR` and `HOME` out of an environment and nothing else; `home_of` asks a running process; `of_process` opens the one record of that process in that home.
- `components/chats/src/chats/live.rs`: a `claude` process of the same user in the folder of the chat being judged, with no record in the chat's own home, is asked once; its home is kept in memory while it runs.
- What is read and what is not is the table of the plan; the manual, the CHANGELOG and the position text of the README state it. Nothing of that environment is written anywhere.
- `lico 0.10.27`, `lico-chats 0.0.5` (no signature changed).

## Evidence

| What | Result | File |
|---|---|---|
| Unit tests of the component | 77 passed (75 unit, 2 contract; 1 new) | `gate_1.log` |
| End-to-end file with the new test | 6 passed, 7.0 s | `targeted_3.log` |
| The same file against `lico 0.10.26` | 1 failed (the new test, at `process_in_folder` where `process_has_session` is asked), 5 passed | `red_before.log` |
| Real Claude Code 2.1.358 in a profile home that shares the conversations by a link, `lico 0.10.26` | the conversation left by `/clear` stays refused (`process_in_folder`) | `real_profile_measure_before_1.log` |
| The same with this build | the held one `process_has_session`; the one left free 16.9 s after its last write | `real_profile_measure_after_2.log` |
| Gate | 865 tests in 192 files: 864 passed, 1 failed (the record of the solid file `kin.rs`, stale because a test was added to its component; measured again, 9 of 9); 179.6 s, peak 1,157.4 MiB | `gate_1.log`, `solid_again_1.log` |

The new test gives its fake program a made-up value under another name and checks that no file of the host's state or log holds it, or the home.

The first run of the real measure (`real_profile_measure_after_1_stale_build.log`) started an older build by the script's mistake and is kept.

## Said plainly

- **The gate ran 192 of 212 test files for a change that altered no signature.** The files of this component are not solid, and the selection has no rule for a change that adds a function inside a component: it selects the tests of every module that uses the component. That is the next work, before M31-P03.
- **A sentence of the M31-P02 report was wrong.** It said the processes the heavy-job wrapper stopped after a run were the window and host of failed window tests. This phase's gate had no failed window test and 13 were stopped again. What they are is not known; that report is corrected (1.0.2).

## Limits that stay

- A process whose environment or record cannot be read is told by its folder, as before.
- Codex keeps no such record. A process of another user is not looked at.

## Files

- Scratch (not tracked): `private/scratch/202612/20261225/00028_m31_p02a_home_of_a_process/`.
