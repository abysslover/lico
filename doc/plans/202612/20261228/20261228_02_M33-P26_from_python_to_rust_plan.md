# M33-P26 Plan: From Python To Rust

- Status: agreed in its direction (the owner's words of 2026-12-28), begun
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)

## Asked for

The owner on 2026-12-28: the folder `src` shows where the Python is; go on in the direction of a repository that is wholly Rust.

## The rule (decision card 6, answer A)

No check goes because it is written in Python. A Python test is deleted when a Rust test catches the same fault, and that is shown once by putting the fault in. No criterion is lowered, no check is skipped.

## The steps

| Step | What | Python left in `src`, about | In `tests`, about |
|---|---|---|---|
| 1 (this phase) | The scripts of the measurements of M01 and later, the reference host, and the tests that only tested those scripts go. What in them guards the product becomes Rust | 570 KB | 2.8 MB |
| 2 | A kit in Rust for tests with the real program: start it in a private folder, speak to its socket, read its log; a window on a private X server, its state, its keys and its pixels (today `rig`, `p02`, `captures`, `ime`, `xpixel`) | the same | the same |
| 3 | The stand-ins of Claude, Codex and agy as Rust programs, held to the same recorded fixtures | 460 KB | the same |
| 4 | The tests of the host without a window, file by file, with the schema of the protocol (`lico_protocol`) as a Rust module | 340 KB | 1.9 MB |
| 5 | The tests with a window, file by file | 260 KB | 0.2 MB |
| 6 | The runner itself (`suite`, `testmap`, `receipts`, `solid`, `ledger`, `drift`, `notices`) into `cargo xtask`, last: it runs what the steps before it move | 0 | 0 |

Steps 2 to 5 can go on beside the Windows version (M34): they change no program. The Windows version comes first where both want the same hours.

## Limits

- The figures are of today's files, not a promise. A Rust test is not always shorter.
- The tests are the larger part by far: about five sixths of the Python.
