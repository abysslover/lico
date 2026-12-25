# M31 - Lico Takes The Daily Work Over From Orca

- Status: in_progress
- Version: 1.0.19
- Project: Lico
- Updated: 2026-12-25
- Follows: M30-P25 (`50a71e0d`, `lico 0.10.24`)
- Approved: the owner's words of 2026-12-25 on the readiness report: repairing the limits that were found is the next milestone, and no running session is stopped before it
- Next gate: G3 (owner inspection: his own sessions moved, one at a time, on his word); G4 is done phase by phase with the publication routine

## Goal

Every work session except the development of Lico itself runs in Lico, and Orca keeps only the Lico development sessions. A conversation that was begun in Orca is taken over by Lico and goes on there with nothing missing that the work used: the same home, the same sign-in, the same hooks and skills, the same reach to the desktop session, the model it ran on, and the ways an answer or a message reaches it.

## Why now

The owner named the trouble with Orca on 2026-12-25 (sessions used a moment ago are missing from the left list, dead processes are held, mounts are made and never cleaned) and asked whether Lico is ready to take the work. It was measured the same day with throwaway conversations on `lico 0.10.24`: the take-over itself works, and what the work uses around it does not yet.

## What was measured before the plan (2026-12-25, throwaway conversations, no running session stopped)

| Question | Answer | Kept in (scratch `00025_lico_takes_over_from_orca`) |
|---|---|---|
| Where Orca keeps a Claude conversation | in the person's own Claude home: the Orca profile links its conversations, skills, hooks and plans there; 22 hooks and the same environment names in both settings; the same signed-in account; only `model` differs (`sonnet` there, `opus` in the profile) | read on the day, no file |
| A Claude conversation ended elsewhere, taken over | goes on: 8.1 s, the word of the earlier turn remembered | `claude_1_take_over.turn.json` |
| The same, with no account named on the command line | refused by the program: the session was bound to the default Lico account, whose home does not hold the conversation | `claude_1_take_over_default_account.turn.json` |
| The same, within 180 s of its last write | refused: `chat_running_elsewhere` | `claude_1_take_over.create.json` (kept of the last run only; seen three times) |
| An agy conversation ended elsewhere, taken over | goes on: 23.4 s, the word remembered; the tools `invoke_subagent`, `swarm`, `run_workflow` are there | `agy_1_take_over.turn.json` |
| One swarm worker under the host | wrote its file: 55.1 s, the file on the disk holds the line | `agy_1_swarm.turn.json` |
| Keyring bus, a user scope, the heavy-job wrapper in a Claude session of the host | exit 1, exit 1, exit 78 | `claude_1_services.turn.json` |
| The same three in an agy session of the host, and in an Orca session | exit 0, 0, 0 | `agy_1_services.turn.json`, `baseline_orca_session.txt` |
| The user's hooks in a Claude session of the host | they run: the guard refused the same command it refuses in Orca | `claude_1_services.turn.json` |

Not measured that day: Codex; the click on a card of the window; a conversation as large as the real ones.

## Done when

1. A Claude or Codex session of the person's own home reaches the keyring bus, a user scope and the ssh agent as a session of Orca does; a session bound to a Lico account does not.
2. A conversation whose program has ended is taken over without a wait, and without the person naming the home that holds it; a conversation that a living program still writes is refused as today.
3. A conversation that is taken over goes on with the model it last ran on, unless the person chooses another.
4. An answer to a decision card reaches the Lico session that asked, as it reaches an Orca terminal today.
5. A session of Lico sends a message to another session by its name and gets the answer, by a command that works the same for every program.
6. A session is handed from one program to another in Lico the way the hand-over line does it in Orca.
7. Codex and the click on a card in the window are measured as Claude and agy were, and the planner and the executor of agy's orchestrator can be chosen.
8. The limits hold: no file over 800 lines, the suite budget unchanged, component receipts match, no private path or name in a public file.

## Out of scope

- Adopting a program that still runs: a running program of another terminal is never taken into the host, and nothing is sent into it. Work in flight (workers, background commands) ends with the program that is stopped; the take-over is done at a quiet point.
- Stopping, closing or moving any session of the owner: he names each one.
- An API client, a second agent loop, anything that is not the providers' own programs.
- The skills and tools of other projects that name Orca: this milestone gives Lico what they need; changing them is theirs.

## Phases

