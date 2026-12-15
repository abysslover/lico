# M29-P12 Report: Local LLM Vision, Multimodal Send/Wait, Pane Separation, Inference Controls, and CLI Fixes

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_11_M29-P12_local_llm_vision_qa_and_cli_fixes_plan.md](../../../plans/202612/20261215/20261215_11_M29-P12_local_llm_vision_qa_and_cli_fixes_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P12-local-llm-vision-qa-and-cli-fixes`
- Base: `phase/M29-P11-build-test-speed-and-resources` (`28884100`, `lico 0.9.87`)
- Program version: `0.9.88`

## Root-Cause Diagnosis

1. **`local` sessions were text-only:** `lico-llm-wire`, `lico-convo`, `lico-toolloop`, `lico-local`, `lico-driver`, and `lico-calls` had no multimodal image path (`attachments` / `Message::UserParts` / `DoneWithImages`) and did not inspect OpenAI `/v1/models` or Ollama `/api/show` vision, reasoning, or structured-output metadata.
2. **CLI gaps and reported runtime quirks:**
   - `lico session create --help` fell through to the permissive `flag(&args, ...)` lookup, treated unknown flags as defaults, and created an exited `synthetic` session.
   - `lico history ID 0 200` uses exclusive upper bound `seq < before`, so `before = 0` always yields `lines: []` by protocol design; callers needed an ergonomic `latest` (or omitted `BEFORE`) form resolving `before = seq + 1`.
   - `producing` in `status` is strictly the synthetic output generator flag (`SyntheticSession::new`), whereas live turn execution is reported by `activity: "working"`; additionally, back-to-back queued `local` turns needed `Surface::turn_start()` (`s.set_busy(true)`) so `activity` never dipped to `"idle"` while queued work ran.
3. **Concurrent test peak RSS (`1997.2 MiB > 1536 MiB`):** `ensure_cargo_test_build()` (`src/lico_measure/suite.py`) prebuilt `-p lico-host -p lico-gui` together in a single invocation, whereas `src/host/gui/Cargo.toml` enables `features = ["testing"]` on `lico-host` and `lico-screen` in `[dev-dependencies]`. Separate `cargo_job` workers running `-p lico-host` and `-p lico-gui` saw different unified feature hashes, contended on Cargo locks, and recompiled `rustc`/`rust-lld` (`1302 MiB`) concurrently with Python GUI suites (`660 MiB`).

## What Was Done

1. **Multimodal Wire, Conversation, Tool Loop, and Local Driver Stack:**
   - `lico-llm-wire` (`0.1.1 -> 0.1.2`): added `ImagePart`, `Message::UserParts`, `Request::{reasoning_effort, enable_thinking, response_format}`, raised `MAX_REQUEST_BYTES` to `16 MiB`, added OpenAI `image_url` / Ollama `images` encoding and inference controls (`reasoning_effort`, `chat_template_kwargs.enable_thinking`, `response_format` vs `think`, `format`), and extended `Show` parsing (`vision`, `max_images`, `reasoning_efforts`, `structured_output`).
   - `lico-convo` (`0.1.0 -> 0.1.1`): stored `[N image(s) attached]\n...` summaries on disk instead of raw base64 and budgeted `1024` tokens per attached image.
   - `lico-toolloop` (`0.1.1 -> 0.1.2`): added `ToolOutcome::DoneWithImages` appending transient `Message::UserParts` after `Message::Tool` results within the active turn while keeping base64 out of `RecordPort`.
   - `lico-local` (`0.0.6 -> 0.0.7`): implemented lazy capability probing (`HostModel::ensure_prepared`), `Surface::{turn_start, tools(vision), call(..., vision)}`, vision-gated `capture`/`computer` exposure, `PaneHost::Local`-aware `system_prompt`, automatic `enable_thinking: Some(false)` when `effort == "none"` and thinking is unset, and `Handle::{takes_images, send_input_with_images, choose}`.
2. **Driver Port, Multi-Image Slots, Persistence, Host Wiring, and Protocol:**
   - `lico-driver` (`0.0.3 -> 0.0.4`): added `PaneHost` (`Auto|Local|Ssh`), `InputImage`, `Target` fields (`pane_host`, `vision`, `effort`, `enable_thinking`, `response_format`), and `Link::{takes_images, send_input_with_images}`.
   - `lico-screen` (`0.0.2 -> 0.0.3`), `lico-screen-tools` (`0.0.1 -> 0.0.2`), `lico-calls` (`0.0.2 -> 0.0.3`): added `with_cleanup_many`, `echo_many`, and multi-attachment `input::send_with_attachments`.
   - `lico-host-fs` (`0.0.3 -> 0.0.4`) and `hostd`: persisted/validated `local_pane_host`, `local_vision`, `local_thinking`, `local_response_format`; added `local` support in `folders.rs`, `new_session.rs`, `pane.rs`, `ipc.rs`, `http_api.rs`, `ipc/choices.rs` (`session.choices`/`session.choose` efforts + runtime opts); updated `src/lico_protocol/v1.py`.
3. **Strict CLI, `--image`, `--wait`, and `history latest` (`lico-cli 0.0.1 -> 0.0.2`):**
   - Added `components/cli/src/session_cli.rs` and wired into `cli.rs`:
     - Socketless `--help` / `-h` / `help` (exit `0`) before socket check.
     - Strict `session create` flag validation (`--llm-ssh-host` defaults `--pane-host local`, `--vision`/`--no-vision`, `--thinking on|off`/`--no-thinking`, `--effort`, `--response-format text|json_object`).
     - `lico history ID [BEFORE|latest [LIMIT]]` (resolving `seq + 1` via `session.list`).
     - `lico session send ID TEXT|- [--image FILE]... [--wait [--timeout S]]` (`1..=4` local PNG validation, `picture.slot` upload, pre-send `subscribe`, clean JSON output with `answer`, `notes`, `seq`, `status`).
4. **Suite Test-Prebuild Peak-RSS Fix (`src/lico_measure/suite.py`, `tests/test_build_commit.py`):**
   - Prebuilt `lico-host` and `lico-gui` separately inside `ensure_cargo_test_build()`, eliminated concurrent in-worker Cargo recompilation (`Compiling_lines=0` verified for both crates), and added a deterministic unit regression check in `tests/test_build_commit.py`.

## Component Version Summary

| Component | Previous | Current | Notes |
|---|---|---|---|
| `lico-llm-wire` | `0.1.1` | `0.1.2` | Vision wire encoding, Show caps, inference controls |
| `lico-convo` | `0.1.0` | `0.1.1` | Compact image summary records and `1024`-token accounting |
| `lico-toolloop` | `0.1.1` | `0.1.2` | `ToolOutcome::DoneWithImages` transient turn images |
| `lico-driver` | `0.0.3` | `0.0.4` | `PaneHost`, `InputImage`, `Target` / `Link` image hooks |
| `lico-host-fs` | `0.0.3` | `0.0.4` | Persisted local pane host, vision, thinking, response format |
| `lico-screen` | `0.0.2` | `0.0.3` | Multi-attachment slot cleanup and echo helpers |
| `lico-screen-tools` | `0.0.1` | `0.0.2` | `echo_many` re-export |
| `lico-calls` | `0.0.2` | `0.0.3` | `send_with_attachments` driver multi-image routing |
| `lico-local` | `0.0.6` | `0.0.7` | Lazy capability probe, multimodal turns, `turn_start` |
| `lico-cli` | `0.0.1` | `0.0.2` | `session_cli` (`--help`, `--image`, `--wait`, `history latest`) |
| Host crates (`lico`, `lico-host`, `lico-gui`) | `0.9.87` | `0.9.88` | Release target aligned across workspace manifests |

## Verification

- `RUSTFLAGS="-D warnings" cargo check --offline --workspace`: passed (`0` warnings).
- `RUSTFLAGS="-D warnings" cargo test --profile gate --offline` across all `10` modified component crates (`lico-llm-wire`, `lico-convo`, `lico-toolloop`, `lico-driver`, `lico-local`, `lico-host-fs`, `lico-screen`, `lico-screen-tools`, `lico-calls`, `lico-cli`): all passed (`0` warnings).
- `RUSTFLAGS="-D warnings" cargo test --profile gate --offline -p lico-host --lib -- --test-threads=4`: `397 passed, 0 failed, 12 ignored` in `21.81 s`.
- `cargo xtask test <pkg> --record` for all `20` stale components: all passed well under their `256 MiB / 30 s` budgets (`lico-cli` `42 passed` in `0.10 s / 4.3 MiB`; `lico-calls` `132 passed` in `0.38 s / 9.8 MiB`; `lico-local` `24 passed` in `0.57 s / 8.5 MiB`; `lico-llm-wire` `33 passed` in `1.92 s / 50.6 MiB`; `lico-screen` `50 passed` in `17.23 s / 181.0 MiB`).
- `cargo xtask check`: passed (`the components are in order`).
- `cargo xtask verify`: passed (`every receipt matches its inputs`); `cargo xtask stale`: empty; `cargo xtask graph`: `87` modules, `47` nodes, `0` cycles, `0` two-way pairs.
- Prebuild parity verification (`ensure_cargo_test_build()` + `--list` check): `lico-host Compiling_lines=0`, `lico-gui Compiling_lines=0`.
- `pri-heavy` `suite run --changed --receipts`: `916 passed, 15 component receipts skipped` (`peak 1128.9 MiB <= 1536 MiB`, `237.1 s`, `0` over-budget failures), plus immediate clean pass on transient concurrency timeout `tests/test_agy_peers.py` (`3 passed`, `2.2 s`, `peak 97.6 MiB`).
