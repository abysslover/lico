# lico-creds 0.0.2: the specification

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
- **An interrupted read is not a missing bus** (0.0.2, M30-P07). The connection to the bus has a time limit, and the system does not go on with such a read by itself when the process was stopped and went on, when the computer slept and woke, or when a child of the process ended while the thread that started it had its signals blocked (the C library blocks them while it starts a child or a thread). The answer to the authentication is read again after such a read; before 0.0.2 it was `NoBus`, which reads as a desktop without a keyring. (The messages after it are read by `read_exact`, which reads again by itself.)

## Dependencies

`serde_json` (`=1.0.154`, `std` feature only) and `std`.

## Tests

- Unit test in `dbus.rs`: the answer of the bus is read across interrupted reads; a bus that ends in the middle of its line, or never ends it, is `NoBus`.
- Unit test in `creds.rs`: `0700`/`0600` mode enforcement under `umask(0o022)` across lock/save/add paths.
- Contract tests in `tests/contract.rs`: metadata CRUD (`add`, `find`, `list`, `remove`), `random_ref` format/uniqueness, `dbus::Value` signature/marshaling helpers, `dbus::wipe`, and `keyring::Error` exit codes/actions.
