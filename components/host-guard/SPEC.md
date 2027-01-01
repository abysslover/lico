# lico-host-guard 0.0.24: the specification

**Purpose.** Host guardrails, telemetry, handoff storage, and local client/probe helpers extracted from `hostd`: memory guard (`guard`), per-account quota (`quota`), per-session token telemetry (`tokens`), per-session call rate limits and refusal text (`call_limits`), Claude account issue classification (`account_issue`), abstract-socket credential key broker (`broker`), local host socket client (`client`), external conversation holder scanner (`held`), private handoff inbox storage and retention (`handoff`), bounded handoff reader (`inbox_read`), and isolated provider model probe (`offered_probe`).

## Public Modules

| Module | Role |
|---|---|
| `guard` | Memory guard host side: `record`, `clear`, `closed_by`, `parse_config`, `limits`, `context_limits`, `over_limit`, `stall_secs`, `step`, `closed_ok`, `warn_failed`, `resume_failed`, `auto_note`, `take_note`, `note_input`, `machine_memory`, `Config`, `Step`. |
| `quota` | Per-account provider rate-limit snapshots: `QuotaEntry`, `session_key`, `forget`, `entry`, `entries_snapshot`, `usage_json`, `observe_codex`, `observe_claude`, `observe_claude_usage`, `observe_agy`, `open`, `keep`. |
| `tokens` | Per-session provider token telemetry: `observe_claude_assistant`, `observe_claude_result`, `on_codex_spawn`, `observe_codex` (since 0.0.16 it is told whether the message is of the main thread; each thread counts for itself, and the main one alone says how full the conversation is), `observe_agy`, `agy_turn_ended` (0.0.2, M31-P07d; since 0.0.11 it answers what the turn read for the first time, what came from the cache and what it wrote), `observe_fill`, `fill`, `forget_fill`, `COMPACTED`, `fill_json`, `observe_claude_compacted`, `compacted_to` (0.0.3, M31-P07f: how full the conversation is, the tokens of its last request and what the model holds), `restore`, `persisted_pair`, `annotate`, `forget`. |
| `call_limits` | Per-session sliding call window and card/refusal helpers: `PER_MINUTE`, `CARD_CHARS`, `Window`, `window`, `counted`, `line_count`, `lines_word`, `card_tail`, `card_line`, `takes_part`, `mention_hint`, `refusal`. |
| `account_issue` | Account error categorization: `ACCOUNT_ISSUES`, `named`, `of_result`, `failed_word`. |
| `broker` | Abstract Unix socket credential broker: `serve`. |
| `key_door` | `Credential` (the credential command, `command(words)`, `gate_command(words)`), `Door` (`open(path, credential, names)`, `cut`, `address`): the socket of an account behind which each client has a gate to the allowed entries of the keyring; closed when dropped. |
| `client` | Local Unix socket JSON client: `Conn`, `die`, `connect`, `connect_timeout`, `call`, `expect_ok`, `call_once`, `expect_ok_pub`. |
| `held` | `/proc` scanner for externally held conversations: `Holder`, `Limits`, `Held`, `scan`, `holder_in`, `held_by`, `annotate`, `refuse_resume`, `refuse_if_held`. |
| `handoff` | Private `0700`/`0600` handoff inbox storage and retention: `KEEP_DAYS`, `KEEP_BYTES`, `Entry`, `doomed`, `inbox`, `remove_inbox`, `store`, `Origin`, `put` (into the project a text came from, else `store`), `sweep`; under `feature = "testing"`: `Scratch`, `usual_umask`, `mode_of`. |
| `project_file` | What a session hands over, kept in its project under `.lico/doc/handoffs/YYYYMM/YYYYMMDD/NNNNN_<title>/`: `PLACE`, `DEPTH`, `project_of`, `title`, `keep`, `project_in`, `take_back`, and the receiver's own list of what it was given: `give`, `given`. |
| `project_images` | Verbatim project-local `.lico/images/` (and scratch/SSH fallback) image store: `save_image_bytes`, `copy_image_file`, `commit_temp`, `ensure_images_dir`, `ensure_thumbs_dir`, `session_images_dir`, `parse_tokens`, `parse_token_id`, `resolve_token`, `expand_tokens_with`, `thumb_path_for`, `read_remote_path`, `write_remote_path`, `detect_ext`, `mime_for_ext`. |
| `inbox_read` | Bounded symlink-refusing `read_handoff` implementation: `PART`, `read_handoff`, `number`. |
| `offered_probe` | Isolated provider model/effort probe and 6 h cache: `Cache`, `CACHE`, `models`. |

## Feature Flags

- `testing`: enables `handoff::Scratch`, `handoff::usual_umask`, and `handoff::mode_of` for test suites (`lico-host`, `lico-gui`, and integration tests). Never enabled in production binaries.

## Invariants

