# lico-chats 0.0.30: the specification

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
| `chats::{collect, session_chats, live_reason_of, agy_live_reason_of, latest_chat, others, sentence}` | Full-pagination chat discovery (`session.chats`), live-process gating (`live`), latest-chat lookup, and cross-account hint formatting. |
| `chats::homes_of` | The accounts whose home on this machine keeps a conversation of a provider for a folder (M31-P02): a creation that names a conversation and no account continues it in the one home that keeps it; the home of the provider itself answers with its reserved id. |
| `chats::last_of` -> `Last { model, used }` | (0.0.10, M31-P07f, was `model_of`) `used`: the tokens of the last request of the conversation itself, or what a compaction after it left. `model`: the model a Claude Code conversation last ran on (M31-P03), read from the end of its record on this machine in the home of the account: the `message.model` of the last answer of the conversation itself (not of a sub-agent kept in the same record, not a line the program made up) when it is a name that can be given to the program (letters, digits, `.`, `_`, `-`, at most 60, never one that reads as an option). None for another provider, a record that is not here or is not a plain file, and a record whose last 16 MiB name none. |
| `chats::{prewarm, count_of, list_size, set_scan_max}` | Incremental mtime/size-keyed per-home chat index and background warm-up. |
| `chats::{swarm_of, Swarm, Worker}` | The swarm an `agy` conversation coordinates, read from the files of agy (bounded, no link followed); none on another machine. |
| `chats::{seed_resumed_transcript, follow, agy_history}` | Resumed transcript tail seeding, live external-process tail following, and negative-sequence `agy` store scrollback. |
| `chats::{show_turns, show_whole}` | Writes sayings into the log of a session as lines of the person and of the program, each with its time. `show_turns` is the end of a conversation another place also keeps (the last 24 sayings, at most 2,000 lines each). `show_whole` is every saying and every line: for a conversation that no file of this computer keeps (M30-P02), so nothing is left out; a saying without a time takes its neighbour's. |
| `chats::kept` (`KIND`) | The Local LLM chats kept in the home of another computer (M30-P02), added to the list of a folder there by `session.chats` (provider `local`, the name of the record as the provider session, the title of its note or else the first words, the session of this Lico that has it open). Asked of that computer by `lico_ssh::ssh_kept::list`; a computer that does not answer adds nothing to the list. `kept::found(shared, host, kept)` (M30-P03) makes the same items of records something else named (the word search there), each in the folder its note names: a path of that computer or one from the home sign, and the home there when the note names none or no path. |

## Invariants

- **I1** Zero dependency on `lico-host` or edits to `lico-core`; all account lookups cross `AccountsPort`.
- **I2** Symlinks are never followed (`O_NOFOLLOW` / `symlink_metadata`) when walking or reading transcripts, and `records` / `chats` bounds prevent unbounded reads.
- **I3** Native default homes never copy or read credential files; `native_entries` omits chat counts when a native home is `off`.
- **I4** Whether another program is writing a chat (`live`, M11-P02, M31-P02 and M31-P02d) is read from the process list (`comm`, the stat line, the folder and the command line of the same user's `claude`, `codex` and `agy` processes; the shared server of agy, `agy ... serve`, is left out, and an agy process holds the conversation its command line names), from Claude Code's own records of its processes in the home that keeps the chat (`sessions/<pid>.json`, at most 512 files of 64 KiB, links never followed, the key file beside each never opened) and from the mount table of the host's own process. Of the environment of another process one thing is read (M31-P02a, the owner's answer A to OD-243): which home a same-user `claude` process uses that runs in the folder of the chat being judged and has no record in the chat's home, by the values of `CLAUDE_CONFIG_DIR` and `HOME`; no other value leaves the buffer it is read into, the home is kept in memory while that process runs, nothing of it is written to a log, a record or an answer, and from that home only the process's own record (`sessions/<pid>.json`) is opened. Nothing is sent to another process, and no file of a provider is written. A reading that fails never frees a chat written in the last 180 seconds.

## Errors

Operations return `Result<_, &'static str>` (`"bad_request"`, `"unknown_account"`, `"native_off"`, `"unknown_session"`, `"busy"`, `"ssh_unreachable"`, `"folder_unreadable"`) matching `lico-core` / `lico-host` wire error codes.

## Dependencies

`lico-agy-store`, `lico-claude-record`, `lico-core`, `lico-host-fs`, `lico-host-guard`, `lico-pages`, `lico-records`, `lico-sayings`, `lico-ssh`, `lico-text`, `lico-util`, `lico-zstd`, `serde_json`, and `std`. Zero dependency on `lico-host`.

## Versioning

