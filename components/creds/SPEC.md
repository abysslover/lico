# lico-creds 0.0.7: the specification

**Purpose.** Manage Lico credentials fail-closed via the desktop Secret Service (`org.freedesktop.secrets`) and an owner-only metadata index. Secrets never appear on command lines, in metadata files, or in logs; they enter `lico-cred` on standard input and leave only on standard output to callers (`helper`, `broker`).

## Modules and Public API

| Module | Key Exports |
|---|---|
| `dbus` | `Value`, `byte_array`, `wipe`, `Error` (`NoBus`, `Remote`, `Protocol`), `Conn` (`session`, `call`) |
| `keyring` | `Error` (`NoBus`, `NoService`, `NoDefault`, `Locked`, `NotFound`, `Failed`, `action`, `exit_code`), `Store` (`open`, `set`, `get`, `delete`, `services`: the names in the attribute `service` with the number of their entries, no secret), `wipe_secret` |
| `creds` | `file`, `random_ref`, `list`, `add`, `find`, `remove` |
| `credcmd` | `run(args: Vec<String>)` (`status`, `list`, `add`, `remove`, `broker`, `helper`, `services`, `gate --service NAME...`: one client on standard input) |
| `gate` | `valid_name`, `MAX_NAMES` (32), `MAX_NAME` (128 bytes), `serve_with_refresh(client, keyring, names, refresher)`; inside the component `serve(client, keyring, names)`: a bus with the Secret Service alone, for reading alone, and of it only the entries whose `service` is one of the names |
| `gh_refresh` | (non-Windows) `SKEW_SECS` (600), `COOLDOWN_SECS` (60), `REFRESH_WAIT_SECS` (60), `refreshable_host`, `parse_rfc3339_unix`, `needs_refresh`, `GhRefresh`, `HostGhRefresher`: host-side serialized refresh of expiring plaintext `gh:_refreshable:<host>` records when `gh:<host>` is also allowed |

Private to the component (0.0.3, M30-P18): `dbus::session_stream(address, runtime_dir)` says where the bus is found from the two values of the environment, `Conn::over(stream)` makes a connection of a stream that is already open, `Store::over(conn)` a store of a connection. `Conn::session()` and `Store::open()` are those with the environment read; no name and no answer of the public API changed.

## Invariants

- **Fail-closed keyring.** If the session bus, Secret Service, or default unlocked collection is unavailable, `keyring::Store::open` returns a structured `Error` and stores nothing anywhere else.
- **Owner-only metadata.** `creds` creates its directory with mode `0700`, lock and temporary/final files with mode `0600`, synchronizes writes with `flock`, and replaces `credentials.json` atomically via `rename`.
- **Memory hygiene.** `dbus::wipe` and `keyring::wipe_secret` volatile-zero buffers that held secrets; `credcmd::run` sets `PR_SET_DUMPABLE = 0`.
- **An interrupted read is not a missing bus** (0.0.2, M30-P07). The connection to the bus has a time limit, and the system does not go on with such a read by itself when the process was stopped and went on, when the computer slept and woke, or when a child of the process ended while the thread that started it had its signals blocked (the C library blocks them while it starts a child or a thread). The answer to the authentication is read again after such a read; before 0.0.2 it was `NoBus`, which reads as a desktop without a keyring. (The messages after it are read by `read_exact`, which reads again by itself.)
- **A structure with nothing in it is refused** (0.0.3, M30-P18). An answer that names an array of structures without a member (`a()`) with a length that is not zero was read without an end, one empty value after the other, each kept in memory: a member of nothing takes no byte, so the place in the message never reached the end of the array. The reader refuses the signature `()` by the word `empty struct`, as the wire's own rule does. Found by reading the reader for the tests of this version; no service is known to send it.
- **Where the bus is found** (stated by tests since 0.0.3). The address of `DBUS_SESSION_BUS_ADDRESS` when it is not empty (`unix:path=` or `unix:abstract=`, the first of a list that connects; `%xx` in it is a byte); else the socket `bus` in the folder of `XDG_RUNTIME_DIR`; with neither, `NoBus`.

- The gate passes on only the calls it names: a session of the service, the search, the secrets and the properties of allowed entries. Everything else is refused with `AccessDenied`; an entry that is not allowed is answered as one that is not there and is in no list. `Unlock` is answered with what is open already and unlocks nothing.

## Dependencies

`serde_json` (`=1.0.154`, `std` feature only) and `std`.

## Tests

No test reaches a bus or a keyring of the machine, and no real secret is used.

- `src/test_support.rs`: a stand-in bus written by its own hand (it never uses the writer or the reader it stands opposite to), a stand-in Secret Service on it, and a folder of the test.
- Unit tests of the wire (`src/dbus_tests.rs`, 16): what each value is written as, byte for byte; what is read from which bytes and what is refused by which word; the address of a bus; where the bus is found; the greeting as its 128 bytes; a refused authentication; the answer that ends a call; the answer of the bus read across interrupted reads.
- Unit tests of the keyring (`src/keyring_tests.rs`, 6), each against the stand-in service at the other end of a pair of streams: the calls of `get`, `set` and `delete` as their bytes, and each error by its name.
- Unit tests of the gate (`src/gate_tests.rs`, 9): a client at one end, a stand-in keyring with an allowed and another entry at the other.
- Unit tests of the command (`src/credcmd_tests.rs`, 10 and the entry they start): each runs the command in a process of its own whose two variables of the environment the test set, and judges the code it ended with and what it wrote.
- Unit tests in `creds.rs` (2): `0700`/`0600` mode enforcement under `umask(0o022)` across lock/save/add paths; the lock is taken on its file as it stands.
- Contract tests in `tests/contract.rs` (3): metadata CRUD (`add`, `find`, `list`, `remove`), `random_ref` format/uniqueness, `dbus::Value` signature/marshaling helpers, `dbus::wipe`, and `keyring::Error` exit codes/actions.
- The four source files are held by these tests (`tests/solid.toml`, M30-P18): a small fault inside any of them is noticed here.

## Changes

0.0.7: `gh_refresh` and `gate::serve_with_refresh`: transparent host-side auto-refresh for expiring plaintext `gh:_refreshable:<host>` entries when `gh:<host>` is also allowed, serialized by `flock` with cooldown and bounded wait without killing rotating refreshes (M33-P85).

0.0.5: `Store::entries` and `Store::put` with the commands `entries` and `put`: whose entries a service has, and one that is renewed or made (M33-P29).

0.0.4: `gate`: a client reads the entries of the allowed services and nothing else; `Store::services` (M33-P28).
