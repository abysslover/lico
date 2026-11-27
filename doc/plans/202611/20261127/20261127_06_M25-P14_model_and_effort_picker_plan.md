# M25-P14 Plan — `/model` And A Right-Click Menu: One Picker For The Model And The Effort Of A Live Session

- Status: in progress (2026-11-27), nothing pushed
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P14-model-picker` from `main` (`19eb3aa`, M25-P13 published as PR #16)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md), the line after `0.9.1`
- The owner's words (2026-11-27): in an `agy` session `/model` was answered as "a regular message"; "근본적으로 모든 agent에서 /model을 누르면 모델 바꾸는 창이 나왔던 것 같긴 한데 이걸 받아서 ui 통합된 ui 형태로 나오면 될 것 같음"; a right-click in the chat should let the person change the model kind and the effort; and, when the plan of P13 had been shown: "이전 내용은 일단 push 를 하고 다음 설명한 내용은 다음 phase로 진행" (P13 was published, this is the next phase). No push of this phase without the owner's word.

## What the owner will be able to do

1. Type `/model` (or `/effort`) in the input of a Claude, Codex or agy session: the window does **not** send it. It opens one window of its own, the same for every agent: the models as cards, the efforts as a row of pictures, the current ones ringed. A click changes it at once, a Back or Esc closes it. Typed with a word (`/model sonnet`) it sets that model when the program offers it, else it opens the window with a sentence.
2. Right-click in the chat of such a session: a small menu with two lines, **Model** and **Effort**, each showing the current value; a line opens the same window.
3. The same window is also in the menu (Session > Model and effort) and it works from the host's protocol and the CLI (`session.options`, `session.set_options`), so the window is not the only way (the control parity of M03).

## Findings (2026-11-27, probes with the installed programs: a private empty home, a minimal environment, no sign-in, no turn)

| Program | What it answers / accepts |
|---|---|
| Claude `2.1.332` (`-p`, stream-json) | control request `initialize` answers `models[]` (`value`, `displayName`, `supportedEffortLevels`: low, medium, high, xhigh, max); **`set_model {model}`** answers `{model: <resolved id>}` (an alias such as `sonnet` works; a bogus name is not checked when signed out); **`apply_flag_settings {settings: {effortLevel}}`** is accepted and `get_settings` then reports the effective `effortLevel` (the schema of the setting is low, medium, high, xhigh: **`max` is not live-switchable**; a bogus level such as `turbo` is accepted and dropped silently, so the host must check the level itself). The host already sends control requests (`get_usage`) and restarts a session with `--resume` for `session.mode`. |
| Codex `0.172.0` (`app-server`) | `model/list {limit}` works without a sign-in and answers `data[]` with `id`, `model`, `displayName`, `hidden`, `supportedReasoningEfforts[{reasoningEffort, description}]`, `defaultReasoningEffort`; `turn/start` has `model` and `effort` ("override for this turn and subsequent turns"). |
| agy `1.5.18` (`acp`) | `session/new` answers `models {currentModelId, availableModels[]}` and `configOptions` = `model` (11 families), `thought_level` (low, medium, high, xhigh) and `mode`; **`session/set_config_option {sessionId, configId, value}`** answers the new `configOptions`; `session/set_model {sessionId, modelId}` answers `{}`. The efforts depend on the model: `thought_level` is **absent** for `gpt-oss-120b-medium` and the orchestrator families, `xhigh` is refused for Carbon, and a refusal is `-32602` ("Thinking level ... is not offered for model ..."; "Unknown model ID"). The efforts a family offers are the suffixes of `availableModels` ids (`<family>-<level>`). |

Not checked here (the owner's gate G3, no real turn is run by the lead): that a Claude or Codex turn after a switch really runs on the new model and effort, and that agy keeps the choice across a prompt.

## Decisions (the lead's defaults; the owner may change any)

| # | Decision | Why |
|---|---|---|
| D1 | Two new host operations, `session.options` (what it is now and what is offered) and `session.set_options` (`model` and/or `effort`), the same for every provider; the protocol note is `0.1.19` | one window, one meaning; `session.mode` is the precedent of a live setting changed by the host |
| D2 | A switch is allowed only when the session is idle (no turn running, no approval waiting): otherwise `busy`, as `session.mode` | a model changed under a running turn is not defined for all three programs |
| D3 | **Claude:** the choices are the lists the wizard already has (the program's help: `form.models`, `form.efforts`); the model is switched by `set_model`, the effort by `apply_flag_settings`; the levels offered live are low, medium, high, xhigh (`max` stays a choice made when a session starts, and the window says so by showing it grey); no restart, no new generation | no new startup request for every Claude session; the lists are already tested |
| D4 | **Codex:** the models and their efforts come from one `model/list` asked once after the handshake and kept; a switch keeps `model` and `effort` in the session's settings and every following `turn/start` carries them | the program's own rule ("this turn and subsequent turns") |
| D5 | **agy:** the lists come from `session/new` (`configOptions` and `availableModels`); a model switch is `session/set_config_option` (`model`), an effort switch is `session/set_config_option` (`thought_level`); the efforts of a model are derived from `availableModels`; a switch of model that cannot keep the current effort moves the effort to the program's answer | the two pickers of the owner (model, effort) are exactly the program's two options |
| D6 | The choice is also written into the session's settings (`settings.model`, `settings.effort`), so a restart, a rebind or a resume starts with it, and one line is added to the transcript (`[model: ...]`, `[effort: ...]`, a host line) | the choice must survive and be visible in the log |
| D7 | A local-model session and a terminal session do not have the window: `/model` is sent as the text it is (a terminal: to the program in it; a local model: as a message); the host answers `option_unavailable` for them | the model of a local session is the server's; a terminal is a real program |
| D8 | The window follows the owner's rule of the sign-in screen (P13): the text lines are the model (the dump, the keys), the pictures are painted over a veil; every picture the size of the wizard's; a click = the key that does it; no new host call other than the two operations | one way of drawing screens |
| D9 | The right-click menu is a window of the chat area, with its own small code (the Directories menu of M24-P10 is for that list only) | the two menus have different targets |

## Steps (three commits, each with its own tests, by-hand changed-files run and commit under the hook)

**P14a — the host and the protocol**
1. [ ] `options` module in the host: the pure parts (the lists of each provider cleaned and capped: at most 64 models, at most 8 efforts, names clipped; the efforts of an agy model from `availableModels`; the check of a requested model and effort against the lists), the reply, the errors (`unknown_session`, `session_exited`, `busy`, `bad_request`, `option_unavailable`, `generation_mismatch` as the other operations).
2. [ ] Claude: `set_model` and `apply_flag_settings` control requests and their answers (the reported model is updated from the answer), the settings, the line; the double of the program (`simulator.py`) answers the two requests and records them.
3. [ ] Codex: `model/list` after the handshake, the cache, `turn/start` with `model` and `effort`; the double answers `model/list` and records the `turn/start` fields.
4. [ ] agy: the cache from `session/new`, `session/set_config_option`, the refusal (-32602) turned into `option_unavailable` with the program's words clipped; the double answers it and refuses as the real program does (xhigh for Carbon, no `thought_level` for a fixed-level model).
5. [ ] The protocol note `0.1.19`, the schemas (`lico_protocol/v1.py`), the CLI (`lico session options`, `lico session set-options`), the HTTP route if the parity tests ask for one, the capabilities of the three adapters (the "unsupported" row of agy that said "a model, effort or mode switch" is changed: the model and effort are supported now, the mode switch stays out).
6. [ ] Tests: unit tests of the pure parts, host tests per provider with the doubles (idle switch, busy refusal, a bogus choice, the choice kept after a restart, the line in the log), mutation checks.

**P14b — the window**
7. [ ] `Step::Options` (the picker): model cards (a tick and the ring on the current), the effort pictures (a new icon of bars: one, two, three, four; `max` is five or the word), grey for what the current model does not offer, a sentence for `busy` and for a session that cannot switch, the dump (`panel.options`) and the keys (Tab, arrows, Enter, Esc).
8. [ ] The catch of `/model` and `/effort` at send in an agent session (not in a terminal or a local session), the word form (`/model sonnet`), the menu line (Session > Model and effort), the toolbar is unchanged.
9. [ ] Unit tests of the pure parts (the view, the layout, the catch), a real window test with the doubles for the three providers, screenshots looked at, mutation checks.

**P14c — the right-click menu, the guide**
10. [ ] The right-click menu in the chat area of an agent session (Model and Effort, each with the current value; a click or Enter opens the picker; Esc or a click elsewhere closes it; no menu in a terminal, a local session or while another popup is open).
11. [ ] The guide (the picker, the two entries, what is not checked), the CHANGELOG (Unreleased), the milestone row, the index row, the memory notes; the by-hand run and the commit.
12. [ ] The owner's build (`~/bin/lico` rebuilt after each sub-phase) so each part can be seen.

## Not decided here

- Models and efforts of a **local** session (the server's list): out of scope.
- A "mode" switch for agy (`session/set_config_option` `mode`, plan / accept-edits): the host's own `auto`/`default` stays the only permission choice.
- The effort `max` of Claude as a live switch (it would be a restart with `--resume`; the owner may ask for it later).
- Whether a switch should also apply to the account's defaults: no, it is the session's.

## Housekeeping of the previous phase (done with this plan)

M25-P13 was published on 2026-11-27 (PR #16, `main` `19eb3aa`, the owner's word "push"): its plan, the milestone row and the index row said "in progress / not pushed" and are corrected in the commit of this plan.
