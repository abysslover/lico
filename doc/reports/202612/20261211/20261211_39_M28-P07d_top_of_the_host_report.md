# M28-P07d Report: The Top Of The Host Is Named By No Module Below It (`wire`, `http_api`, Four More Methods Of `Part`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.6.0, sub-phase P07d)
- Branch: `phase/M28-P07-hub-ports` (P07c is `5dbe533`)
- Program version: 0.9.66
- Approved: OD-222 A (2026-12-11)

## What was done

| Step | Result |
|---|---|
| Leaf | `wire.rs`: `int`, `text`, `valid_request_id`, `MAX_INPUT_TEXT`, `valid_text`, `valid_label`, `peer_is_owner` (from `ipc`) and `shows_nothing` (from `folders`); it names nothing of the host. `core`, `admin`, `broker`, `call_room`, `calls`, `cli`, `clipboard`, `create`, `folders`, `screentools`, `http_api` and the window name it. |
| Hooks | `Part` gets `input_text` (folded in order), `input_sent`, `tool` (the first part that serves a tool answers) and `offers_tool`; `parts.rs` has a part `Ipc`: the answers that wait, the slash listeners, the tools `bot` and `decision`, and the offer of `decision`. `core`, `tools` and `local/hosttools` ask `hooks`. |
| Http | `http.rs` (187 lines) keeps what the tools server shares; `http_api.rs` (542 lines) is the control API listener, named only by `host`. |
| Guards | `tools/xtask/tests/tools.rs`: the biggest cycle is 45 (four assertions); a new test says that `ipc`, `http_api`, `admin` and `lifecycle` are out of the cycle, that only `host`, `http_api` and `parts` name `ipc`, only `host` names `http_api` and `wire` is a leaf. `tests/testmap.toml`: `wire`, `wire_tests`, `parts_tests`. |
| Rest | 0.9.66 in the three packages, `Cargo.lock`, README and the two tests that pin it, CHANGELOG, the milestone, the plan (0.6.0). |

No behaviour changed. The parts are asked in the old order; `tools` still refuses `decision` when it is not offered (`unknown tool`) and the tool `bot` is still offered by `tools` itself.

## Where each test went

No test moved. New: 6 in `hooks_tests.rs` (the words folded in order, the sent text told in order and only a person's text, a tool served by the first part, offered by it alone and false when none serves it, the refusal test says what was asked), 6 in `wire_tests.rs` (field readers, request id, text, label, shows nothing, the owner as peer), 3 in `parts_tests.rs` (the tool `bot` of the Bots place, the tool `decision` of a session in a folder, the local session's tool list).

## Mutants (the tests were tried against the code)

19 changes tried: 17 killed (the first pass killed 11; the others by two new tests and by Python tests: the waiting line, the slash listeners and the tool switches of `tools.rs`), 2 said. A text told for an attachment too differs only for an input with a picture, which only Claude takes and no test world can accept; a peer that is not the owner needs a second user.

## Measured (one run each, said as it is)

| | Before (the commit before, same session, same script) | After |
|---|---|---|
| Biggest cycle of the host | 51 | 45 |
| Two-way pairs / best cut / production edges | 46 / 47 / 428 | 42 / 44 / 435 |
| Cold test build of the host library (peak of `rustc`) | 1,006 MiB | 988 MiB (548 MiB under the bound of 1,536) |
| Build after a host edit (host tests / window tests) | | 674 / 689 MiB |
| Build after a window edit (window tests) | | 685 MiB |
| Release program | 15,838,320 bytes | 15,930,192 bytes (+91,872, +0.58%) |
| Tests listed: host library / window library | 898 / 926 | 911 / 926 |

## Not done, and said

- The release program grew by 0.58%, more than the earlier cuts of P07; I have not found why (a pure move and four trait methods should not weigh 90 KB). It goes to the build-size item of P08 with the symbol comparison that P06h used.
- Two-way pairs: 42 remain (calls, pending, transfer, folders, registry, tokens, login, mention, pasted, chats and the rest): P07e. `hooks` still names the session and the core (P07f).
- The system tests were not run (`cargo xtask system` runs no entry, a P08 item).
