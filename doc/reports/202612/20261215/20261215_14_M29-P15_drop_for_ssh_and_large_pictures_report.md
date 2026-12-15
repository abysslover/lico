# M29-P15 Report: Files dropped onto a chat of another computer, and pictures over 3 MiB

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_14_M29-P15_drop_for_ssh_and_large_pictures_plan.md](../../../plans/202612/20261215/20261215_14_M29-P15_drop_for_ssh_and_large_pictures_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P15-drop-for-ssh-and-large-pictures`
- Base: `phase/M29-P14` tip (`31aea446`, `lico 0.9.90`)
- Program version: `0.9.91`

## What the person gets

| What is dropped | A chat that works here | A chat that works on another computer (ssh) |
|---|---|---|
| Files | their paths in the box | copied there, the paths of the copies in the box |
| A picture up to 3 MiB (Claude, local model) | the chip | the chip |
| A larger PNG or baseline JPEG (Claude, local model) | the chip of a smaller copy, and a line that says so | the same |
| A larger progressive JPEG, WebP or GIF | its path, and a line that says so | the path of its copy, and the line |
| A folder | its path | refused with a sentence |

While files are copied, `Copying to HOST ...` stands under the box and the window goes on working. The paths go only into the chat the files were dropped on. Nothing is sent before Enter.

## The owner's case, with the real programs

A private window and host, the real `ssh`, the real computer and local model of the owner's trial, and harmless files.

| Step | Result |
|---|---|
| Drop of a text file with a blank in its name and a file of 20,000,000 bytes | both paths in the box after 0.71 s and 0.72 s (two runs) |
| SHA-256 there | equal to the files here, both runs |
| The folder there | mode 700 |
| The model was asked what the text file says | it opened the path with its terminal tool and the sentence of the file was in the output |
| The test copies there | removed by hand, none left |

Why the chat of the owner asked for a path at all is not proven. The likely reason is a picture over 3 MiB, which `0.9.90` did not attach.

## A smaller picture: time and memory

Release build, one run each.

| Picture | Before | After | Time | Highest memory |
|---|---|---|---|---|
| A real 2304x2304 PNG | 4,822,554 bytes | 2,717,983 bytes, 1568x1568 | 0.88 s | 43 MiB |
| A 2496x1664 PNG | 6.68 MB | 2.40 MB | 0.78 s | not noted |
| A synthetic JPEG of 24 million pixels | 14.8 MB | 2.48 MB, 1280x853 | 2.0 s | 119 MiB |
| A progressive JPEG of 24 million pixels | - | not decoded, goes in as its path | - | - |

The memory is used on a thread beside the window and given back afterwards.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `20261215-175444` (`suite run --changed --receipts`) | 897 tests, 194 files, 52 jobs held by a receipt | **897 passed, no limit broken** | 196.5 s, 1,171.7 MiB (build 1,245.5 MiB) |

- The limit of 180 s is for a cold run of the whole suite. This run was not one, so the limit was not judged.
- 16 components tested and recorded anew. `cargo xtask verify`: every receipt matches. `cargo check --workspace --all-targets`: no warning.
- New tests: 5 in `fit_tests.rs`, 4 in `ssh_put_tests.rs`, 3 in `file_place_tests.rs`, 3 in `drop_ui_tests.rs`, 2 in `lico-host-fs`, 1 window test.
- `tests/budget.toml` is not changed.
- The picture crates run at the speed of the product in the test builds: one unit test took 11.7 s before and 1.2 s after.

## Found on the way, not mended

**A change of `lico-ssh` does not select three tests of ssh** (`test_hidden_and_ssh.py`, `test_ssh_accounts.py`, `test_ssh_sessions_and_files.py`): the module that joins them, `ssh_port`, is not seen as a user of the component. Selecting them would raise the number of tests for such a change from 57 to 60, over a limit that may only go down. They ran and passed in this phase. The limit or the list needs a decision of its own.

## Limits

- The other computer needs `python3`. At most 32 files and 256 MiB at once, within 120 s. No folders.
- Copies older than 7 days are removed when something is copied there again, not before.
- `Ctrl+V` of a picture over 3 MiB is still refused.
- Not tried on the owner's own desktop.
