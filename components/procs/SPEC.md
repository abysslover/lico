# lico-procs 0.0.1: the specification

**Purpose.** Start and stop the programs a host hosts. One long-lived thread spawns every provider process, so that the parent-death signal follows a thread that lives as long as the host and not a request thread that ends with its connection. A provider has a process group of its own and dies with its host. The providers of the host are listed with the start time of each, outside every session lock, so that a stop reaches a provider even when its session is stuck behind a lock. A signal reaches a group only while the pid is still the process that was noted. It owns no session, account, socket or policy; it is `std` and three C functions (`kill`, `prctl`, `setsid`).

The code is the host's `procs` module (`M16-P07`, taken out of `core`; used by `M23-P02` for a terminal's shell), moved without a change of behaviour (M28-P06a). Only visibility changed (five names that were `pub(crate)` are `pub`).

## Public API

| Name | Meaning |
|---|---|
| `init_spawner()` | Starts the one thread that spawns every provider. The host calls it once, first. A second call is harmless: the first spawner stays and the second thread ends at once. |
| `spawn_provider_process(Command) -> io::Result<Child>` | Starts a provider on the spawner thread, in a session of its own (so it leads a process group and a stop reaches the helpers it starts) and with `PR_SET_PDEATHSIG` = SIGKILL (no provider outlives its host), and notes it. A command that cannot start is the error of the system. |
| `spawn_agent(Command) -> io::Result<Child>` | The same spawn on the spawner thread without the provider setup and without the note: the shell of a terminal (which the terminal makes a leader itself) and the program of a session the core starts. A stopped spawner is the error `spawner stopped`. |
| `note_provider(pid)` | Lists a process of this host with its start time, and forgets the listed processes that have ended. |
| `start_time(pid) -> Option<String>` | The start time of `pid` as `/proc` says it (the 22nd field of `/proc/<pid>/stat`, counted after the last `)` because the name may hold spaces and brackets): the same for the whole life of a process, none when the process is not there. |
| `signal_group(pid, start, signal) -> bool` | Sends `signal` to the group of `pid` only while `pid` is still the process whose start time was `start` and still leads its group; `false` (and no signal) when it is not. |
| `end_listed_groups()` | Ends (SIGKILL) the group of every listed provider that is still the process that was noted and still leads its group; a pid that was reused or does not lead a group is not signalled. |

The public names are exactly these. `stat_start_group`, the statics `SPAWNER` and `PROVIDERS` and the three `extern "C"` functions are private.

## Invariants

- **One spawner thread.** Every child of `spawn_provider_process` and `spawn_agent` is created by it; a spawn before `init_spawner` is a programming error and panics (`expect("spawner")`), as it always did.
- **A provider is its own leader and does not outlive the host.** `setsid` makes its process group, and a group is what `signal_group` and `end_listed_groups` signal. The death of the host (the spawner thread) is the death of the provider.
- **A signal goes only to the process that was noted.** The start time and the leadership of the group are read from `/proc` at the moment of the signal; a reused pid, a follower of another group and a process that is gone are never signalled, so a stop can never reach the group of this host or of an unrelated process.
- **The list is the process's** (one for a host), outside every lock of a session: a stuck or poisoned session does not stop a stop.

## Dependencies

`std` only. Nothing of the host.

## Versioning

A change of which signal goes to whom, of the group a provider gets, of the parent-death rule, or of when a pid counts as the same process is a new version. The host pins `=0.0.1` (the path dependency and the receipt).

## Tests

Unit tests (`src/tests.rs`: `signal_group` and `start_time` against processes of the test's own, and a process whose name holds brackets and spaces) and three test binaries, each its own process because the list of providers is the process's: `tests/spawner.rs` (a provider leads a group of its own, an agent stays in the host's group, a command that cannot start is an error and the spawner goes on, a provider asked for by a thread that ends goes on living, a provider is a child of the host process, a provider does not outlive its host: the same test program is run as the host and killed by exiting), `tests/end_groups.rs` (the stop ends the group of every noted provider with its helpers, and touches neither a process that was not noted nor a noted one that leads no group), `tests/uninitialised.rs` (a spawn before `init_spawner` panics).
