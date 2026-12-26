# M33-P01 Plan: Markdown As A Page

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P01-markdown-page`
- Approved: the owner's message of 2026-12-26 (a basic view of Markdown files, as a milestone and a component of its own); S05 is the owner's message of the same evening: the strip at the bottom does not say again what the screen says already
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-markdown`: a text taken apart and laid out in rows of cells; it draws nothing and opens nothing | its unit and contract tests, among them texts made to be slow |
| S02 | The rows drawn in the files window, in the dark and the light theme; the text as it is written one key or click away | the demo window, `tests/test_workspace_files.py` |
| S03 | A link opens as the one in a conversation does; to a heading or another Markdown file the window goes itself, and Back returns to the place | `files_page_tests.rs`, `tests/test_workspace_files.py` |
| S04 | The place in the text is kept when the window changes its width or the view | `files_page_tests.rs` |
| S05 | The strip at the bottom without the provider, the account and the time of work | `statusline_tests.rs`, `tests/test_status_at_bottom_window.py` |

## Personal data & security

A file is read as before (the first 64 KiB). Nothing is loaded from the network: a picture is a link with its name. HTML is shown as it is written and never carried out. A link is opened only by a press and a choice in the menu.
