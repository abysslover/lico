# lico-chats 0.0.3: the specification

**Purpose.** Discover and index Claude, Codex, and agy chats across local and SSH accounts or native provider homes, seed and follow resumed transcripts, serve session history/stamps readback, expose native account entries, and run provider record checks without depending on `lico-host`.

The code was extracted from `src/host/hostd/src/` (`claude_home.rs`, `native.rs`, `native_entries.rs`, `native_entries_tests.rs`, `readback.rs`, `records/`, `chats/`) and decouples account lookups via `port::AccountsPort`.

## Public API

### `port`
| Name | Meaning |
|---|---|
| `AccountInfo` | DTO with `id`, `provider`, `label`, `ssh_host`, and `provider_home`. |
| `AccountsPort` | Host-implemented trait (`account_exists`, `provider_home`, `ssh_host`, `snapshot`) used across chat discovery, seeding, readback, and following. |

### `claude_home` and `native` and `native_entries`
| Name | Meaning |
|---|---|
| `claude_home::home_of`, `default_home` | Resolves an account's Claude home via `AccountsPort`, or the unbound `CLAUDE_CONFIG_DIR` / `$HOME/.claude` home. |
| `native::{CLAUDE_ID, CODEX_ID, State, id_of, provider_of, home, unbound_codex_home, label, chosen, state, enabled, annotate}` | Virtual `native-claude` / `native-codex` entries, state settings, and status annotation. |
| `native_entries::entries` | Builds `account.list` `native` entries with 30-second cached chat counts. |

### `readback` and `records`
| Name | Meaning |
|---|---|
| `readback::{history, stamps}` | Serves bounded session log readback and timestamps, splicing `chats::agy_history` negative sequences for resumed `agy` conversations. |
| `records::{name_of, check}` | Derives titles from `Found` records and implements `lico records check` / `lico records chats`. |

### `chats`
| Name | Meaning |
|---|---|
| `chats::{collect, session_chats, live_reason_of, latest_chat, others, sentence}` | Full-pagination chat discovery (`session.chats`), live-process gating (`live`), latest-chat lookup, and cross-account hint formatting. |
| `chats::{prewarm, count_of, list_size, set_scan_max}` | Incremental mtime/size-keyed per-home chat index and background warm-up. |
| `chats::{seed_resumed_transcript, follow, agy_history}` | Resumed transcript tail seeding, live external-process tail following, and negative-sequence `agy` store scrollback. |
| `chats::{show_turns, show_whole}` | Writes sayings into the log of a session as lines of the person and of the program, each with its time. `show_turns` is the end of a conversation another place also keeps (the last 24 sayings, 16 lines each). `show_whole` is every saying and every line: for a conversation that no file of this computer keeps (M30-P02), so nothing is left out; a saying without a time takes its neighbour's. |
| `chats::kept` (`KIND`) | The Local LLM chats kept in the home of another computer (M30-P02), added to the list of a folder there by `session.chats` (provider `local`, the name of the record as the provider session, the title of its note or else the first words, the session of this Lico that has it open). Asked of that computer by `lico_ssh::ssh_kept::list`; a computer that does not answer adds nothing to the list. `kept::found(shared, host, kept)` (M30-P03) makes the same items of records something else named (the word search there), each in the folder its note names: a path of that computer or one from the home sign, and the home there when the note names none or no path. |

## Invariants

- **I1** Zero dependency on `lico-host` or edits to `lico-core`; all account lookups cross `AccountsPort`.
- **I2** Symlinks are never followed (`O_NOFOLLOW` / `symlink_metadata`) when walking or reading transcripts, and `records` / `chats` bounds prevent unbounded reads.
- **I3** Native default homes never copy or read credential files; `native_entries` omits chat counts when a native home is `off`.

## Errors

Operations return `Result<_, &'static str>` (`"bad_request"`, `"unknown_account"`, `"native_off"`, `"unknown_session"`, `"busy"`, `"ssh_unreachable"`, `"folder_unreadable"`) matching `lico-core` / `lico-host` wire error codes.

## Dependencies

`lico-agy-store`, `lico-claude-record`, `lico-core`, `lico-host-fs`, `lico-host-guard`, `lico-pages`, `lico-records`, `lico-sayings`, `lico-ssh`, `lico-text`, `lico-util`, `lico-zstd`, `serde_json`, and `std`. Zero dependency on `lico-host`.

## Versioning

`0.0.3` (`Cargo.toml` and `RECEIPT.json`): `chats::kept::found` added (M30-P03). 0.0.2: `chats::kept` and `show_whole` added, and the list of a folder of another computer also names the Local LLM chats kept there (M30-P02). Breaking changes to public signatures or `AccountsPort` require a version bump.

## Tests

68 unit tests across `claude_home`, `native`, `native_entries_tests`, `records::tests`, `chats::{mod, agy, index, kept_tests, kin_tests, latest, live, others, seed, turns}` plus public contract tests in `tests/contract.rs`. `kept_tests` lists the records of a stand-in for `ssh` (written by `lico_testkit::stand_in`).
