# M28-P05d Report: The Reader Of Claude's Record Is A Component (`lico-claude-record`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_11_M28-P05d_claude_record_component_plan.md](../../../plans/202612/20261211/20261211_11_M28-P05d_claude_record_component_plan.md) (1.0.1)
- Branch: `phase/M28-P05d-claude-record-component`, on `phase/M28-P05c-agy-store-component` (`6f9a2e9`)
- Program version: 0.9.51

## What was done

| Step | Result |
|---|---|
| S1 `lico-util 0.0.3` | `flags::{O_NOFOLLOW, O_NONBLOCK}` moved down from `provider_record` (the value of `O_NOFOLLOW` per architecture, a compile error on any other); SPEC row and invariant I6c, a contract test that a link is refused with `ELOOP` and a pipe with no writer is opened at once; its manifest names the program `mkfifo` under `external`. Ten host modules that took the flags from `provider_record` take them from `lico_util::flags`; the receipt is re-recorded (17 passed). |
| S2 `claude_home` | `home_of`, `host_home` and `absolute` (the question for the host's accounts) are a module of the host with their one unit test; four callers (`native`, `transfer`, `chats/seed`, `chats/follow`) name it. |
| S3 the component | `components/claude-record/` (`lico-claude-record 0.0.1`; depends on `lico-text` and `lico-util`; `serde_json` for the text it reads): `mod.rs` became `lib.rs` and `tests.rs` stayed `tests.rs` (both moved with `git mv`), the two scrubbed records of the real program and their README moved to `fixtures/`, `src/testing.rs` (feature `testing`) hands the record-line builders to the host, `SPEC.md`, `tests/contract.rs` (8 tests). |
| S4 the host and the window | Nine files name `lico_claude_record::...` by prefix, no re-export; `lib.rs` lost `pub mod provider_record` and gained `mod claude_home`; the 8 tests that go through the host's transfer (and the adapter-note pin) are `transfer/conversation_tests.rs`; the window depends on the component for `versions_text` and `spec/host-gui.md` counts 17 modules and 45 names (was 18 and 46); the testmap, `tests/test_selection.py` and `tests/test_conversation.py` name the new places. |
| S5 receipts | `cargo xtask test` recorded for `lico-util` (17), `lico-claude-record` (39) and, because `lico-util` changed, `lico-text` (44) and `lico-agy-store` (44); `check`, `graph`, `verify` clean; the biggest cycle of the hubs is 52 modules as before. |
| S6 version | 0.9.51 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row; the temporary inert entry of P05c is gone and one for the old Claude fixtures is in. |

## Measured (one run each, said as it is)

| | Before (P05c) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,237 MiB | 1,229 MiB (307 MiB under the bound of 1,536) |
| Build after a host edit | about 823 MiB | about 809 MiB |
| Build after a window edit | about 683 MiB | about 686 MiB |
| Tests | 2,473 | 2,482 (926 + 1,115 + 117 + 106 + 55 + 17 + 19 + 44 + 44 + 39) |
| Release program | 15,558,896 bytes (this tree, the commit before) | 15,450,416 bytes (-108,480, -0.70 percent), 7 warnings (the same) |
| `lico-claude-record` alone | | tests 0.96 s, build 0.7 s warm, 192 MiB |

None lost: the 40 tests of `provider_record/tests.rs` are 31 unit tests of the component, 8 of the host's transfer and 1 of `claude_home`; 8 contract tests of the component and 1 of `lico-util` are new.

## Deviations, said plainly

1. The release program is 108 KB smaller although the code is the same, almost exactly what P05c grew it by (+110 KB). I did not investigate; the release profile has no link-time optimization, so where a crate boundary falls changes how much generic code is repeated. It is a measurement, not a result of this cut that I can explain.
2. The window edit is 686 MiB against 683 before: the same within the noise of one run; the sampling resolution is 1 MiB and the run is one.
3. One test of the old file (`the_adapter_note_pins_a_version_whose_record_the_reader_knows`) reads a note outside the component and is a host test now; the two reader tests that the old file had put in its host half stayed with the component. The plan's split of 523 and 168 lines was changed accordingly (plan 1.0.1).
4. The biggest cycle of the hubs did not get smaller: `provider_record` left it, `claude_home` joined it (its `home_of` reaches the hub). The edge is cut where it belongs, by leaving the question in the host; the cycle shrinks when the hub's own back edges are cut by ports (P07).
5. Five modules still keep a private copy of `O_NOFOLLOW` (`stamps`, `browser/{installer,engine}`, `pages`, `chats/agy`), and `lico-search` says in a comment why it does not take it from the host: these could take `lico_util::flags` now. They are not touched, so that this stays a move; the copies of x86_64-only values would also gain the aarch64 value, which is a behaviour change on the other architecture and needs its own look.
6. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budgets and the 1,536 MiB build guard; a retry under machine load, if one is needed, is said in the commit that follows.

## The shape of the readers after this phase (the owner's picture)

| Program | Reader of its own record | Where |
|---|---|---|
| Claude Code | the conversation as text | `lico-claude-record` (component, this phase) |
| agy | the SQLite store with its log | `lico-agy-store` (component, P05c) |
| Codex | the rollouts (plain and compressed) | `records::codex` with `lico-zstd` (the decoder is a component, the reader is still in `records`) |
| all three | what a saying is (`Sayings`, `claude_msg_text`, `codex_msg_text`, `is_codex_system_text`, `injected`), and the text rules | `lico-text` (component), the rest in `chats` and `injected` of the host |

`records` (1,051 lines) takes `Sayings` and `clean_title`/`list_size` from `chats` (4 edges) and the reader above (4); `chats` (3,408 lines) takes `records` (18 edges), so the two are one knot. What a saying is (about 280 lines with their tests) is pure text over a JSON value plus one time parser (`quota::parse_iso8601_ts`, which goes down to `lico-util` as `time` in 0.0.4): that is the next cut (P05e, `lico-sayings`), and it frees `records` from `chats` for `Sayings`.

## Not done

P05e (`lico-sayings` and the time parser in `lico-util 0.0.4`), P05f (the front of `records`), P06, P07, P08. `drift check` before publication is still to be run.
