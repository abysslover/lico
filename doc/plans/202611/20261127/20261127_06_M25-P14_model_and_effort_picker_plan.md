# M25-P14 Plan — `/model` And A Right-Click Menu: One Picker For The Model And The Effort Of A Live Session

- Status: in progress (2026-11-27), P14a (the host and the protocol) and P14b (the window) done and local, P14c to do, nothing pushed
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P14-model-picker` from `main` (`19eb3aa`, M25-P13 published as PR #16)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md), the line after `0.9.1`
- The owner's words (2026-11-27): in an `agy` session `/model` was answered as "a regular message"; "근본적으로 모든 agent에서 /model을 누르면 모델 바꾸는 창이 나왔던 것 같긴 한데 이걸 받아서 ui 통합된 ui 형태로 나오면 될 것 같음"; a right-click in the chat should let the person change the model kind and the effort; and, when the plan of P13 had been shown: "이전 내용은 일단 push 를 하고 다음 설명한 내용은 다음 phase로 진행" (P13 was published, this is the next phase). No push of this phase without the owner's word.

## What the owner will be able to do

1. Type `/model` (or `/effort`) in the input of a Claude, Codex or agy session: the window does **not** send it. It opens one window of its own, the same for every agent: the models as cards, the efforts as a row of pictures, the current ones ringed. A click changes it at once, a Back or Esc closes it. Typed with a word (`/model sonnet`) it sets that model when the program offers it, else it opens the window with a sentence.
2. Right-click in the chat of such a session: a small menu with two lines, **Model** and **Effort**, each showing the current value; a line opens the same window.
3. The same window is also in the menu (Session > Model and effort) and it works from the host's protocol and the CLI (`session.choices`, `session.choose`), so the window is not the only way (the control parity of M03).

## Findings (2026-11-27, probes with the installed programs: a private empty home, a minimal environment, no sign-in, no turn)

| Program | What it answers / accepts |
|---|---|
| Claude `2.1.332` (`-p`, stream-json) | control request `initialize` answers `models[]` (`value`, `displayName`, `supportedEffortLevels`: low, medium, high, xhigh, max); **`set_model {model}`** answers `{model: <resolved id>}` (an alias such as `sonnet` works; a bogus name is not checked when signed out; no `model`, `null` and `default` all give the program's own choice); **`apply_flag_settings {settings: {effortLevel}}`** is accepted (`effortLevel: null` clears it) and `get_settings` then reports the effective `effortLevel` (the schema of the setting is low, medium, high, xhigh: **`max` is not live-switchable**; a bogus level such as `turbo` is accepted and dropped silently, so the host must check the level itself). The host already sends control requests (`get_usage`) and restarts a session with `--resume` for `session.mode`. |
| Codex `0.172.0` (`app-server`) | `model/list {limit}` works without a sign-in and answers `data[]` with `id`, `model`, `displayName`, `hidden`, `supportedReasoningEfforts[{reasoningEffort, description}]`, `defaultReasoningEffort`; `turn/start` has `model` and `effort` ("override for this turn and subsequent turns"). |
| agy `1.5.18` (`acp`) | `session/new` answers `models {currentModelId, availableModels[]}` and `configOptions` = `model` (11 families), `thought_level` (low, medium, high, xhigh) and `mode`; **`session/set_config_option {sessionId, configId, value}`** answers the new `configOptions`; `session/set_model {sessionId, modelId}` answers `{}`. The efforts depend on the model: `thought_level` is **absent** for `gpt-oss-120b-medium` and the orchestrator families, `xhigh` is refused for Carbon, and a refusal is `-32602` ("Thinking level ... is not offered for model ..."; "Unknown model ID"). The efforts a family offers are the suffixes of `availableModels` ids (`<family>-<level>`). |

Not checked here (the owner's gate G3, no real turn is run by the lead): that a Claude or Codex turn after a switch really runs on the new model and effort, and that agy keeps the choice across a prompt.

## Finding of 2026-11-27 (the owner's note while P14a was done): the agy Orchestrator has two roles

The owner said that agy has a variant: an `orchestrator` option that sets the kind and the effort of the **main** model and the kind and the effort of the **subagent** model. What the installed program says (agy `1.5.18`; a private empty home, nothing signed in, no turn; the program's own release notes read from its local cache):
- `/model` of the program has an **Orchestrator** row with two roles, **Planner** and **Executor**, each with a model and a thinking effort (Tab moves between them, the arrows change the focused choice); they are saved in `settings.json` under `"orchestrator"` as `planner` and `executor` (the display name with the effort, as in `availableModels`, for example `Gemini 4 Neon (XHigh)`). Picking the same model and effort for both runs a single agent on that model; distinct levels run a plan and then an execution. The notes also say a custom agent has its own `model` field (a tier such as `flash` or `pro`), which is a different thing. This is read as the owner's "main" (Planner) and "subagent" (Executor); the owner may correct the reading.
- **ACP does not offer the two roles.** `session/new` and `session/set_config_option` know only `model`, `thought_level` and `mode`; the Orchestrator families (`Orchestrator (Neon)`, `(Carbon)`, `(Argon)`) are values of `model` and choosing one only removes `thought_level`; the ids `orchestrator`, `planner`, `executor`, `orchestrator_planner` and `orchestrator_executor` are all "Unknown config option" (`-32602`); `agy acp` has no `--settings` flag (the top-level program has); a `settings.json` written before the session (with `model` and `orchestrator`) changes nothing in what `session/new` answers (`gemini-4-neon-high` in both cases, also after the file was changed and a second session opened), so when a running ACP session reads the file is **not known** and cannot be told without a real turn.

## Decisions (the lead's defaults; the owner may change any)

| # | Decision | Why |
|---|---|---|
| D1 | Two new host operations, `session.choices` (what it is on now and what is offered) and `session.choose` (`model` and/or `effort`); the name `session.options` is taken by the New session form, which asks the host what a new session may be started with, the same for every provider; the protocol note is `0.1.19` | one window, one meaning; `session.mode` is the precedent of a live setting changed by the host |
| D2 | A switch is allowed only when the session is idle (no turn running, no approval waiting): otherwise `busy`, as `session.mode` | a model changed under a running turn is not defined for all three programs |
| D3 | **Claude:** the choices are the lists the wizard already has (the program's help: `form.models`, `form.efforts`); the model is switched by `set_model`, the effort by `apply_flag_settings`; the levels offered live are low, medium, high, xhigh (`max` stays a choice made when a session starts, and the window says so by showing it grey); no restart, no new generation | no new startup request for every Claude session; the lists are already tested |
| D4 | **Codex:** the models and their efforts come from one `model/list` asked once after the handshake and kept; a switch keeps `model` and `effort` in the session's settings and every following `turn/start` carries them | the program's own rule ("this turn and subsequent turns") |
| D5 | **agy:** the lists come from `session/new` (`configOptions` and `availableModels`); a model switch is `session/set_config_option` (`model`), an effort switch is `session/set_config_option` (`thought_level`); the efforts of a model are derived from `availableModels`; a switch of model that cannot keep the current effort moves the effort to the program's answer | the two pickers of the owner (model, effort) are exactly the program's two options |
| D6 | **Claude:** the choice is written into the session's settings (`settings.model`, `settings.effort`), so a restart, a rebind or a resume starts with it (`--model`, `--effort`). **Codex and agy:** the choice is kept for the session only (`offered`, runtime), never in the settings: a Codex or agy session made from this one inherits the caller's settings, and the settings of a non-Claude kind must stay empty (`folders::prepare` refuses a model or an effort for them). A restart of the host or of the program returns them to the program's own choice (a gap, told in the guide). Every choice is one line in the transcript (`[model: ...]`, `[effort: ...]`); a refusal of the program is one line with its own words (`[model not changed] ...`) | the choice must be visible in the log, and must not leak into a session of another kind |
| D7 | A local-model session and a terminal session do not have the window: `/model` is sent as the text it is (a terminal: to the program in it; a local model: as a message); the host answers `option_unavailable` for them | the model of a local session is the server's; a terminal is a real program |
| D8 | The window follows the owner's rule of the sign-in screen (P13): the text lines are the model (the dump, the keys), the pictures are painted over a veil; every picture the size of the wizard's; a click = the key that does it; no new host call other than the two operations | one way of drawing screens |
| D9 | The right-click menu is a window of the chat area, with its own small code (the Directories menu of M24-P10 is for that list only) | the two menus have different targets |
| D10 | **agy Orchestrator roles are a later sub-phase, P14d, not P14b or P14c.** P14b and P14c offer what ACP offers (the model, which includes the three Orchestrator rows, and the effort, which an Orchestrator row does not have). P14d adds, for an agy session whose model is an Orchestrator, two more groups in the same window, **Main (Planner)** and **Subagent (Executor)**, each a model and an effort (an effort picture is grey for what the model does not offer, as everywhere); the host writes `orchestrator.planner` and `orchestrator.executor` into the `settings.json` of the home the session runs in. **Default: only for the private home of a Lico agy account; for the person's own home the window shows the two roles read-only and says they are changed in the program's own `/model`** (writing into the person's own `~/.gemini` file is the owner's to allow). **Answered by the owner on 2026-11-27: the settings are changed in the home** (the program reads the home's settings, so that is where a change must be made); Lico keeps each account's settings in its own record and leaves them ready to apply to the home at once, so each account can have its own defaults. P14d therefore stores the choice per account and writes it into the home's `settings.json` (a merge that keeps every other key) when it changes and when a session of that account starts, in the person's own home too when a session runs there; the read-only default above is replaced by this. Whether a running session takes the change, or only the next one, is the owner's gate G3 with the real program; the window says what is known ("applies at the next turn" is **not** claimed until it is seen) | the program has no ACP option for the roles (see the finding above); a file edit is the only way that exists, and it is a person's own configuration file |

## Steps (three commits, each with its own tests, by-hand changed-files run and commit under the hook)

**P14a — the host and the protocol**
1. [x] `choices` module in the host: the pure parts (the lists of each provider cleaned and capped: at most 64 models, at most 8 efforts, names clipped; the efforts of an agy model from `availableModels`; the check of a requested model and effort against the lists), the reply, the errors (`unknown_session`, `session_exited`, `busy`, `bad_request`, `option_unavailable`, `stale_generation` as the other operations).
2. [x] Claude: `set_model` and `apply_flag_settings` control requests and their answers (the reported model is updated from the answer), the settings, the line; the double of the program (`simulator.py`) answers the two requests and records them.
3. [x] Codex: `model/list` after the handshake, the cache, `turn/start` with `model` and `effort`; the double answers `model/list` and records the `turn/start` fields.
4. [x] agy: the cache from `session/new`, `session/set_config_option`, the refusal (-32602) turned into `option_unavailable` with the program's words clipped; the double answers it and refuses as the real program does (xhigh for Carbon, no `thought_level` for a fixed-level model).
5. [x] The protocol note `0.1.19`, the schemas (`lico_protocol/v1.py`), the CLI (`lico session choices`, `lico session choose`), the HTTP route if the parity tests ask for one, the capabilities of the three adapters (the "unsupported" row of agy that said "a model, effort or mode switch" is changed: the model and effort are supported now, the mode switch stays out).
6. [x] Tests: unit tests of the pure parts, host tests per provider with the doubles (idle switch, busy refusal, a bogus choice, the choice kept after a restart, the line in the log), mutation checks.

**P14b — the window**
7. [x] `Step::Options` (the picker): model cards (a tick and the ring on the current), the effort pictures (a new icon of bars: one, two, three, four; `max` is five or the word), grey for what the current model does not offer, a sentence for `busy` and for a session that cannot switch, the dump (`panel.options`) and the keys (Tab, arrows, Enter, Esc).
8. [x] The catch of `/model` and `/effort` at send in an agent session (not in a terminal or a local session), the word form (`/model sonnet`), the menu line (Session > Model and effort), the toolbar is unchanged.
9. [x] Unit tests of the pure parts (the view, the layout, the catch), a real window test with the doubles for the three providers, screenshots looked at, mutation checks.

**P14c — the right-click menu, the guide**
10. [ ] The right-click menu in the chat area of an agent session (Model and Effort, each with the current value; a click or Enter opens the picker; Esc or a click elsewhere closes it; no menu in a terminal, a local session or while another popup is open).
11. [ ] The guide (the picker, the two entries, what is not checked), the CHANGELOG (Unreleased), the milestone row, the index row, the memory notes; the by-hand run and the commit.
12. [ ] The owner's build (`~/bin/lico` rebuilt after each sub-phase) so each part can be seen.

**P14d — the agy Orchestrator roles (after the owner has tried P14b and P14c; needs the owner's word on the person's own home)**
13. [ ] The host reads and writes `orchestrator.planner` and `orchestrator.executor` of the agy home's `settings.json` (a merge that keeps every other key; the name with the effort chosen from `availableModels`; refused when the home is the person's own and the owner has not allowed it), the two operations carry the roles (`session.choices` lists them, `session.choose` takes `planner` and `executor`), the double writes and reads the same file.
14. [ ] The window: the two extra groups for an Orchestrator model, read-only for the person's own home; tests, screenshots, mutation checks; the real program's reading of the change is told as not verified (gate G3).

## Results of P14a (2026-11-27, local, not pushed)

What was built: the two operations `session.choices` and `session.choose` for Claude, Codex and agy (the child module `ipc/choices.rs`, the leaf `offered.rs` with the cleaned lists and the waiter registry, the leaf `choices_cli.rs`, the Claude control requests, the Codex `model/list` and the model and effort on `turn/start`, the agy `session/set_config_option`), the protocol note `0.1.19`, the schemas, the CLI `lico session choices` and `lico session choose`, the capabilities of the three adapters and the three doubles.

| Check | Result |
|---|---|
| Unit tests of the three filters `choices`, `offered`, `agy::` | `98` passed (`86` before the mutation checks added the tests that killed the first survivors) |
| Python host tests (`tests/test_session_choices.py`, listed in `tests/testmap.toml`) | `7` passed: Claude (switch and the choice kept for a restart; busy, ended and not-a-provider refusals), a request of the wrong shape refused at both doors, the command line and its usage table, Codex (the list and the model and effort on every turn), agy (the model, then the level, and a prompt that runs on them; a switch refused in a turn and taken after it) |
| `cargo xtask check`, the two xtask pins, the graph | pass; the module graph has `288` modules and the cycle of the hubs is still `50` (`choices` is a child of `ipc` so it does not join the cycle) |
| Mutation checks | `111` mutants in three rounds: round one `78` (`61` killed, `17` left), round two `24` (`22` killed, `2` left), round three `9` (all killed); every survivor was answered with a test, shown to be dead or equivalent code that was then removed (a cleanup call in the agy fatal path, a second `return` in the Claude control-response branch), or killed by the Python tests; none survives |
| A real defect found by a test | after an agy switch the header lost the level (`gemini-4-carbon` instead of the program's `gemini-4-carbon-low`); `offered::agy_model_id` fixes it |
| Changed-files run by hand, staged tree | four runs: the first was cut at the limit of `300 s` inside the test build before any test ran (`rc=124`, no test red); the second `640` of `641` passed in `194.7 s` and one test timed out in its own wait of `10 s` (`test_agy_peers`, the host's load average was `7` to `14`); the third `640` of `641` in `202.2 s` with another test timed out (`test_host_core`, a socket read) while `test_agy_peers` passed; the fourth ran `test_host_core` alone, `4` passed in `10.3 s`. Each of the two passes alone (`test_agy_peers` `21` of `21`, six at once three times; `test_host_core` `6` of `6`) and each passed in the whole run in which the other failed, so every test has passed on this tree; the cause was not isolated (no run of the base tree was made) and it is told and not claimed |
| Budgets (told, not raised) | the two whole runs took `194.7 s` and `202.2 s`, over the `180 s` figure; the test build peaked at `1,846.9 MiB`, over the bound of `1,536 MiB`; the whole runs peaked at `1,006.7` and `1,079.8 MiB` |

Not verified here (the owner's gate G3): that a real turn after a switch runs on the new model and the new effort in each real program.

Gaps told (the guide says them in P14c):
- The choice of Codex and agy is kept for the session only: a host restart or a program restart returns to the program's own choice (the choice of Claude is in the registry and is used again by `--model` and `--effort`). The step 6 line "the choice kept after a restart" therefore holds for Claude only.
- A resumed agy conversation whose answer carries no `configOptions` offers nothing (`option_unavailable`).
- `max` is not a level that can be switched live for Claude (it is a choice made when a session starts).
- An agy choice still queued when the program stops waits `10 s` and then fails.
- The path where Codex refuses a steer and the host starts a new turn takes its model and effort from the same function as the first path (`chosen`), and has no test of its own.
- `cargo clippy` reports deny-level findings in two files this phase does not touch (`gui/editor/app.rs`, `llm/net.rs`); they are older than this phase.

## Results of P14b (2026-11-27, local, not pushed)

What was built: `/model` and `/effort` (also `/model sonnet`, any case, by id or by name) typed in the chat of a Claude, Codex or agy session are caught at send and open one window (`Step::Choices`, the module `panel/choices_ui.rs`: the state, the keys Tab, the arrows, Enter and the digits 1 to 9 that the row has, the host calls through `spawn_host_call` and `AsyncJob::Choices`, the answer of an older request not taken); the cards of the models and the pictures of the efforts are painted over a veil of the background in the manner of the sign-in pictures (`ui/toolbar/choices_cards.rs`, pages of 12 models, a ring on the card the keys are on, a tick on the one that runs, grey for what the model does not take and for a busy or not-ready session); a new icon `Icon::Level(lit, of)` of one to eight bars; the Session menu line **Model and effort...**; the dump `ui.panel.choices` for the tests. A terminal and a local session get the text as it is. Nothing the window does goes to the agent as text.

| Check | Result |
|---|---|
| Unit tests (filters `choices`, `icons::`, `menu_tests`) | `84` passed on the final tree (the whole `lico` test binary: `277` before the three tests that answered the second round of mutation survivors) |
| Window tests (`tests/test_model_effort_window.py`, listed in `tests/testmap.toml` and in the three simulator sources) | `6` passed with the doubles of Claude, Codex and agy and a terminal: `/model` and a click, digits (`9` is no pick, `3` is the third card), Up and Down, Left and Enter, Tab, `/model Opus`, a word the program does not offer, the menu line starting on the models, a Codex and an agy switch, a terminal that gets `/model` as text |
| Mutation checks | `54` mutants in two rounds: round one `46` killed and `8` left; each of the `8` was answered with a test (a refusal that is only the nine-picture cap, the name of a model that is not its id, a pick while the host call is on its way, the tick, the first hollow bar, a terminal's text that is not caught, an empty effort row that gives the keys back, the menu line's first row), and the second round killed all `8` (seven by a unit test, one by the window test) |
| `cargo clippy` | no finding on a line of this phase; the deny-level findings in `gui/editor/app.rs` and `llm/net.rs` named in P14a are older and unchanged |

Gaps told: the `event.repeat` guard and the ctrl/alt guard of the key handler are not covered by a test (a `KeyEvent` cannot be built in a unit test and the key tool does not repeat); the tick overlaps the top of the tallest bar of an effort picture (the same as the sign-in pictures, left as it is); what a real turn does after a switch is the owner's gate G3.

## Not decided here

- Models and efforts of a **local** session (the server's list): out of scope.
- A "mode" switch for agy (`session/set_config_option` `mode`, plan / accept-edits): the host's own `auto`/`default` stays the only permission choice.
- The effort `max` of Claude as a live switch (it would be a restart with `--resume`; the owner may ask for it later).
- Whether a switch should also apply to the account's defaults: no, it is the session's.

## Housekeeping of the previous phase (done with this plan)

M25-P13 was published on 2026-11-27 (PR #16, `main` `19eb3aa`, the owner's word "push"): its plan, the milestone row and the index row said "in progress / not pushed" and are corrected in the commit of this plan.