`0.0.13` (`Cargo.toml` and `RECEIPT.json`): a saying that is brought back has up to 2,000 lines, not 16, of up to 64 KiB, not 4 KiB; what is still left out is said in its last line, also in a page of agy's store (M31-P07q). 0.0.12: `chats::archived` added, the conversations the person put away (`open`, `is`, `shown`, `conversation`, `set`; the file `archived.json` of the state folder): an item says `archived`, its time is that of its record, the query `archived` finds them, and `latest_chat` passes them over (M31-P07o). 0.0.11: the card of an agy conversation has the name the person gave its session (M31-P07i); no signature changed. 0.0.10: `chats::last_of` takes the place of `chats::model_of` (M31-P07f). 0.0.9: `chats::agy_live_reason_of` added, the rule for one conversation of agy (M31-P02f). 0.0.8: a conversation of agy is known to be kept on this machine by the file of the home that lists it (M31-P02e); no signature changed. 0.0.7: the processes of agy are looked at as those of the other two programs are (M31-P02d); no signature changed. 0.0.6: `chats::model_of` added (M31-P03). 0.0.5: a Claude process in a chat's folder that keeps its records in another home is asked which home, by two names of its environment (M31-P02a); no signature changed. 0.0.4: `chats::homes_of` added, and a chat written a moment ago is live only while a program can be its writer (M31-P02). 0.0.3: `chats::kept::found` added (M30-P03). 0.0.2: `chats::kept` and `show_whole` added, and the list of a folder of another computer also names the Local LLM chats kept there (M30-P02). Breaking changes to public signatures or `AccountsPort` require a version bump.

## Tests

78 unit tests across `claude_home`, `native`, `native_entries_tests`, `records::tests`, `chats::{mod, agy, held, index, kept_tests, kin_tests, latest, live, model, others, seed, turns}` plus public contract tests in `tests/contract.rs`. `kept_tests` lists the records of a stand-in for `ssh` (written by `lico_testkit::stand_in`).

## Changes

0.0.30: `helpers`: extract optional `model` (up to 60 chars) for swarm members (`applied_model` -> `model` -> `desired_model`) and sub-agents (`model` -> `subagentDescriptor.model`), emitting `"model"` in `Helper::told()` only when non-empty (`M33-P107`).

0.0.29: `chats::records_of`: what the records of given conversations say of themselves: when the first words were said, whether they are a hand-over of Lico, and the models that answered (M33-P59). A conversation of before is one of the session that goes on, also when the one that ended before a change of the program is in the list after it.

0.0.28: The conversation that a session holds and the ones it went on from are read in one look at it (`chats::WentOn`): a list that is made in the moment the number changes has the card of the session too (M36-P02).

0.0.27: `claude_home::without_claude_ai`: the settings that keep the skills and the connectors of claude.ai out of a session, by the names that Claude Code wrote beside its copies (M33-P58).

0.0.26: `claude_home::retention_for`: how many days the person has their own Claude Code keep a conversation, for a session of an account whose home does not say it; `own_retention` for one on another computer (M33-P56).

0.0.24: `chats::swarm_of`: the swarm that an agy conversation of this machine coordinates, its goal, its workers with their work and their last words, and its board (M33-P40).

0.0.23: The list of the conversations of Claude Code and Codex on another computer, and the end of one, are asked of the program `lico-far` there; the names of the accounts go on its standard input and their labels stay on this computer (M33-P44). A line of a record longer than a piece is read back with each byte looked at once.

0.0.22: `chats::last_said` and the field `said_of` of `session.chats`: one conversation, with the last words of the person and of the agent, read from the end of its record or else from the log of its session (M33-P39).

0.0.21: A conversation that a session went on from (`Session::earlier`) is no card of its own: the list, the latest chat and the hint about other accounts leave it out, a search names the session (`chats::{WentOn, went_on_in, begun_by_lico, Begun}`, `Collected::went_on`). The time of a card is that of the last word said in its record, not that of the file, and to open or to close a chat does not raise it (M33-P34).

0.0.20: A program that is ending is not taken for one whose folder cannot be read, so the chat it held is free at once (M33-P10).

0.0.19: A computer that goes away while its kept chats are read is said to be away; before, the list came back without them (M31-P14).

0.0.18: `waiting` in the status of an idle agy conversation whose helpers work (M31-P10).

0.0.17: the module `helpers`: the sub-agents and the swarm of an agy conversation, read every two seconds from the files the program keeps of them, for the status of its session (M31-P07z).

0.0.16: the reply of `readback::history` says which `before` it answers (M31-P07y).

0.0.15: `claude_home::compaction_for`: the settings of the person that say when Claude Code compacts (also the window of one model), for a session of an account; `own_compaction` for one on another computer (M31-P07x).

0.0.14: `archived::settled`: an archived conversation keeps the time it was last spoken in (M31-P07w).
