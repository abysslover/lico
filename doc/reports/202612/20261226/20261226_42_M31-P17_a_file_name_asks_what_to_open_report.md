# M31-P17 Report: A File Name Asks What to Open

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #97, main at f7603dc1
- Version: 1.0.1
- Plan: [M31-P17 plan](../../../plans/202612/20261226/20261226_41_M31-P17_a_file_name_asks_what_to_open_plan.md) (1.0.0)
- Branch: `phase/M31-P17-a-file-name-asks-what-to-open`

## What a person sees

- A click on the name of a file in a conversation opens a small menu at the pointer: `Open file`, `Open folder`, `Copy path`. The left and the right button give the same menu.
- `Open file` opens what the click opened before: a text in the viewer, at its line for a name like `a.rs:12`; a picture, a web page, a film or a document in the person's own program.
- `Open folder` shows the list of the folder, and the list stands on the file.
- Enter takes the first line, Esc or a click elsewhere closes the menu.
- The name of a folder has nothing to choose: it opens as a list, as before. A web address keeps its own click and menu.

## Limits

- `Open folder` shows the list inside Lico, not the file manager of the desktop.
- A hidden file is not in the list unless hidden files are shown; the list then stands at its top.
