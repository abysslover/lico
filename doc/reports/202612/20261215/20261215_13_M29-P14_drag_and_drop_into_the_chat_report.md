# M29-P14 Report: Pictures, files and text dragged onto the chat

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_13_M29-P14_drag_and_drop_into_the_chat_plan.md](../../../plans/202612/20261215/20261215_13_M29-P14_drag_and_drop_into_the_chat_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P14-drag-and-drop-into-window`
- Base: `phase/M29-P13` tip (`74444046`, `lico 0.9.89`)
- Program version: `0.9.90`

## What the person gets

Drag something from another program onto an open chat. A blue frame round the chat says that it will be taken. Let go, look, press Enter.

| What is dropped | Claude, local model | Codex, agy |
|---|---|---|
| One picture file (PNG, JPEG, GIF, WebP, up to 3 MiB and 8000 pixels a side) | the chip of `Ctrl+V` | its path in the box |
| A picture straight out of a web page, same limits | the chip | `This chat does not take pictures.` |
| Another file, several files, a larger picture file | the paths in the box | the paths in the box |
| Text | in the box | in the box |

Nothing is sent by the drop. The list, terminals, browser tabs and forms take nothing.

## What was found on the way

1. **Chrome** offers a picture of a page as nameless bytes and without a `file://` list, which is all `winit` takes. The window has its own receiver behind an `XdndProxy` window.
2. **The name in the answer.** GTK names the real window in its messages, Chrome the proxy. Each ignores an answer that names the other one, so the answer repeats the name of the message.
3. **GTK 4.14 forgets the proxy at the second movement** and speaks to the window itself. The first version passed its tests with GTK 3 and Chrome, and a drag from the file manager of GNOME did nothing at all. The file events of `winit` are now taken too. The window test removes the proxy's name to bring this about without GTK 4.
4. **Every picture was sent as `image/png`.** The kind is now read from the header and goes with the picture to Claude and to a local model.
5. **`Ctrl+V` of a picture was refused in a chat of a local model.** Paste, capture and drop now share one rule.

## Checks with real programs

On a private display, with empty profiles, against the test double of Claude. The pictures are small (430 to 1,712 bytes, 200x150).

| Source | Result |
|---|---|
| Google Chrome, a PNG, a JPEG and a WebP of a page | chip each time; the agent received the same bytes, as `image/png`, `image/jpeg` and `image/webp` |
| Nautilus 46.4 (the file manager of GNOME), a JPEG file | frame, then chip |
| A GTK 4.14 program, one file and two files | chip; two paths in the box |
| A GTK 3 program: 2.5 MB in pieces, 4 MB, an unknown form | taken; refused as too large; refused at the pointer |

The answer of the window came within 25 ms in 11 of 11 measured drags.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `20261215-164536` | 999 tests, 209 files | 998 passed, 1 failed (the new modules were not in `testmap.toml`); one unit test of `lico-terminal` failed as well | 402.6 s, 1,206.5 MiB |
| `20261215-165501` | 173 tests, 192 receipts | **passed, no limit broken** | 34.1 s, 1,062.7 MiB |

- The test of `lico-terminal` was an old race: it waited for the end of a shell and not for its output. Its neighbour already waited for both. Test only.
- New tests: 5 in `drag_tests.rs` and `pasted/tests.rs`, 7 in `drop_ui_tests.rs`, 3 in `picture_head_tests.rs`, 1 window test with seven drags. The window test needs `python3-gi` and GTK 3.
- `cargo xtask verify`, `stale`: every receipt matches, nothing stale. `cargo check --workspace --all-targets`: no warning.
- `tests/budget.toml` is not changed and no assertion was relaxed. Three sentences that named PNG or Claude only were reworded, with their tests.

## Not done, and limits

- **X11 only.** On Wayland `winit 0.30` has no drag and drop.
- **Not tried on the owner's own desktop.** The private display has no window manager.
- **The keyboard stays with the other program after a drop.** Click the chat before typing.
- **GTK 4 programs:** text dragged from them is not taken. Over a terminal or a form their pointer may show that a file was taken although nothing happens; the missing frame is the sign.
- **Pictures over 3 MiB out of a web page** are refused with a sentence; they have no path to fall back to.
- **A session on another computer** (`ssh`) takes pictures as chips where its chat does, but no paths of this computer.
