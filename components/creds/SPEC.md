# lico-creds 0.0.1: the specification

**Purpose.** Manage Lico credentials fail-closed via the desktop Secret Service (`org.freedesktop.secrets`) and an owner-only metadata index. Secrets never appear on command lines, in metadata files, or in logs; they enter `lico-cred` on standard input and leave only on standard output to callers (`helper`, `broker`).

## Modules and Public API

| Module | Key Exports |
|---|---|
| `dbus` | `Value`, `byte_array`, `wipe`, `Error` (`NoBus`, `Remote`, `Protocol`), `Conn` (`session`, `call`) |
| `keyring` | `Error` (`NoBus`, `NoService`, `NoDefault`, `Locked`, `NotFound`, `Failed`, `action`, `exit_code`), `Store` (`open`, `set`, `get`, `delete`), `wipe_secret` |
| `creds` | `file`, `random_ref`, `list`, `add`, `find`, `remove` |
| `credcmd` | `run(args: Vec<String>)` (`status`, `list`, `add`, `remove`, `broker`, `helper`) |

## Invariants

- **Fail-closed keyring.** If the session bus, Secret Service, or default unlocked collection is unavailable, `keyring::Store::open` returns a structured `Error` and stores nothing anywhere else.
- **Owner-only metadata.** `creds` creates its directory with mode `0700`, lock and temporary/final files with mode `0600`, synchronizes writes with `flock`, and replaces `credentials.json` atomically via `rename`.
- **Memory hygiene.** `dbus::wipe` and `keyring::wipe_secret` volatile-zero buffers that held secrets; `credcmd::run` sets `PR_SET_DUMPABLE = 0`.

## Dependencies

`serde_json` (`=1.0.154`, `std` feature only) and `std`.

## Tests

- Unit test in `creds.rs`: `0700`/`0600` mode enforcement under `umask(0o022)` across lock/save/add paths.
- Contract tests in `tests/contract.rs`: metadata CRUD (`add`, `find`, `list`, `remove`), `random_ref` format/uniqueness, `dbus::Value` signature/marshaling helpers, `dbus::wipe`, and `keyring::Error` exit codes/actions.
