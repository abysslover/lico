# lico-offered 0.0.6: the specification

**Purpose.** Say what a live session of Claude, Codex or agy offers for its model and its effort, from the three shapes the programs answer in, as one shape with caps and a rule for every text; check a choice before anything is sent; and keep the places where the answer of a program to a request of a switch is waited for, with the token that tells the reader thread of the program whose answer it is. It owns no process, session, socket or setting: the host runs the programs and keeps the choice.

The code is the host's `offered` module (`M25-P14`), moved without a change of behaviour (M28-P06f). Only two things changed: nine helpers that nobody outside used (`MAX_EFFORTS`, `MAX_TEXT`, `WAIT`, `LEVELS`, `CLAUDE_LIVE`, `level_ok`, `clean`, `sorted`, `agy_now`) are private, and `waiting` (a check for tests) is behind the feature `testing`.

## Public API

| Name | Meaning |
|---|---|
| `struct Model { id, name, efforts }` | One model: the id the program takes, a name to show, the levels it takes (weakest first; empty: none to choose). |
| `struct Offered { ready, models, model, effort, said }` | What a program says: the list, whether it was said, what it runs on now, and `said`. |
| `struct Said { commands, ultracode, defaults }` | What a program says of itself beside its models: its commands and skills, whether Ultracode is on (none: not offered), and the effort each model takes when none is chosen. |
| `struct Command { insert, about, hint }`, `MAX_COMMANDS = 200` | One command or skill: the word that is written, what it does, the words after it. The most of them. |
| `commands_of_claude(&Value)`, `commands_of_agy(&Value)`, `skills_of_codex(&Value) -> Vec<Command>` | The commands in the answer to `initialize`, in the update `available_commands_update`, and the skills that are on in the answer to `skills/list` (`$name`). |
| `defaults_of_codex(&Value) -> Vec<(String, String)>`, `Said::default_of(model) -> Option<String>` | The effort each model takes by itself, and the one of a model. |
| `settings_of_claude(&Value) -> (Option<String>, Option<bool>)` | The effort and Ultracode in the answer to `get_settings`. |
| `Goal { .. }` (`carried`, `handed`), `goal_word(&str)`, `commands_of_codex(..)`, `persistent_models(..)`, `PERSISTENT` | The goal of a Codex conversation (its state, its words, its text for the record), what a line of the person asks of it, the commands the host offers for Codex, and the models with the effort `persistent`. |
| `struct Waits { model, effort, ultracode, planner, executor }`, `unless_now(asked, now)` | A choice made while a turn runs: `choose` puts the later one in the place of the earlier one and takes away the one the session has, `done` lets go of what was carried out, `entry` and `of_entry` are its words. |
| `DEFAULT = "default"` | The model of Claude that takes the choice away (the program's own). |
| `MAX_MODELS = 64` | The most models a list may have. |
| `TOKEN = "lico-opt-"` | The start of every token of a request. |
| `id_ok(&str) -> bool` | The rule of a model name of `session.create`: at most 60 bytes, first a letter or a digit, then letters, digits, dot, underscore and dash. |
| `union(&[Model]) -> Vec<String>` | The levels any of the models takes, in order of strength, without a repeat, at most 8. |
| `from_claude(aliases, levels) -> Vec<Model>` | `default` and the aliases of the program's help, each with the live levels of its help (`low`, `medium`, `high`, `xhigh`, `max`). |
| `from_claude_init(&Value) -> Vec<Model>` | The `models` of the answer to the program's `initialize`; `default` first, always. |
| `from_claude_reply(&Value, ticket) -> Vec<Model>` | The same, only when the answer is a success to the question `ticket` asked; empty for any other. |
| `from_codex(&Value) -> Vec<Model>` | The `data` of the answer to `model/list`: the models that are not hidden, with the efforts each says it supports. |
| `from_agy(&Value) -> Offered` | The families and levels of the answer to `session/new`, and what the program runs on now. |
| `agy_switched(&mut Offered, what, value, &Value)` | What agy runs on after the answer to a switch. |
| `agy_model_id(&Offered) -> Option<String>` | The id of the model agy runs on, as its own `currentModelId` says it (`<family>-<level>`, or the family alone). |
| `check(claude, &[Model], current, model, effort) -> Result<(), &'static str>` | A choice, before anything is sent: `bad_request` (no choice or a wrong shape) or `option_unavailable` (right shape, not offered). |
| `check_new(&[Model], model, effort) -> Result<(), &'static str>` | The same for a conversation of Codex that is begun: with an empty list (the program did not say in time) only the shape of the names is looked at. |
| `waiter() -> (String, Receiver<Result<Value, String>>)` | A token for a request and the place its answer will be put. |
| `answer(token, Result<Value, String>) -> bool` | The answer of a program to the request with this token; false when nobody waits for it. |
| `wait(token, &Receiver)` and `wait_for(token, &Receiver, Duration)` | Wait for the answer (10 s, or the caller's limit); the token is forgotten either way. |
| `forget(token)` | A request that could not be sent: nobody will answer it. |
| `waiting(token) -> bool` | Only with the feature `testing`: whether a request still has a place for its answer. |
| `roles::FILE`, `roles::MAX_FILE` | The settings file of agy under the home it runs in (`.gemini/antigravity-cli/settings.json`), and the size (1 MiB) above which a file is not the settings. |
| `roles::values(&[Model]) -> Vec<String>` | What a role of agy's Orchestrator may be set to: every model that is not an Orchestrator with each of its levels (`<model>-<level>`), or alone when it has none. |
| `roles::check(&[Model], Option<&str>) -> Result<(), &'static str>` | A request for a role: `default` or one of `values`; `bad_request` (a wrong shape) or `option_unavailable` (not offered). |
| `roles::read(&str) -> (Option<String>, Option<String>)` | The planner and the executor a settings text names, cleaned to show; None for a role it does not name. |
| `roles::merged(&str, planner, executor) -> Result<String, &'static str>` | The settings text with the roles changed and every other key kept; `default` takes the key of a role away. |

The public names are exactly the ones above.

## Invariants

- **I1** A text that comes from a program is never trusted: an id keeps the rule of `id_ok`, a name keeps letters, digits, spaces and a few marks and at most 60 characters (what a program puts beyond that is dropped), a level is lower-case letters only and at most 16, a list has at most 64 models and a model at most 8 efforts.
- **I2** A list has no repeated id; an id that breaks the rule is dropped; a name that is empty is the id.
- **I3** Claude's list always starts with `default`, with the levels any model takes; only the live levels (`low` to `max`) are kept. A model that says it takes no effort has none.
- **I4** Codex's list has no hidden model; its efforts are sorted by strength and the unknown levels follow in the order they came in.
- **I5** agy's families take their levels from the ids that the program lists (`<family>-<level>`); a family that is itself an id has none to choose; with no `model` option the answer offers nothing and is not `ready`.
- **I6** `check` takes any model name of the rule for Claude and only the listed ones for the others; an effort is checked against the model it is for (the new one when a model is chosen too, else the current one; with no model known, Claude's first and the others' union).
- **I7** The answer reaches the one that waits for its token once; a second answer to the same token, or an answer to a token that was forgotten or timed out, finds nobody. The words of a refusal are cleaned before they arrive. No two tokens are the same in one process; each starts with `TOKEN`.
- **I8** `wait` and `wait_for` end with `the program did not answer` when nothing comes in time, and the token is forgotten at that moment.
- **I9** A role of agy's Orchestrator is never an Orchestrator, and only a value that can be asked for (`id_ok`) is listed. `merged` changes the two keys `orchestrator.planner` and `orchestrator.executor` and nothing else: a role that is not asked for and every other key keep their value, the entry `orchestrator` goes when its last key goes, and a text that is not an object of settings (or whose `orchestrator` is not an object) is refused with `option_unavailable`, so that it is never written over. What `read` returns is a text to show (the program itself writes a label there), never an id to send.

## Errors

None cross the boundary as a type: `check` answers with the host's own words (`bad_request`, `option_unavailable`), a waiter with the program's cleaned words or `the program did not answer`.

## Dependencies

`serde_json` (the values the programs answer in) and the standard library. No other component; nothing of the host. `external = []`: no program is started, the tests give the shapes as values.

## Versioning

A change of a rule of a text, of a cap, of what a list holds for a shape, of the words of an error or of the token is a new version. The host pins `=0.0.4` (the path dependency and the receipt). 0.0.2: the module `roles` is added (the two roles of agy's Orchestrator, M31-P07); nothing that was there changed.

## Tests

Unit tests (`src/tests.rs`, 29): the rules of a level and of a name, the sorting, the lists of Claude (help and `initialize`), Codex and agy with the shapes the programs answered, the choices, the switches of agy and the waiters. The contract (`tests/contract.rs`, 11), through the public names only: the id rule, one list of each program, the caps (64 models, 8 efforts), the check (and the levels Claude takes when no model of the list is known), the switches of agy, the waiters with a second thread as the reader of the program (one answer, the first stands; the token is `lico-opt-` and a number; no answer leaves nothing behind). The one test that keeps the rule of the host's `valid_model` and the protocol's rule together is the host's own (`folders`), against the shared table of model names.

## Changes

0.0.6: `Goal` keeps its whole objective (4,000 characters) beside the short one that is shown; `carried` is what a new thread of Codex is given, `handed` what another build of the host is given (M33-P40).

0.0.5: `Waits` (a choice that waits for the end of a turn: `choose`, `done`, `entry`, `of_entry`) and `unless_now` (M33-P05).

0.0.4: `Goal` (the goal of a Codex conversation in the shape of `thread/goal`, cleaned and capped, with the words said of it) and `Said.goal`; `goal_word`, what a line that begins with `/goal`, `/persistent` or `/persistence` asks for; `persistent_models`, the models that offer the effort `persistent`; `commands_of_codex`, the commands the host itself carries out for Codex (M31-P13).

0.0.3: `Said` (commands and skills, Ultracode, the effort a model of Codex takes by itself) and its readers `commands_of_claude`, `commands_of_agy`, `skills_of_codex`, `defaults_of_codex`, `settings_of_claude`; the level `ultra`; `max` is a live level of Claude (measured with 2.1.358); `check_new`: a choice for a new conversation of Codex, by its shape alone when the program did not say what it has (M31-P07y).
