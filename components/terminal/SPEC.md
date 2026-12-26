# lico-terminal 0.0.5: the specification

**Purpose.** Open a shell on a pty, keep the emulator (`lico-vt`) that reads what the shell writes, and answer seven operations on the terminals of one host: a table of at most eight terminals, each with a reader, a scrollback and a seq that tells a watcher what changed; a close that hangs the group up first and ends it after a second; and a short list of names of the host's environment for the shell, and nothing else. It knows nothing of sessions, accounts, sockets or the host's lists of operations; the folder a terminal opens in is checked by whoever hosts it.

The code is the host's `terminal` module (`M23-P02` to `M23-P09`), moved without a change of behaviour (M28-P06d). What changed is where the host's two edges sit: the module plugged itself into the driver port and, in the one function that did, turned the type-erased handle into the host's `Shared` and asked `folders::check_folder`. The check was already given to `Terminals::run` as a function (`Host::folder`), so the component keeps `run` and `Host` and stops there: it has no `Ops` and does not depend on the driver port. The host keeps a module of 37 lines (`terminal.rs`) with the port's `Ops` for it, the downcast, `register()` and the two tests that need the host's own hubs.

## Public API

| Name | Meaning |
|---|---|
| `Terminals::new() -> Arc<Terminals>` | An empty table. A host makes one and keeps it. |
| `Terminals::run(op, request, &Host) -> Result<Map, &'static str>` | Runs a valid `op` (one of `NAMES`, with a request `valid` accepted). Replies: `open` `{tab, pid, cwd, shell, cols, rows}`; `list` `{terminals, max_terminals}`; `close` `{closed: true}`; `input` `{written}`; `resize` `{cols, rows}`; `watch` the screen, its seq, the scroll and what runs in the foreground (waits for something newer than `seq`); `text` `{text}`. Errors are the protocol's codes: `bad_request`, `unknown_op`, `unknown_tab`, `tab_limit`, `shell_missing`, `spawn_failed`, `terminal_ended`, `busy` and the host's own codes for a refused folder, which pass through unchanged. |
| `Terminals::close_all()` | Ends every terminal and releases every watch (the host is stopping). |
| `Terminals::hand_over(until) -> (Value, Vec<i32>)`, `Terminals::take_over(&Value)` | Every terminal in words and the numbers of the masters that are to stay open, for the next build of the host; and the other side, before the first operation. A reader that does not rest by `until` has its terminal closed; a screen the next build cannot read begins empty and its shell goes on. |
| `Host { folder, ssh_open, vars }`, `Host::of_process(folder)`, `Host::with_ssh(&ssh_open)` | What a terminal is started from: the host's check of a local folder (`Host::folder`), an optional SSH command builder (`Host::ssh_open` of type `SshOpen`) returning `(Command, cwd_label, shell_label)`, and the host's environment as pairs of text. `of_process` takes the process's own environment, leaving out a name or a value that is not text. |
| `NAMES` | The seven names, in this order: `terminal.open`, `.list`, `.close`, `.input`, `.resize`, `.watch`, `.text`. |
| `valid(op, request) -> bool` | The one check of a request that both doors of the host use: exactly the fields of the operation, each in its range, `tab` as `t1`, `t2`, ..., an input with its bytes as `text` or as base64 `data`, one of the two. |
| `valid_tab_id(&Value) -> bool` | `t` and a number with no leading zero, 2 to 7 characters. |
| `child_env(vars) -> Vec<(String, String)>` | The environment of a shell: the names of the short list (where things are, who and what language the person is, the display and the input method, the ssh agent's socket, the editor and pager, and the names that point a shell at the person's own start-up files), the families `LC_*` and `XDG_*`, and `LICO_SOCKET`; then `TERM=xterm-256color` and `COLORTERM=truecolor`. Names are matched in their case. No other `LICO_*` name, no `BASH_ENV`, no key the host was started with. |
| `choose_shell(asked, env_shell, is_exec) -> Result<String, &'static str>` | The shell asked for if it is an executable file, else `shell_missing` and never another; with none asked for, the person's (`SHELL`, an absolute path) and then `/bin/sh`. |
| `MAX_TERMINALS` (8), `MAX_INPUT` (65,536), `DEFAULT_SIZE` ((80, 24)) | The limits. |

The public names are exactly these. The pty, the table's rows, the encoding of keys and the reader of what runs in the foreground are private.

## Invariants

- **I1** A shell runs as the person, in a folder the host's check allowed, with the environment of `child_env` and nothing of the host's other names. No operation starts a program other than the shell that was asked for (or the person's, or `/bin/sh`).
- **I2** A table holds at most `MAX_TERMINALS`; the next `open` is `tab_limit` and a close makes room. An id (`t1`, `t2`, ...) is never used again in a table.
- **I3** A close hangs the group up, wakes a stopped shell to hear it and ends what ignores the hangup after one second; it frees the pty and releases every watch of that terminal (`unknown_tab`). `close_all` does the same for every terminal.
- **I4** Input is refused (not lost silently) with `terminal_ended` when the shell has ended, even while a program it started still holds the pty, and with `busy` when nothing reads what is written; an input is at most `MAX_INPUT` bytes.
- **I5** A watch with nothing newer than its `seq` waits (without holding the table's lock) and wakes when something changes, when the terminal ends or when it is closed.
- **I6** What runs in the foreground is read from the process's own command line and named only for a program of the known three; a shell that ended has none.
- **I7** The component does not read or write a file of the person's, does not open a socket and does not name a session: the only system calls are the pty's and the signals to the groups it started.

## Errors

The codes above, as `&'static str`; the component never panics on a request that `valid` accepted.

## Dependencies

`lico-vt` (the emulator and the keys), `lico-procs` (the spawner thread that creates every child, `spawn_agent`, `start_time`, `signal_group`, `note_provider`), `lico-util` (`base64`, `shape`, `random`) and `serde_json`. Nothing of the host and not the driver port. `external = ["sh", "sleep"]`: the tests start shell scripts of their own (`/bin/sh`) that end in `sleep`.

## Versioning

A change of an operation's fields or replies, of the environment list, of the limits, or of how a close ends a group is a new version; the host pins `=0.0.4` (the path dependency and the receipt).

## Tests

Unit tests (`src/tests.rs`, 31, and `src/tests/agent_tests.rs`, 6; moved whole with the code; and `src/tests/typed_tests.rs`, 4, the text for an agent): the encoding of keys and the mouse, the environment, the choice of the shell, the validators, and the real thing, a pty with a small shell script on the other side, run one at a time because they count the pty descriptors of the process. The contract (`tests/contract.rs`, 8, the public names only): the seven operations round trip through `run`; the folder is the one the host checks and its refusal is the reply and starts nothing; the ninth terminal and the room a close makes; `close_all` releases a waiting watch; the names and the limits written out; the validator accepts exactly the fields of each operation; the short environment; the shell asked for is never replaced. The two tests that need the host's own hubs (its list of operations and the socket-only door, and the handle that is not the host's `Shared`) are the host's (`terminal_hubs_tests`).

## Changes

0.0.5: `terminal.input` with `text` for an agent goes in as a paste, and the Enter at its end is pressed once the text stands on the screen (`typed`, `not_taken`); `data` stays the keys as they are (M31-P13).

0.0.4: `Terminals::hand_over` and `take_over`: the shells, their screens and their ids go on through a change of the host's build (M31-P12).

0.0.3: the folder is looked at before the table of the terminals is taken (M31-P07w).