| Phase | What | What the owner can inspect | Status |
|---|---|---|---|
| M31-P01 | A session of the person's own home (Claude, Codex) is given the three names of the desktop session that a Terminal tab already gets: the runtime folder, the session bus, the ssh agent | the three probes of the table above answer 0 in a Claude session of the host | built, `lico 0.10.25` ([report](../../../reports/202612/20261225/20261225_21_M31-P01_a_session_of_your_own_home_reaches_the_desktop_session_report.md)); the probes answer 0 in a shell with exactly the names the host gives, and the measure inside a session is owed until the owner starts Lico again |
| M31-P02 | Take-over without the wait and without naming the home: the home that holds the conversation is found, and the write signal alone no longer refuses when no program of another terminal can be its writer | a conversation ended a few seconds ago opens at once; one still written is refused | built, `lico 0.10.26` ([report](../../../reports/202612/20261225/20261225_23_M31-P02_a_conversation_is_taken_over_at_once_and_its_home_is_found_report.md)); a Claude session of another program whose records are in another home (Orca) still holds the later chats of its folder, and reading which home a process uses is the next row. The same rule looks at the processes of agy since `lico 0.10.37` (M31-P02d, found in the owner's use): a conversation a terminal of agy holds is not continued, and one ended a moment ago opens at once (that second half only since `lico 0.10.39`, M31-P02e: until then it stayed refused for 180 s after its last line; and the host itself refuses it, not the window alone, since `lico 0.10.40`, M31-P02f) |
| M31-P02a | The home of a Claude process of another program is read (the owner's answer A to OD-243 of 2026-12-25): two names of the environment of a same-user Claude process in the folder of the conversation, kept in memory only | while a Claude session of Orca runs in a folder, another conversation of that folder ended a moment ago opens in Lico | built, `lico 0.10.27` ([report](../../../reports/202612/20261225/20261225_25_M31-P02a_the_home_of_a_claude_process_of_another_program_is_read_report.md)) |
| M31-P02b | A change inside a component runs the tests of its own area (the owner's word of 2026-12-25 on the speed of this work: a change of a component whose contract stands must not run most of the suite) | `suite select --changed` on a change inside `lico-chats` names 25 of 213 test files, and the gate of such a change is timed | built (`lico 0.10.28`) |
| M31-P02c | A change of one operation of the protocol's schema runs the tests that name that operation (the same word of the owner on the speed of this work) | the schema change of M31-P07 replayed through the rule names 13 test files where it was 105 | built (`lico 0.10.34`) ([report](../../../reports/202612/20261225/20261225_39_M31-P02c_a_change_of_one_operation_of_the_schema_runs_the_tests_that_name_it_report.md)) |
| M31-P03 | The model a conversation last ran on is read from its record and used at the take-over | the strip shows that model after the take-over | built (`lico 0.10.29`): Claude Code; Codex is asked with its measure in M31-P07 |
| M31-P04 | An answer to a decision card reaches the Lico session that asked | a card answered on the dashboard arrives as one line in the session | built (`lico 0.10.30`): the program of a session is told the id of its session (`LICO_SESSION`). The tool that brings the answer, outside this repository, has its way to a session of Lico since the owner's answer A to OD-244 of 2026-12-25 ([report](../../../reports/202612/20261225/20261225_31_M31-P04_the_program_of_a_session_is_told_the_id_of_its_session_report.md)); a real card answered for a real session of his is owed until he starts Lico again |
| M31-P05 | A message to another session by its name, one command for every program | two sessions of different programs exchange a line | built (`lico 0.10.31`): `lico session send NAME --from "$LICO_SESSION" --wait TEXT` prints the answer; a session bound to an account of Lico has no way to the host and cannot use it |
| M31-P06 | The hand-over line: a session goes on in another program, started the way the owner starts it today | a session handed from Claude to agy and back | built (the owner's answer A to OD-245 of 2026-12-25): a separate command of his tools repository, outside this repository, makes a session of the chosen program in Lico in the folder of the project, under the name of the project, and sends the hand-over line as its first turn; tried against a real host of Lico that is private ([report](../../../reports/202612/20261225/20261225_43_M31-P06_a_project_session_is_started_in_lico_with_the_hand_over_line_report.md)). Nothing of Lico changed. His first use with a real program is owed. M31-P06a (`lico 0.10.41`, the owner's words to OD-248): `lico skill list` and `show` read the person's skills in the settings folder of Lico and the project's in `.lico/skills`; the skill `lico` comes with the program |
| M31-P07 | Codex and the click on a card measured; the planner and the executor of agy's orchestrator; the memory of a large agy conversation with the program of today | the figures, and the two models in the strip | built in part (`lico 0.10.32`): the two roles are chosen on the command line and by the protocol, written to the settings of the home the session runs in; the memory of a large agy conversation is measured (200.1 MiB idle, 741.4 MiB after a conversation of 728.9 MiB is resumed). The two roles are in the window `Model and effort` (`lico 0.10.33`, M31-P07b): a row of three cards, Session, Main (Planner), Subagent (Executor). One real turn was read (card OD-247, A; M31-P07c, `lico 0.10.36`): every answer of the main conversation and of the subagent's is recorded under the Orchestrator's own name and no record names the model of a role, so the records of a turn do not say whether the roles are taken, and the sentence of the window says so. The strip of an agy session shows the tokens the program counts (`lico 0.10.38`, M31-P07d, found in the owner's use). Left: the two roles in the strip; Codex and the click on a card with the real programs, and whether a running agy takes the change, need turns on the owner's account. An agy account of Lico runs with the sign-in of the person: the owner chose (card OD-246, A) to leave how agy is started as it is, and the screen of a new agy account and the guide say so (`lico 0.10.35`, M31-P07a) |
| M31-P08 | The owner's own sessions move, one at a time, each on his word | his sessions in Lico, Orca with the Lico development only | not_started |

The order after M31-P01 follows what the first moved sessions need most and may change with what they show.

## When done

(filled at the close)
