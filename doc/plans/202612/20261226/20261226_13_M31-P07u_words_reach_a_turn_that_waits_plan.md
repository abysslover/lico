# M31-P07u Plan: Words Reach a Turn That Waits

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07u-words-reach-a-turn-that-waits`
- Approved: the owner's words of 2026-12-26: an agent that waits (`swarm_wait`, a background job) must not keep the person's input waiting; the end of the awaited work is an event told to the agent, and what the person writes is delivered on its own
- Updated: 2026-12-26

## Why

An agy session of the owner had asked a question and then waited for its swarm. Its turn stayed open, and the host kept his answer in a queue until that turn would end.

## Measured (the real programs, a stand-in model on this machine, no account)

| Program | Case | Result |
|---|---|---|
| agy 1.6.4 | a second `session/prompt` while background work or a swarm worker keeps the turn open | the model has the words in 0.03 s; the first prompt is answered `end_turn`; the work lives on and its end is told to the agent under the second prompt |
| agy 1.6.4 | the same while a command runs in the foreground | the same; the words are read when the command goes to the background or ends |
| agy 1.6.4 | the same while a permission waits | refused (`-32603`): answer first, then send again |
| agy 1.6.4 | two prompts sent before the first was taken up | both arrive, in any order |
| Claude Code 2.1.358 | a message while a command of 18 s runs | read when the command ended (11 s later) |
| Claude Code 2.1.358 | the same, with the control request `background_tasks` | read 0.13 s later; the command goes on and its end is told to the agent |
| Codex | | the host used `turn/steer` before; no change |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | agy: the person's words are sent into the turn that runs, one after the other, after an open permission is answered, and again when the program refused them | `components/agy/src/tests/joined.rs`, `components/agy/tests/contract.rs`, `tests/test_agy_session.py` |
| S02 | No end of a turn is said when words join it: no notice, no `idle`, the tokens are kept | `src/host/hostd/src/agy/tests.rs` |
| S03 | Claude: when the person writes while a turn runs, its commands go on in the background, also one that begins a moment later | `tests/test_activity.py` |
| S04 | What another session writes joins too, unless the turn already answers a session: each is owed its own answer | `components/calls/src/input.rs` |
| S05 | `lico-driver 0.0.7`, `lico-core 0.0.22`, `lico-calls 0.0.13`, `lico-agy 0.0.8`, `lico 0.10.58` | the gate of what changed |

## Not done

- An answer of another session (`[peer reply from ...]`) still waits for the end of the turn, as before.
- A turn of agy that only waits is shown as working.

## Personal data & security

Nothing new is recorded or sent. No permission is given that was not asked.

## Manual inspection

Restart Lico. In an agy session that waits for its swarm, write a line: the agent answers it, and the swarm goes on. In a Claude session that runs a long command, write a line: `BG: 1` appears and the agent answers.
