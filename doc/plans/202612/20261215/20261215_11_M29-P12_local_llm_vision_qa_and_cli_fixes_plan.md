# M29-P12 Plan: Local LLM Vision, Multimodal Send/Wait, Pane Separation, Inference Controls, and CLI Fixes

- Status: active
- Version: 1.0.0
- Branch: `phase/M29-P12-local-llm-vision-qa-and-cli-fixes`
- Base: `phase/M29-P11-build-test-speed-and-resources` (`28884100`, `lico 0.9.87`)
- Target release: `0.9.88`

## Problem

1. `--kind local` sessions refused pasted screenshots (`attachment_unsupported`), could not accept multimodal user/tool image turns, and probed neither OpenAI `/v1/models` nor Ollama `/api/show` vision/structured-output/reasoning capabilities.
2. Agents testing live sessions via CLI lacked `--image FILE` (repeatable) and synchronous `--wait` output on `lico session send`, had to couple `--ssh-host` LLM tunnels to remote `pane` execution (`pane open terminal`), and lacked inference-control overrides (`--effort`, `--thinking`/`--no-thinking`, `--response-format`).
3. Three CLI/runtime issues surfaced during verification: `lico session create --help` created an exited `synthetic` session, `lico history ID 0 200` returned empty `lines` without a documented `latest` shorthand, and queued `local` turns needed `Surface::turn_start()` so `activity: "working"` stayed accurate between back-to-back turns (while clarifying `producing` is synthetic-only).
4. `suite.py` `ensure_cargo_test_build()` built `-p lico-host -p lico-gui` in one invocation whose feature unification differed from the separate `cargo_job` runs (`lico-gui` `[dev-dependencies]` `testing` features), causing parallel workers to recompile and push peak RSS to `1997.2 MiB` over the `1536 MiB` guard.

## Deliverables

1. **Multimodal Wire/Conversation/Toolloop/Local (`lico-llm-wire 0.1.2`, `lico-convo 0.1.1`, `lico-toolloop 0.1.2`, `lico-local 0.0.7`):**
   - `Message::UserParts` / `ImagePart` (`16 MiB` request cap), OpenAI `image_url` + Ollama `images`, OpenAI/Ollama inference fields (`reasoning_effort`, `chat_template_kwargs.enable_thinking` / `think`, `response_format` / `format`), and `Show` capability parsing.
   - `lico-convo` persists compact text summaries (`[N image(s) attached]\n...`) and budgets `1024` tokens per image without writing base64 blobs to disk; `lico-toolloop` supports `ToolOutcome::DoneWithImages` transient image follow-up in-turn.
   - `lico-local` probes capabilities once lazily, offers vision-gated `capture`/`computer` tools, supports `Surface::turn_start()`, and maps `effort == "none"` to `enable_thinking: false` when unset.
2. **Driver, Host, Settings, and Pasted Multi-Image Support (`lico-driver 0.0.4`, `lico-host-fs 0.0.4`, `lico-screen 0.0.3`, `lico-screen-tools 0.0.2`, `lico-calls 0.0.3`, `hostd`):**
   - `Target` fields (`pane_host`, `vision`, `effort`, `enable_thinking`, `response_format`), persisted/validated via `settings_record`, `folders`, `ipc`, `new_session`, and `choices`.
   - `Link::{takes_images, send_input_with_images}` and socket-only `input` `"attachments"` array (`1..=4` PNGs) cleaned atomically via `with_cleanup_many` (`pasted.rs` / `calls/input.rs`).
3. **CLI Extensions and Fixes (`lico-cli 0.0.2`, `src/lico_protocol/v1.py`):**
   - `session_cli.rs` + `cli.rs`: socketless `--help`/`-h`/`help` (exit `0`), strict `session create` flags (`--llm-ssh-host`, `--pane-host`, `--vision`/`--no-vision`, `--effort`, `--thinking`/`--no-thinking`, `--response-format`), `history ID [BEFORE|latest [LIMIT]]`, and `session send` `--image FILE` (`1..=4`) + `--wait [--timeout S]` returning structured JSON (`answer`, `notes`, `seq`, `status`).
   - Update `REPLIES["status"]` optional local fields and `_CHOICES_REPLY` `"local"` provider in `v1.py`.
4. **Suite Prebuild Peak-RSS Fix (`src/lico_measure/suite.py`, `tests/test_build_commit.py`):**
   - Compile `lico-host` and `lico-gui` separately in `ensure_cargo_test_build()` so `cargo_job` workers execute zero recompilation (`peak <= 1536 MiB`), plus regression test and `0.9.88` version alignment.
