# M29-P16 Report: A pasted picture over 3 MiB, and the ssh tests a change of ssh selects

- Status: done (published 2026-12-22 as pull request #34; `main` at `a59c5ad`)
- Version: 1.0.1
- Plan: [20261222_01_M29-P16_paste_large_pictures_and_ssh_selection_plan.md](../../../plans/202612/20261222/20261222_01_M29-P16_paste_large_pictures_and_ssh_selection_plan.md) (1.0.1)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P16-paste-large-pictures-and-ssh-selection`
- Base: `phase/M29-P15` tip (`c0e231e4`, `lico 0.9.91`)
- Program version: `0.9.92`

The two things the report of M29-P15 left open, and two defects found by trying the real thing.

## What the person gets

| What is pasted with `Ctrl+V` (a Claude chat, a chat of a local model) | 0.9.91 | 0.9.92 |
|---|---|---|
| A picture up to 3 MiB and 8000 pixels a side | the chip, byte for byte | the same |
| A larger PNG, up to 32 MiB and 25 million pixels | refused | the chip of a smaller copy |
| A still larger one | refused | refused: `Paste refused: the picture is too large to make smaller.` |
| Any picture after one that was refused for its size, with `xclip` as the other program | nothing for 2 s, then `Paste: the owner of the selection did not answer.`, every time | read as usual |

The line under the box is the line of the chip, and it says that the picture is a smaller copy: `[picture 2366 KiB, 1024x788, made smaller] - Esc removes it`. It stays as long as the chip does. Nothing is sent before Enter. The picture that the program gets is the smaller copy.

## Found by trying it, and mended

1. **After a refusal for size the other program stayed silent.** A picture over the limit comes in pieces. The reader stopped at the limit, and `xclip` waited for the rest to be taken: it answered no later request until its content was replaced. With the limit of 3 MiB this was already so in `0.9.91`. The reader now takes the rest without keeping it (it asks for the size of each piece only), until the empty piece or the deadline. First written as a failing test (`timeout ... within 3000 ms`), then mended.
2. **The chip was hidden behind its own news.** `0.9.91` said `The picture was made smaller to fit.` after a drop, in the place where the line of the chip is drawn, so the chip (its size, and that Esc removes it) could not be seen until the next key. The picture of the window showed it: a sentence and no chip. A refusal of an earlier paste hid a new chip in the same way. Now the line of the chip carries the words, and a new chip takes the place of what an earlier paste said. The dropped picture of `0.9.91` is mended with it, because both go one way.

## Measured: the paste, with a real other program

`xclip` owns the clipboard of a private display (`Xvfb`), a release build of the reader, three runs each. Nothing of the owner's desktop was touched.

| Picture on the clipboard | Read alone | For a chat | Highest memory |
|---|---|---|---|
| 2304x2304 PNG, 29,438,143 bytes | 0.042 to 0.045 s, 29 pieces | 2,665,171 bytes, 1024x1024, in 1.14 to 1.16 s | 111 MiB |
| 11520x2160 PNG, 220,261 bytes | refused (over 8000 pixels a side) | 10,550 bytes, 1568x294, in 0.98 to 1.01 s | 294 MiB |
| 4000x3000 PNG, 65,432,947 bytes | refused in 0.055 to 0.057 s | refused in 0.054 to 0.059 s | 37 MiB |
| 6000x4000 PNG, 125,111,053 bytes | refused in 0.067 to 0.071 s | refused in 0.063 to 0.073 s | 37 MiB |

Before the first mend the same table read `timeout` after 2.01 s for every read that followed a refusal.

The window itself, with a private host and display (`tests/test_picture_paste.py`): a 1300x1000 picture over 3 MiB becomes the chip 1024x788 of 2,366 KiB, one of 9000x12 the chip 1568x2, and the line of the chip is on the picture of the window.

## A change of the ssh component selects the ssh tests

| A change of | Test files before | After | The three ssh files |
|---|---|---|---|
| `components/ssh/src/ssh.rs`, `ssh_remote.rs` | 57 | 45 | not selected -> selected |
| `components/ssh/src/policy.rs`, `lib.rs` | 60 | 45 | selected -> selected |
| `components/ssh/src/ssh_put.rs` | 5 | 5 | - |
| `components/core/src/session.rs` | 158 | 158 | not selected, as before |

- The socket (`ipc.rs`) and the HTTP surface (`http_api.rs`) named the component 15 times. They now name the host's `ssh_port` only, which hands the six functions on unchanged. No check and no answer is another one.
- The 15 files that are no longer selected are the tests of every operation of the two surfaces (`client_integration`, `control_parity`, `first_view`, `frame_cost`, `host_control`, `host_core`, `host_resources`, `hostile`, `identity`, `install_seam_absent`, `korean_ime`, `protocol_conformance`, `single_executable`, `stale_host`, `view_lifecycle`). None of them names ssh or a folder operation over it.
- The ratchet of `ssh.rs` is 45 now (was 57), `ssh_remote.rs` has one too, and the selection test asserts that the three files are selected.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `20261222-122719` (`suite run --changed --receipts`) | 734 tests, 143 files, 3 jobs held by a receipt | **734 passed, no limit broken** | 132.8 s, 1,032.7 MiB (build 1,303.1 MiB) |

- The limit of 180 s is for a cold run of the whole suite. This run was not one, so the limit was not judged. The acceptance run before the merge was made on 2026-12-22 (`1 passed` in 164.22 s on two clean clones) and the phase was published as pull request #34.

- Unit tests: `lico-screen` 61 passed (60 before; recorded in its receipt), `lico-gui` 722 passed, `lico-host` 400 passed (12 ignored, as before).
- The tests of ssh and of the selection, 75 tests in 7 files, passed in 45.8 s; the window tests of paste and drop, 25 tests in 4 files, in 33.3 s.
- 3 components tested and recorded anew (`lico-screen 0.0.6`, and its users `lico-screen-tools`, `lico-cli`). `cargo xtask verify`: every receipt matches. `cargo check --workspace --all-targets`: no warning.
- New tests: 1 and 1 extended in `clipboard/tests_x.rs`, 1 in `picture_tests.rs`, 1 window loop in `tests/test_picture_paste.py`, 1 assertion and 2 ratchets in `tests/test_selection.py`.
- `tests/budget.toml` is not changed. No ratchet was raised.

## Limits

- **Highest memory while a large picture is made smaller: up to 294 MiB for a short time** (a picture of 25 million pixels is decoded whole), on a thread beside the window, and given back afterwards. The dropped picture of `0.9.91` costs the same. The window keeps at most 6 MiB of pictures as before.
- Only a PNG on the clipboard is read. A program that offers a JPEG alone gets `Nothing to paste: only text and PNG pictures can be pasted.` as before.
- Over 32 MiB or 25 million pixels: refused.
- A change of `components/core/src/session.rs` still does not select the three ssh files. Selecting them would take its ratchet from 158 to 161; that is a decision of the owner and was left as it is.
- A change of `ipc.rs` itself selects no ssh test (it did not before either).
- `tests/test_selection.py` has 799 of 800 lines and `src/lico_measure/testmap.py` 800: the next change of either needs a split first.
- Not tried on the owner's own desktop (GNOME, the real clipboard of Chrome or of a picture viewer).
