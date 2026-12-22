# M29-P16 Plan: A pasted picture over 3 MiB, and the ssh tests a change of ssh selects

- Status: done (published 2026-12-22 as pull request #34; `main` at `a59c5ad`)
- Version: 1.0.2
- Branch: `phase/M29-P16-paste-large-pictures-and-ssh-selection`
- Base: `phase/M29-P15` tip (`c0e231e4`, `lico 0.9.91`)
- Target release: `0.9.92`
- Approved: the owner's chat message of 2026-12-22 ("go on") after the report of M29-P15, which named these two things as left open.

## Problem

1. `0.9.91` makes a dropped picture over 3 MiB smaller, but `Ctrl+V` of the same picture is still refused (`Paste refused: the picture is over 3 MiB or 8000 pixels on a side.`). One picture, two answers.
2. A change of `components/ssh/src/ssh.rs` or `ssh_remote.rs` does not select `tests/test_hidden_and_ssh.py`, `tests/test_ssh_accounts.py` and `tests/test_ssh_sessions_and_files.py`. The selection takes the areas of the modules of the host that name the component, and only `ssh_port` has the area `ssh`; it names `policy` alone. Adding the three files by a list would take the fan-out of `ssh.rs` from 57 to 60, over its ratchet.

## Deliverables

1. `lico-screen`: `clipboard::read_picture`, the picture of the CLIPBOARD read up to the size a dropped one may have and made to fit by `fit`.
2. The window: `Ctrl+V` of a picture uses it, on the paste thread as before, and says that the picture was made smaller.
3. `lico-host`: `ssh_port` is the one door of the socket and of the HTTP surface to the ssh component. The two surfaces name the component no more, so a change of it selects the tests of the area `ssh` and not the tests of every operation of the surfaces.
4. `tests/test_selection.py`: the three ssh files are selected by a change of `ssh.rs` and of `ssh_remote.rs`, and the ratchet of `ssh.rs` goes down.

Added while working (1.0.1), both found by trying the real thing:

5. `lico-screen`: a transfer in pieces that is refused for its size is taken to its end without being kept. `xclip` answered nothing more after such a refusal, so every later paste ran into its deadline.
6. The window: that a picture is a smaller copy is said in the line of the chip itself. The sentence of `0.9.91` stood in the place of that line and hid the chip until the next key; a refusal of an earlier paste did the same to a new chip.

## Personal data and security

- No new way in: the same selection, the same owner, the same target (`image/png`). The most that is read grows from 3 MiB to 32 MiB, on the paste thread, and is let go after the smaller picture is made; the window still holds at most 6 MiB of pictures.
- The door changes no check: the validation of a host name and the refusals are the functions they were.

## Out of scope

Kinds other than PNG on the clipboard; progressive JPEG, WebP and GIF over the limit; the other unstable tests named in the report of M29-P13.

## Checked by

| Criterion | Checked by |
|---|---|
| A picture over 3 MiB or over 8000 pixels on the clipboard comes smaller; one that fits comes byte for byte; text still wins | `components/screen/src/clipboard/tests_x.rs` |
| The chip, its sentence and the refusals in the window | `src/host/gui/src/gui/picture_tests.rs` |
| The whole way with a real window and a real owner of the clipboard | a run on a private display, its numbers in the report |
| A change of the ssh component selects the ssh tests; the fan-out is lower | `tests/test_selection.py` |
| The operations over ssh answer as before | `tests/test_hidden_and_ssh.py`, `tests/test_ssh_accounts.py`, `tests/test_ssh_sessions_and_files.py` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 `read_picture` and the window, with deliverables 5 and 6
- [x] S2 the door and the selection: `ssh_port` re-exports the functions of the component (wrappers of its own would have named the types of `lico-core` and taken `components/core/src/session.rs` from 158 to 161, over its ratchet); `ssh.rs` and `ssh_remote.rs` 57 -> 45
- [x] S3 version, documents, receipts, gate, report
