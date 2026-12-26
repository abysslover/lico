# M32-P01 Report: A Files Window

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #100, main at 3b3b681f
- Version: 1.0.1
- Plan: [M32-P01 plan](../../../plans/202612/20261226/20261226_49_M32-P01_a_files_window_plan.md) (1.0.0)
- Branch: `phase/M32-P01-files-window`
- Release: `lico 0.10.75`, `lico-gui-filelist 0.0.1` (new), `lico-gui-primitives 0.0.9`, `lico-host-fs 0.0.10`, `lico-ssh 0.0.14`

## What there is now

- `Open folder` and Ctrl+E show a list with a picture for each kind of file, the name, the size and the time of the last change. A press on `Name`, `Size` or `Changed` orders the list; a second press turns it round. Folders stay first.
- One click selects, two clicks or Enter open. A folder is entered; a Markdown file is shown in Lico; every other file goes to the program of the system.
- Over the list: back, forward, up, and each folder of the path as a button. Alt+Left, Alt+Right, Alt+Up and the side buttons of the mouse do the same while the list is shown. Coming out of a folder, the list stands on it.
- The right button opens a menu: Open, Show as text, Open terminal here, Copy path, Rename, Delete, Compress, Extract; on the empty ground New folder. After the question the window is there again. F2 renames and Delete deletes.
- When no program takes a file, a text is shown in Lico, and of any other file it is said.
- Space shows the text of a file here, whatever its kind.

## What is different from before

- A single click no longer opens a file, and a `.txt` or source file opens in the program of the system and not in Lico (Space shows it here).
- The lines `[+ New session in this directory]` and `[..]` are gone from the list: `+ New here` is in the toolbar (key N), and up is a button (key Backspace).
- The wheel moves the list and leaves the selected entry selected.

## Limits

- On another computer (ssh) only folders and texts open; rename, delete and new folder are for this computer.
- No dragging, no choice of several entries, no small pictures of the files.
- Markdown is still shown as it is written; its shape is M33.
