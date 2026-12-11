# M28-P05e Report: What A Saying Is Is A Component (`lico-sayings`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_13_M28-P05e_sayings_component_plan.md](../../../plans/202612/20261211/20261211_13_M28-P05e_sayings_component_plan.md) (1.0.0)
- Branch: `phase/M28-P05e-sayings-component`, on `phase/M28-P05d-claude-record-component` (`d295440`)
- Program version: 0.9.52

## What was done

| Step | Result |
|---|---|
| S1 `lico-util 0.0.4` | `time::parse_iso8601_ts` (and its private `days_from_civil`) moved down from `quota.rs`; SPEC row and invariant I6d; two contract tests (one instant written eleven ways, a leap second, a leap day, the century that is a leap year; twenty-three texts that are no time or not after 1970). `quota` and the collector take it from `lico_util::time`; the three asserts that were in a quota test are in the contract test, the rest of that test (the rate limits of Claude) stays. |
| S2 the component | `components/sayings/` (`lico-sayings 0.0.1`; depends on `lico-util` and `serde_json`): `injected.rs` moved with `git mv`; `messages.rs` (`claude_msg_text`, `codex_msg_text`, `is_codex_system_text`) and `said.rs` (`Turn`, `Sayings`, `read_turns`) are the host's text moved verbatim, visibility `pub`; `SPEC.md`; 9 unit tests (3 of `injected`, 3 of the message rules, 3 of the collector) and `tests/contract.rs` (8 tests: a Claude line, a Codex message, the system text of Codex, the three names of `injected`, the order and the time of the sayings, the lines that are passed over, the fallback to events, the bound and its count). |
| S3 the host | Seven files take the rules from `lico_sayings::...` (`folders`, `chats/{index,turns,follow,seed}`, `records/{claude,codex}`), one more names it in a comment; `chats::Sayings` and the three functions left `chats/mod.rs` and `seed.rs`; `lib.rs` lost `mod injected`; `spec/bot-index.md` names the component. |
| S4 testmap and selection | `injected` left the module list; the temporary `[[inert]]` of P05d (`tests/fixtures/claude_record/*`) is gone; the set of components for a `Cargo.lock` change in `tests/test_selection.py` has `lico-sayings`. No fixture moved in this phase, so no new temporary entry. |
| S5 receipts | `cargo xtask test` recorded for `lico-util` (19), `lico-sayings` (17) and, because `lico-util` changed, `lico-text` (44), `lico-agy-store` (44) and `lico-claude-record` (39); `check`, `graph`, `verify` clean; the biggest cycle of the hubs is 52 modules as before (234 modules, was 235). |
| S6 version | 0.9.52 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row. |

## Measured (one run each, said as it is)

| | Before (P05d) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,229 MiB | 1,204 MiB (332 MiB under the bound of 1,536) |
| Build after a host edit | about 809 MiB | about 806 MiB |
| Build after a window edit | about 686 MiB | 683 and 688 MiB (two runs) |
| Tests | 2,482 | 2,495 (926 + 1,109 + 117 + 106 + 55 + 19 + 19 + 44 + 44 + 39 + 17) |
| Release program | 15,450,416 bytes | 15,605,136 bytes (+154,720, +1.0 percent; built before the commit), 7 warnings (the same) |
| `lico-sayings` alone | | tests 0.00 s, build 0.5 s warm, 152 MiB |

None lost. The host went from 1,115 to 1,109 tests: six moved whole (the 3 of `injected`, the one of the Claude message rule, the Codex transcript test and the time test). Three were cut where they stop testing the component (the Claude transcript test, the wake-up test and the Codex stem test): the half that names the rule went, the half that names the host stayed (`a_command_with_words_is_no_title_of_a_resumed_claude_chat...`, `markup_and_orcas_wake_up_are_no_line_that_can_title_a_chat`, `codex_stem_filters_handle_real_shapes`). The component has 17 tests (6 moved whole, 3 cut halves, 8 contract tests) and `lico-util` 2 new ones, so the total moves by -6 + 17 + 2 = +13 (2,482 to 2,495).

## Deviations, said plainly

1. Three tests were cut, not moved whole: each joined a rule of the component with a function of the host (`derive_auto_title`, `clean_title`, `tail_of`). The assertion that names the host stayed, the one that names the rule moved; no assert was dropped. One host test is renamed (`codex_stem_and_system_prompt_filters_handle_real_shapes` is `codex_stem_filters_handle_real_shapes`, since the system-prompt half moved); no file named it.
2. The cold build peak is 25 MiB lower than before, but the release binary is 155 KB larger (+1.0 percent). As in P05c (+110 KB) and P05d (-108 KB) I cannot explain a movement of that size from the code moved: the release profile has no link-time optimization, so where a crate boundary falls changes how generic code is repeated and how the codegen units are cut. I did not build the commit before in the same tree this time. One run is one run; the size oscillates by about 100 to 150 KB around 15.5 MB from phase to phase, and nothing in the program's behaviour moves with it.
3. `Sayings::new` takes the provider as text (`"claude"`, anything else is Codex), as it always did. A typed provider would be a change of behaviour and of every caller; it is left as it was.
4. `lines().flatten()` in `read_turns` (it stops at the first read error) is moved as it is; a read of a record that fails in the middle gives what was read so far, as before.
5. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budgets and the 1,536 MiB build guard.

## The shape of the readers after this phase (the owner's picture)

| Program | Reader of its own record | Where |
|---|---|---|
| Claude Code | the conversation as text | `lico-claude-record` (component, P05d) |
| agy | the SQLite store with its log | `lico-agy-store` (component, P05c) |
| Codex | the rollouts (plain and compressed) | `records::codex` with `lico-zstd` (the decoder is a component, the reader is still in `records`) |
| Claude and Codex | what a saying is | `lico-sayings` (component, this phase) |
| all three | the text rules | `lico-text` (component, P05b) |

`records` took `Sayings` from `chats` (4 edges) before; it takes it from the component now. What is left between `records` and `chats` is `clean_title` and `list_size` (the front of `records`, P05f).

## Not done

P05f (the front of `records`), P06, P07, P08. `drift check` before publication is still to be run (P05b to P05e are local).
