# M32-P01 Plan: A Files Window

- Status: done
- Version: 1.0.0
- Milestone: [M32](../../../milestones/202612/20261226/20261226_01_M32_a_files_window_milestone.md)
- Branch: `phase/M32-P01-files-window`
- Approved: the owner's message of 2026-12-26: the window that `Open folder` shows becomes a simple files window that opens files with the program of the system, a basic view of Markdown files, each as a milestone and a component of its own
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-gui-filelist`: what opening an entry does, the order, the parts of the path, the way back and forward, scrolling, the second click | its unit and contract tests |
| S02 | `folder.list` says when an entry was changed, here and over ssh (`modified`, seconds) | `tests/test_workspace_files.py`, `lico-host-fs`, `lico-ssh` |
| S03 | The list drawn with pictures, columns, buttons and headings | the demo window, `tests/test_workspace_files.py` |
| S04 | One click selects, two open; a file goes to the program of the system, Markdown and text of another computer stay here | `tests/test_workspace_files.py`, `tests/test_ssh_sessions_and_files.py` |
| S05 | The menu of the right button, whose questions come back to the window | `tests/test_workspace_files.py` |
| S06 | A program that ends at once with an error: the text here, or a sentence | the same test |

## Personal data & security

A file is handed to the opener of the system by its path only, as before. Nothing of the state of Lico is listed or opened. Deleting asks first.
