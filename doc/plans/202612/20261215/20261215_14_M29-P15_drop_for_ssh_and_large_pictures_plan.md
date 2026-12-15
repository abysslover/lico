# M29-P15 Plan: Files dropped onto a chat of another computer, and pictures over 3 MiB

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Branch: `phase/M29-P15-drop-for-ssh-and-large-pictures`
- Base: `phase/M29-P14` tip (`31aea446`, `lico 0.9.90`)
- Target release: `0.9.91`
- Approved: the owner's chat message of 2026-12-15 after a trial of `0.9.90`: a chat that is connected over ssh should copy the file to a temporary folder there and take that path, instead of saying that it cannot open the file.

## Problem

`0.9.90` refused files dropped onto a chat whose program runs on another computer (`This session runs on another computer and cannot open that file.`). The owner met it with a picture on a chat of a local model over ssh. Such a chat takes pictures as chips, so the picture was most likely over the limit of 3 MiB and fell back to its path, which the other computer cannot open. Both halves are mended here.

## Deliverables

1. `lico-ssh`: `ssh_put`, the copy of files over one ssh connection into a new private folder in the temporary folder of that computer.
2. `lico-host`: the operation `files.place {session, paths}` -> `{paths, ssh_host}`. The host, not the window, decides where the tools of a session run.
3. The window: the copy runs beside the drawing, a line under the box says so, and the paths go only into the chat the files were dropped on.
4. `lico-screen`: `fit`, a smaller copy of a PNG or baseline JPEG over 3 MiB or 8000 pixels a side.

## Personal data and security

- Only what the person dropped is copied, only to the computer the chat already works on, with the ssh settings the chat already uses.
- The folder there is made by `mkdtemp` (0700) and the files are 0600. A copy that fails takes its folder away.
- The host's own state (accounts, credentials, records, registry) is refused, through a link too. Folders, pipes and devices are refused.
- At most 32 files, 256 MiB and 120 s. Names are one path component without control characters and are never put into a command line unquoted.
- Copies are removed after 7 days, at the next copy: only folders named `lico-files-*` of the same user.
- `files.place` is offered on the local socket only, not over HTTP.

## Out of scope

Folders, progressive JPEG and the other kinds that have no decoder here, `Ctrl+V` of a picture over 3 MiB, copies back from the other computer.

## Checked by

| Criterion | Checked by |
|---|---|
| The bytes arrive, the folder is private, a failed copy leaves nothing, old copies go | `components/ssh/src/ssh_put_tests.rs` |
| Where the tools of a session run, refusals | `src/host/hostd/src/file_place_tests.rs` |
| The whole way with a real window, a real host and a stand-in for ssh | `tests/test_local_ssh_window.py` |
| The same with the real ssh, the real computer and the real model of the owner's trial | a run on a private display, its numbers in the report |
| A smaller picture shows the same; what cannot be read stays refused | `components/screen/src/fit_tests.rs` |
| The limits of the suite hold | `suite run --changed --receipts` |
