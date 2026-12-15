# M29-P14 Plan: Pictures, files and text dragged onto the chat

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Branch: `phase/M29-P14-drag-and-drop-into-window`
- Base: `phase/M29-P13` tip (`74444046`, `lico 0.9.89`)
- Target release: `0.9.90`
- Approved: the owner's chat order of 2026-12-15 (add dragging pictures and the like onto the window to paste them), narrowed by the owner the same day: what is meant is pasting into the chat.

## Problem

A picture can be pasted into a chat (`Ctrl+V`) but not dragged into it. The window ignores every drop.

Three facts, measured with a small probe on a private display, decide the shape:

1. `winit 0.30` accepts only a list of `file://` addresses. Chrome offers a picture of a page without such a list and without `image/png`; the bytes come as `application/octet-stream`.
2. GTK puts the real window into its messages and Chrome the proxy window. Each ignores an answer that names the other one.
3. GTK 4.14 (the file manager of GNOME) asks for the proxy at the first movement over a window and forgets it at the second. From there on it speaks to the window itself, which `winit` answers.

So the window needs its own receiver of the XDND protocol, and has to take the file events of `winit` beside it.

## Deliverables

1. `lico-screen`: `clipboard::drag`, a receiver behind an `XdndProxy` window, on its own thread and connection, that reuses the transfer code of the clipboard (one deadline, limits, transfer in pieces).
2. `lico-host-fs`: `picture_head`, the kind and size of a PNG, JPEG, GIF or WebP by its header; the kind goes with the picture to Claude and to a local model.
3. The window: a drop on an open chat becomes the chip (picture) or goes into the input box (paths, text). A blue frame while something is held over the chat. Nothing is sent before Enter.
4. One rule for the chats that take a picture, shared by paste, capture and drop (Claude and local models).
5. Everything that is not an open chat refuses the drop: the list, terminals, browser tabs, forms.

## Personal data and security

- A drop is read only after the person lets go, in one form, within the limits and the deadline of the clipboard.
- Only a single local file that may be a picture is opened (a regular file of the user, no link followed). Other files are named, never read.
- A name with a control character or that is not UTF-8 is refused, so a drop cannot press Enter. Paths are quoted for a shell.
- Nothing is logged of what was dropped.

## Out of scope

Wayland (the window runs through X11 there or not at all for a drop), drops onto terminals and web pages, dragging out of Lico, pictures as chips in Codex and agy chats, text dragged from GTK 4 programs.

## Checked by

| Criterion | Checked by |
|---|---|
| A picture from a file manager and from a web page becomes the chip and arrives unchanged | `tests/test_picture_paste.py` (GTK source, real window, test double of Claude); real Chrome and the real file manager on a private display |
| Both ways of naming the window, pieces, limits, refusal, the next drag after a refused one | `components/screen/src/clipboard/drag_tests.rs` |
| What the chat does with each kind, quoting, refused names, the frame | `src/host/gui/src/gui/drop_ui_tests.rs` |
| The header rules | `components/host-fs/src/picture_head_tests.rs` |
| The limits of the suite hold | `suite run --changed --receipts` |
