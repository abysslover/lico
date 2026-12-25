# M31-P03 Report: A conversation goes on with the model it last ran on

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #70, main at 564c93cd
- Version: 1.0.1
- Plan: [M31-P03 plan](../../../plans/202612/20261225/20261225_28_M31-P03_a_conversation_goes_on_with_the_model_it_last_ran_on_plan.md) (1.0.1)
- Branch: `phase/M31-P03-model-of-a-conversation`
- Verdict: pending (the inspection in the installed program is owed until the owner starts Lico again)

## What a person sees

A Claude Code conversation that is continued in Lico goes on with the model it last ran on. Before, it started with the default model of the home it runs in. A model the person names or chooses stays.

## What was built

- `components/chats/src/chats/model.rs` (new): the model of the last answer of a record, read backwards from its end. `chats::model_of` (public) finds the record of a conversation in the home of an account.
- `src/host/hostd/src/claude.rs`: at the start of the program for a conversation that is taken up again, with no model chosen, the model of the record is given (`--model`). The choice of the session stays none.
- `src/lico_measure/inside.py`: a change of a component that only adds to what other crates can name runs the component's tests and the tests of its area.
- `lico 0.10.29`, `lico-chats 0.0.6`.

## Evidence

Files under `private/scratch/202612/20261225/00030_m31_p03_model_of_a_conversation/`.

| What | Result | File |
|---|---|---|
| The unit test of `model.rs` | passed: the last answer counts; a made-up line, a sub-agent's answer, a name that reads as an option, a line cut short and a text of the person do not; a line longer than a piece; a link is not followed | `gate_1.log` |
| The end-to-end file with the new test | 7 passed, 7.3 s: `--model` of the last answer, a chosen model stays and is offered again, a record that names none gives no model, a conversation of the own home | `targeted_3.log` |
| What the installed Claude Code 2.1.358 says of `--model` | an alias or a model's full name | `claude_help_model.log` |
| The tests of the selection | 3 passed | the gate |
| Gate | 239 tests in 39 files: 238 passed, 1 failed (the record of the solid file `kin.rs`, stale because a unit test was added to its component; measured again, 9 of 9), 35.6 s, peak 938.6 MiB; then 23 tests in 4 files passed, 40 skipped by receipt | `gate_1.log`, `solid_again_1.log`, `gate_2.log` |

## How the check stayed short

The first form of this change put the lookup in the creation of a session (`new_session.rs`) and selected 193 of 214 test files: that module is used by most modules of the host, and the new public function of the component asked every user of the component. The lookup is now where the program is started (`claude.rs`, 9 test files of its own), and a change that only adds to a component's face is selected as a change inside it. The gate ran 39 files.

## Limits

- Claude Code only. Codex is given its model with each turn and what it does at a resume is not measured; that is with the measure of Codex in M31-P07. A conversation kept on another computer starts with the program's default.
- Not measured with the real program and a real model: that the next turn runs on the model given. The tests use the stand-in; the real program says it takes a model's full name. A real turn costs the owner's account and is his inspection.
- The record's model is read at every start of such a session, so a session that the person set back to the default in the picker and that is started again later takes the model of its last answer, which is the model it ran on.
- A record is found through the list of the folder's chats, as the home of a conversation is (M31-P02).
- The record of the solid file `kin.rs` goes stale whenever a test is added anywhere in `lico-chats` (third time in three phases); each time it costs one failed gate and a measure of 12 s. It is not repaired here.
- After the first gate the runner's wrapper stopped 4 processes the job had left; what they are is still not known.
