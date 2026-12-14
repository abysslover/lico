# lico-sandbox-runner 0.0.1 - specification

## Purpose

Provide Lico's host-side driver for an owner-configured generic sandbox runner CLI (`SBX-01..04`). Reads profiles strictly from an owner-only `<state_dir>/sandboxes.json` configuration file, validates runner binaries and positional CLI arguments, builds POSIX-quoted interactive `tui`/`shell` commands for Terminal tabs, and runs non-interactive subcommands with environment sanitization, output caps, timeouts, concurrency limits, and process-group teardown.

## Public API

| Name | Meaning |
|---|---|
| `Profile`, `Error` (`ConfigInsecure`, `ConfigInvalid`, `RunnerInvalid`, `UnknownProfile`, `Busy`, `Timeout`, `SpawnFailed`) | Profile record and fail-closed error variants (`.code()` returns wire error word). |
| `load_profiles(state_dir)` / `find_profile(state_dir, id)` | Load and validate `<state_dir>/sandboxes.json` and runner executables (`SBX-01`). |
| `valid_id`, `valid_net`, `valid_rel_path`, `valid_tui_mode` | Strict input allow-listing (`^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`, `off`/`allowlist`/`web`, traversal-free relative paths, `tui`/`shell`). |
| `posix_quote`, `build_tui_cmd` | Safe POSIX single-quoting and interactive `<runner> <tui|shell> <job_id> [--net <net>]` command builder. |
| `JobRow`, `InspectData`, `parse_list`, `parse_inspect` | Parsers for runner `list` tables and `inspect` reports. |
| `RunOutput`, `list`, `new_job`, `push`, `run_job`, `inspect`, `pull`, `clean`, `stop_all` | Subprocess wrappers using sanitized env, bounded caps (`128 KiB` stdout / `64 KiB` stderr), `<= 4` concurrent `run` jobs, and `kill(-pgid, SIGKILL)` on timeout or `stop_all()`. |

## Invariants

- **SBX-01**: `<state_dir>/sandboxes.json` is opened with `O_NOFOLLOW | O_CLOEXEC`, must be a regular file `<= 64 KiB` owned by current `euid` with `mode & 0o077 == 0`. Missing file yields an empty list; symlink/perm/ownership mismatch fails closed with `ConfigInsecure`; malformed JSON or schema fails with `ConfigInvalid`. Every runner path must be an absolute regular file owned by current `euid`, not group/world writable (`mode & 0o022 == 0`), and executable (`mode & 0o111 != 0`), else `RunnerInvalid`.
- **SBX-02**: Only generic CLI subcommands (`list`, `new`, `push`, `run`, `inspect`, `pull`, `clean`, `tui`, `shell`) with allow-listed positional arguments are constructed.
- **SBX-04**: Subprocess calls clear env and keep only safe desktop/SSH session keys, run in a new session (`setsid`) with `PR_SET_PDEATHSIG(SIGKILL)`, cap stdout/stderr (`128 KiB` / `64 KiB`), kill the full process group on timeout/`stop_all()`, and reject a 5th concurrent `run_job` with `Error::Busy`.

## Dependencies and budget

`lico-util` (`O_NOFOLLOW`), `serde_json`. `external = []`. Budget: `256 MiB`, `30 s`.
