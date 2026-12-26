# M32 - A Files Window

- Status: in_progress
- Version: 1.0.0
- Project: Lico
- Updated: 2026-12-26
- Follows: M31-P20 (`fd2ad110`, `lico 0.10.74`)
- Approved: the owner's message of 2026-12-26: the window that `Open folder` shows becomes a simple files window that opens files with the program of the system, a basic view of Markdown files, each as a milestone and a component of its own
- Next gate: G3 (owner inspection in the installed window)

## Goal

The window that `Open folder` and Ctrl+E show works like the files window of a desktop: a list with a picture, the name, the size and the time of the last change; one click selects, two clicks open; what is opened goes to the program the system has for it.

## Why now

The list was lines of text in which a single click opened a file inside Lico, whatever it was, and to rename or delete one the left column or another program was needed.

## Done when

1. An entry shows its picture, name, size and time, and the list is ordered by any of the three with a press on its heading.
2. One click selects and two clicks open: a folder is entered, a Markdown file is shown in Lico, every other file of this computer goes to the program of the system.
3. Back, forward, up and each part of the path are buttons, with the usual keys.
4. Rename, delete and a new folder are in the menu of the right button, and the window is there again after the question.
5. A file that no program takes is said so, and its text is shown when it is text.

## Out of scope

- Moving and copying entries by dragging, several entries at once, small pictures of the files, a second pane.
- Changing files on another computer over ssh: the list is shown, and only text is opened.
- An editor.

## Phases

| Phase | What | What the owner can inspect | Status |
|---|---|---|---|
| M32-P01 | The files window with the component `lico-gui-filelist` | `Open folder` on a file name in a conversation | built, `lico 0.10.75` ([report](../../../reports/202612/20261226/20261226_50_M32-P01_a_files_window_report.md)) |
