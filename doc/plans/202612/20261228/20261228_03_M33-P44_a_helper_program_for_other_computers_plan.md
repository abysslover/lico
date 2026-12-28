# M33-P44 Plan: A Helper Program For Other Computers

- Status: agreed (decision card 43, answer A, 2026-12-28 21:47)
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Part of [M33-P26, From Python To Rust](20261228_02_M33-P26_from_python_to_rust_plan.md)

## Asked for

Lico asks other computers over `ssh`: the files of a folder, the conversations kept there, a word in them, the servers of models, a place for a file. Every such question was a script in Python, sent with the question, and needed `python3` there. All Python is to go. The owner chose a small program in Rust that is sent to that computer once and run there.

## What the owner did not approve

- Sending sign-ins or keys to that computer.
- An installation that needs the rights of an administrator.
- A change to other folders or settings of that computer.

## How it is made

| Part | What it does |
|---|---|
| `components/far` (`lico-far`) | The program. One run answers one question and ends; a conversation record is held for as long as the connection lives. It opens no port and starts nothing that stays |
| `components/ssh`, `build.rs` | Builds it for Linux on Intel or AMD (`x86_64`) and on ARM (`aarch64`), static, without a path of the computer it was built on. Its bytes are inside `lico`: about 1.3 MB for both |
| `components/ssh`, `far.rs` | Asks. When the program is not there, the answer says which processor that computer has; the program is sent, and the question is asked again. After that every question is one connection |

On the other computer it is one file, `~/.local/state/lico/far/NAME-PROCESSOR`, open to its user only. `NAME` is made from its content, so a new Lico sends a new one, and one that was sent more than 30 days ago is removed from that folder when a new one comes.

## What is said when it cannot be done

- `remote_unsupported`: another system or processor, or a home in which no program may run. The old word was `remote_python_missing`.
- `folder_missing`: the home is not there (a disk that is not mounted). It is not made.
- `remote_full`: no room on its disk. What was half written is removed.

## Limits

- No Mac and no Windows as the other computer. A Mac with `python3` did answer before.
- The program for ARM was run under an emulator, not on a real computer.
- The Rust toolchain needs the two targets once: `rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl`. The build says so when they are missing.

## Checks

- The program itself: `components/far/tests`.
- The way there, with a stand-in for `ssh` that runs the command in a home of its own: `components/ssh/src/*_tests.rs`, and with the whole Lico in `tests/stage`.
- A run against a real `ssh` server.
