# lico-procs 0.0.3: the specification

**Purpose.** Start and stop the programs a host hosts, and keep them while the host becomes another build of itself. One long-lived thread spawns every provider process, so that the parent-death signal follows a thread that lives as long as the host and not a request thread that ends with its connection. For a host it is the main thread, and the same thread replaces the program (`renew`): the signal follows the thread, so the programs go on. A provider has a process group of its own and dies with its host. The providers of the host are listed with the start time of each, outside every session lock, so that a stop reaches a provider even when its session is stuck behind a lock. A signal reaches a group only while the pid is still the process that was noted. It owns no session, account, socket or policy; it is `std` and seven C functions (`kill`, `prctl`, `setsid`, `poll`, `fcntl`, `waitpid`, `memfd_create`).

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
| `run_as_spawner(body) -> !` | The calling thread becomes the spawner and `body` runs on a thread of its own; when `body` returns, the process ends. A host calls it from `main` in the place of `init_spawner`. |
| `renew(Command, keep) -> io::Error` | The process becomes `Command` in place, by the spawner thread, with the descriptors `keep` open in it: the pid and the children stay. Returns only when it could not, with the descriptors closed on `exec` again. |
| `Gate` (`new`, `shut`, `is_shut`, `wait(fd)`, `enter`, `next(fd)`, `inside`), `Pass`, `DOORS`, `PIPES` | Something that is open and is shut once. `wait` ends when the descriptor has something or the gate is shut; `enter` begins a piece of work that `inside` counts until its `Pass` is dropped, and is none once the gate is shut. `DOORS` is for the connections of the host, `PIPES` for the pipes of its programs. |
| `pipes(input, output) -> (Pipes, Input, Output)`, `LAST`, `LINE_WAIT` | The two ends of a program for the threads that serve them. With `PIPES` shut, `Output` rests between two lines (a line it is inside is read to its end, for `LINE_WAIT` at most, and not a byte further); `Input::line(LAST)` rests after all that was given before. `Pipes::read_out` and `written_out` wait until they rest; false when the program ended. |
| `rest() -> !` | The calling thread stops for good, with what it holds still open. |
| `adopt(fd)`, `carry(bytes)`, `carried(fd)` | A descriptor the build before left, owned and closed on `exec` again; bytes in memory behind a descriptor (no file holds them), and their other side. |
| `children()`, `reap(pid)`, `end_unnamed(&[pid])` | The children of this process now; the end of a child by its number, whichever build started it (its exit code, or 128 and the signal); the end of those that no `note_provider` named. |

The public names are exactly these. `stat_start_group`, the statics `SPAWNER` and `PROVIDERS` and the `extern "C"` functions are private.

## Invariants

- **One spawner thread.** Every child of `spawn_provider_process` and `spawn_agent` is created by it; a spawn before `init_spawner` is a programming error and panics (`expect("spawner")`), as it always did.
- **A provider is its own leader and does not outlive the host.** `setsid` makes its process group, and a group is what `signal_group` and `end_listed_groups` signal. The death of the host (the spawner thread) is the death of the provider.
- **A signal goes only to the process that was noted.** The start time and the leadership of the group are read from `/proc` at the moment of the signal; a reused pid, a follower of another group and a process that is gone are never signalled, so a stop can never reach the group of this host or of an unrelated process.
- **The list is the process's** (one for a host), outside every lock of a session: a stuck or poisoned session does not stop a stop.
- **No line is cut by a change.** A thread at a pipe of a program comes to rest only between two lines, and what was not read stays in the pipe for the next build.
- **A descriptor is open over an `exec` only for the change itself**, and only when it was named.

## Dependencies

`std` only. Nothing of the host.

## Versioning

A change of which signal goes to whom, of the group a provider gets, of the parent-death rule, or of when a pid counts as the same process is a new version. The host pins `=0.0.2` (the path dependency and the receipt).

## Tests

Unit tests (`src/tests.rs`: `signal_group` and `start_time` against processes of the test's own, and a process whose name holds brackets and spaces) and three test binaries, each its own process because the list of providers is the process's: `tests/spawner.rs` (a provider leads a group of its own, an agent stays in the host's group, a command that cannot start is an error and the spawner goes on, a provider asked for by a thread that ends goes on living, a provider is a child of the host process, a provider does not outlive its host: the same test program is run as the host and killed by exiting), `tests/end_groups.rs` (the stop ends the group of every noted provider with its helpers, and touches neither a process that was not noted nor a noted one that leads no group), `tests/uninitialised.rs` (a spawn before `init_spawner` panics). `tests/hand.rs` holds the hand-over in one test, because each gate is the process's and is shut once: the two ends of a program rest between lines and nothing is lost, what comes after the doors were shut stays where it is, a child is waited for by its number, and what goes over in memory comes back whole. The change itself is held by the host's tests (`tests/stage/tests/all/host/host_replacement.rs`).

## Changes

0.0.2: the hand-over (`run_as_spawner`, `renew`, the gates, `pipes`, `carry`): a host becomes another build of itself and its programs go on (M31-P12).
