# lico-ssh 0.0.4: the specification

**Purpose.** Agentless SSH config discovery and non-interactive probing (`ssh`), bounded remote SSH execution with an inverted host policy port (`ssh_remote`, `policy`), the copy of files to the temporary folder of the other computer (`ssh_put`), the conversation record kept in the home of the other computer (`ssh_record`), and local/remote LLM endpoint discovery (`llm`). `llm::tool` stays in `lico-host` as the thin agent-tool approval adapter.

## Public Modules

| Module | Role |
|---|---|
| `ssh` | SSH config discovery and host reachability probe: `MAX_SSH_CONFIG_BYTES`, `MAX_SSH_HOSTS`, `SSH_PROBE_TIMEOUT_SECS`, `REMOTE_PATH_EXPORT`, `SshHost`, `valid_ssh_host`, `ssh_base_command`, `ssh_terminal_command`, `ssh_tunnel_command`, `discover_hosts`, `ssh_hosts`, `ssh_check`, `ssh_check_within`. |
| `policy` | Host dependency-inversion trait port `HostPort` supplying `provider_variable`, `valid_model`, `valid_effort`, `max_entries`, `max_preview_bytes`, `is_html_name`, `uses_system_opener`, `decode_utf8_preview`, and `sanitize_preview_text`. |
| `ssh_remote` | Bounded remote execution and SSH session/folder helpers: `REMOTE_OP_TIMEOUT_SECS`, `shell_quote`, `valid_account_id`, `sanitize_ssh_env`, `run_ssh_bounded`, `map_remote_err_pub`, `folder_list`, `folder_read`, `check_remote_folder`, `folder_git`, `prepare_remote`, `ensure_remote_workspace`, `remote_login_command`, `remote_claude_command`, `remote_codex_command`. |
| `ssh_put` | Copies of files for a session that works on the other computer: `PUT_MAX_FILES` (32), `PUT_MAX_BYTES` (256 MiB), `PUT_TIMEOUT_SECS` (120), `Outgoing`, `put_files`, `put_files_within`. |
| `ssh_record` | The record of a conversation whose work is done on the other computer, kept in its home and held over one connection: `Timing`, `TIMING` (start 15 s, answer 10 s, a word every 20 s, the far end leaves after 75 s without one), `valid_record_name`, `hold`, `hold_within`, `Found { held, bytes, created }`, `Held::{add, cut, sha256}`, `Removal`, `removal`, `remove`. |
| `llm` | Local and SSH-remote OpenAI/Ollama endpoint discovery: `MAX_PROBED`, `BUDGET`, `set_proc_root`, `proc_root`, `discover`, `run`, plus `remote::discover`. |

## Invariants

- **I1** `lico-ssh` depends only on `lico-core`, `lico-util`, `serde_json`, and `std`; host validation and preview rules are injected via `policy::HostPort` rather than importing `hostd`.
- **I2** Every SSH alias passes `valid_ssh_host` and is placed after `--`; non-interactive helpers use `-T -o BatchMode=yes` with sanitized environment (`sanitize_ssh_env`), and `ssh_terminal_command` uses `-t` with shell-quoted `remote_cwd`.
- **I3** Remote commands and LLM probes enforce explicit byte caps, timeouts, and process-group reaping on timeout.
- **I4** `ssh_put` uses one connection: a `python3` receiver there makes a new folder `lico-files-*` (0700, files 0600) in that computer's temporary folder, takes names and sizes as arguments and the bytes on its standard input, and answers with the paths only when every byte is there. A copy that fails leaves no folder behind. A name is one path component; two files of one name get two names. Folders `lico-files-*` of the same user that are older than 7 days are removed at the next copy; no other file there is touched.
- **I5** `ssh_record` keeps a record at `<state>/lico/kept/<kind>/<name>.jsonl` under the home of the other computer (`XDG_STATE_HOME` there, else `~/.local/state`). The far end is a `python3` script that Lico sends each time. It makes the folder for its owner only and refuses one that others can enter; it opens the file without following a link and refuses anything but a regular file of that user with one name, closed to everybody else (`record_refused`); it takes an exclusive lock of the far system on it (`record_held` when another has it), so the lock is gone when the far end ends, however it ends. `kind` and `name` are lower-case letters, digits, `_` and `-` (64 at the most, no leading `-`): never a path.
- **I6** What `add` was given is written and synced there before it answers; a line that could not be written whole is cut off again there. An answer that does not come within `Timing::answer_secs` ends the connection (`ssh_unreachable`): what was asked may or may not have been done, and the record is no longer held. Everything said to the far end is written by a thread of its own, so a connection that takes nothing more stops no caller. A connection that was cut without a word frees the lock after `Timing::quiet_secs`.
- **I7** `remove` waits for a record that another holds, for the seconds it is given at the most, by the far system's own wait: it goes on the moment the holder lets go. A record that is not there is removed. `removal` makes the command with the host's settings and `Removal::run` runs it on any thread.

## Dependencies

`lico-core`, `lico-util`, `serde_json`, and `std`. `external = ["python3", "sh"]` for tests.

## Tests

Unit tests live in `ssh`, `ssh_remote`, `ssh_put`, `ssh_record` (6, with a stand-in for `ssh` that runs the far end in a home of its own), `llm`, `llm/classify`, `llm/http`, `llm/net`, and `llm/remote`. Contract tests in `tests/contract.rs` verify SSH alias/config parsing, command construction via `HostPort`, and local/remote LLM discovery classification.
