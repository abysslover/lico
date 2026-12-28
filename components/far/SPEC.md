# lico-far 0.0.1 - specification

Written in M33-P44 (the plan is `doc/plans/202612/20261228/20261228_03_M33-P44_a_helper_program_for_other_computers_plan.md`). Until then Lico sent a Python script with every question to another computer; this component is what those scripts did, as one program.

## Purpose

Do on another computer what Lico does there: list and read its folders, hold, list and search the conversation records kept there, take files that are sent, find its model servers, and read the conversations of Claude Code and Codex. `lico-ssh` puts the program there once and runs it for one question at a time.

It opens no connection to another computer, starts nothing that goes on after its answer, and never sends, asks for or stores a login. The search for model servers (`llm`) is the same code on this computer: Lico calls it as a library.

**It is not a second program of the product** (rule 9 of the component rules, one executable): its bytes lie inside `lico`, a person never starts it, and it exists as a file only on another computer. The owner chose it on 2026-12-28 (card 43).

## The program

`lico-far QUESTION ARGUMENTS...`. The exit code is 0 when it answered (a refusal is an answer) and 2 when it knows no such question, an argument is no number, or the name of an account, a kind, a record or a conversation is not one part of a path (letters, digits, `_`, `-`). Every line of an answer begins with a word of its own, because a login script there may print something before it. Texts that others on that computer must not read (the words of a search, the names of accounts) come on standard input.

| Question | Answer |
|---|---|
| `hello` | `LICO_FAR VERSION` |
| `list FOLDER 0\|1` (1: hidden names too) | `LICO_JSON={cwd, parent, items: [[name, dir\|file\|link, bytes, changed]]}` |
| `read PATH MOST` | `LICO_JSON={path, cwd, size, hex}`, the first `MOST` + 1 bytes |
| `check FOLDER` | `LICO_OK=PATH`, every link followed |
| `kept KIND FOLDER\|- TOP NOTE FIRST NAME\|-` | a line `LICO_KEPT {name, bytes, at, about, first}` for each record, then `LICO_KEPT end 0\|1` (1: more were there) |
| `find KIND NOTE FIRST SAID KEEP SECS BUDGET LINE NAMES START`, on standard input `{words, limit, after, from, accounts}` | a line `LICO_KEPT {...}` for each hit, then `LICO_KEPT end LOOKED MATCHED CUT LAST MORE CAPPED` |
| `put [[NAME, BYTES]...] DAYS`, the bytes on standard input | `LICO_OK=[PATH...]` |
| `record hold\|open\|look KIND NAME MOST QUIET` | `LICO_REC ok MADE SIZE` and the bytes; `hold` and `open` then serve `a N` (add), `c N` (cut), `n N` (note), `h` (SHA-256), `w` (nothing, still here) until standard input closes or is silent for `QUIET` seconds |
| `record remove\|held KIND NAME WAIT` | `LICO_REC ok` |
| `llm ROOT 0\|1 SECS` (1: servers of every user) | `LICO_JSON={...}`, the reply of `llm::run_as` |
| `chats FOLDER\|''`, on standard input `[[ACCOUNT, PROGRAM]...]` | `LICO_JSON={cwd, items: [{p, s, a, c, t, u}]}` |
| `turns ACCOUNT PROGRAM ID` | the last 256 KiB of that conversation, as they are |

A refusal is `LICO_ERR=CODE`, `LICO_KEPT err CODE` or `LICO_REC err CODE`.

## The library

`llm::{run, run_as, Place, HERE, THERE, BUDGET, MAX_PROBED}` and its modules `classify`, `http`, `net`; `run(&[String]) -> i32`, the program itself (Linux only).

## Invariants

- **I1** Nothing under `~/.local/state/lico` is listed or read by `list`, `read` and `check`, whatever link leads there (`folder_protected`).
- **I2** A file is opened without following a link at its last name and without waiting for a pipe; a record is read, held or removed only when it is a regular file of this user with one name, closed to everybody else, in a folder that is (`record_refused`). A conversation of Claude Code or Codex keeps the mode its program gave it.
- **I3** `put` says its paths only when every byte is there; a copy that fails takes its folder away. The folder is for its owner only, and so is every file.
- **I4** A record that is held is locked by the system: the lock is gone when the program ends, however it ends, and it ends when its input closes or is silent. What was added is on the disk before the answer; a line that could not be written whole is cut off again.
- **I5** `held` and `look` make, write and remove nothing.
- **I6** Every question reads a bounded number of bytes and names. A search that ends early says what cut it and where the next one starts, so no record is passed over.
- **I7** An account that is not named is not read.
- **I8** A read that the system interrupts is taken up again until its time is over (`llm::http`): it is not the end of the connection.
- **I9** With the variable `LICO_FAR_STEPS` each look at the clock of a search is one second after the one before. It is for tests: a call of three seconds then ends at the 127th line of a record, whatever the load of the machine is.
- **I10** A write that fails, for a full disk or a limit on the size of a file, leaves nothing half written: a line is cut off again, the files of a copy are removed with their folder.

## How it is built

`components/ssh/build.rs` builds it for `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` with the profile `far` (small, one file, no library of the system) and puts the bytes into `lico`. The linker is the one Rust brings, so no other tool is needed. No path of the building computer is in it.

## Dependencies

`lico-util` and `serde_json`. `external = ["mkfifo", "sh"]` for tests.

## Tests

`tests/contract.rs`: the program itself, a run for each question, in a home of its own; `tests/interrupted_read.rs` pins I8; the unit tests are those of `llm` and of the word for a full disk. What another version of Lico relies on is pinned from the other end by the tests of `lico-ssh`, which run this program through a stand-in for `ssh`.