- **I1** `lico-host-guard` depends only on pure leaf components (`lico-core`, `lico-memguard`, `lico-offered`, `lico-reach`, `lico-text`, `lico-util`) and `serde_json`/`std`; it never depends on `lico-host`.
- **I2** Handoff storage and reading refuse symlinks at every path component, verify `(dev, ino)` with `O_NOFOLLOW | O_NONBLOCK`, and keep directories `0700` and files `0600`.
- **I3** `guard::step` and `held::scan` read bounded `/proc` entries and never leak host-owned child processes as external holders.
- **I4** `tokens` and `quota` never fabricate zero when a provider has not reported usage.

## Dependencies

`lico-core`, `lico-memguard`, `lico-offered`, `lico-text`, `lico-util`, `serde_json`, and `std`. `external = ["mkfifo", "sh"]` for tests.

## Tests

Unit tests live inside each module (`guard`, `quota`, `tokens`, `call_limits_tests`, `account_issue/tests`, `client_tests`, `held/tests`, `handoff`, `inbox_read/tests`, `offered_probe/tests`). Contract tests in `tests/contract.rs` verify public API surfaces across modules including `handoff::Scratch`, `call_limits`, `guard`, `quota`, `tokens`, `account_issue`, `inbox_read`, and `offered_probe`.

## Changes

0.0.24: `quota`: added third-party model group telemetry (`third_party_weekly_remaining_pct`, `third_party_weekly_resets_at`, `third_party_short_remaining_pct`, `third_party_short_resets_at`), parsing both Gemini and Claude/GPT (`3p-*`) groups in `observe_agy`, clearing obsolete `resets_at` when a full `100%` bucket omits `reset_time`, and restoring the 4 fields in `open()` from `limits.json` (M33-P105).

0.0.23: `quota`: added reset credit telemetry fields (`reset_credits_available`, `reset_credits_claimable`, `reset_credits_next_id`, `reset_credits_expires_at`, `reset_credits_can_consume`), parsing for Codex `rateLimitResetCredits`, Agy `banked_resets`, and Claude `cedar_ember.resets_left_total` / `resets_left_total`, backward-compatible `limits.json` restore, and credit-only entry visibility (M33-P97).

0.0.22: `key_door::Credential::gate_command`: forwards owner config/profile and proxy/TLS environment variables only for `gate`, leaving non-gate credential commands bare (M33-P85).

0.0.21: exposed `quota::entry` and `quota::entries_snapshot` for live per-provider quota headroom queries (M33-P75).

0.0.20: retired the `slash` module (Bot refresh pacing) as part of Bot retirement (M33-P67).

0.0.19: added `project_images` (verbatim zero-downscale `.lico/images/` store, monotonic multi-window allocator, `0700`/`0600`/`O_NOFOLLOW`, `.gitignore`, scratch/SSH fallbacks, `[image_NNNNNNNN]` token parsing & idempotent expansion) and `handoff_migrate::copy_images` to copy `.lico/images/` non-destructively during `project.migrate` (M33-P65).

0.0.18: `handoff_migrate`: copy `<OLD>/.lico/doc/handoffs/` into `<NEW>` (preserving `0700`/`0600`, `.gitignore`, skipping symlinks and identical files, renaming collisions idempotently) and rewrite `<handoff_dir>/<sid>/given` paths atomically for `project.migrate` (M33-P63).

0.0.17: `tokens::NOT_COMPACTED` and `tokens::NOT_SEEN`: the lines of the record that say that a conversation was not shortened, or that Lico cannot see whether it was (M36-P08).

0.0.16: `tokens::observe_codex` takes whether the message is of the main thread. The tokens of each thread of a Codex program are counted for themselves and added up; an agent no longer says how full the conversation is (M36-P05).

0.0.14: `project_file`: a file that is handed over is kept in the project it came from, out of Git, and `read_handoff` reads the ones its caller was given (M33-P30).

0.0.13: `key_door`: the door of an account to the entries of the keyring it may read (M33-P28).

0.0.12: `call_limits::refusal` has words for `several_sessions` and says what names a session (M33-P22).

0.0.11: `tokens::observe_agy` takes what came from the cache, and `agy_turn_ended` answers what the turn used (M33-P21).

0.0.10: `MAX_HOPS` and the text of `chain_depth` are gone; `refusal` takes the code alone (M33-P08).

0.0.9: `quota`: the limits of agy (`observe_agy`), and the last word of every program is kept in the owner-only file `limits.json` over a restart (`open`, `keep`) (M31-P16).

0.0.8: A command of `lico` that names a conversation (`lico session create --resume ID`) does not hold it. The sentence of `session_disconnected` names the agents in terminals (M31-P13).

0.0.7: `guard::over_limit`: whether a session is over the person's limit (M31-P10).

0.0.6: `offered_probe` asks the programs side by side, one question at a time for each (M31-P07y).

0.0.5: `tokens::compacts_at`: where a program makes the conversation shorter by itself, and `await_compacts_at`: it was asked for and is not known yet (M31-P07x).

0.0.4: `context_limits` and the keys `context_limit` and `context_warn` of `memory.json`, `tokens::forget_fill` and `tokens::COMPACTED`; `is_red` is gone, since the memory of a process decides nothing any more (M31-P07v).
