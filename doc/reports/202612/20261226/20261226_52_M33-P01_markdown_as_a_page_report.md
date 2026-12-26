# M33-P01 Report: Markdown As A Page

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #101, main at c5ef9ebb
- Version: 1.0.1
- Plan: [M33-P01 plan](../../../plans/202612/20261226/20261226_51_M33-P01_markdown_as_a_page_plan.md) (1.0.0)
- Branch: `phase/M33-P01-markdown-page`
- Release: `lico 0.10.76`, `lico-markdown 0.0.1` (new), `lico-gui-primitives 0.0.10`

## What there is now

- A Markdown file opened in the files window is a page: large headings, bold, italic and struck words, lists with their boxes, quotes, tables, code on a ground of its own, and lines between parts.
- `Show as written` (key T) shows the signs, `Show as a page` the page again, at the same place of the text.
- A link asks what to do with the same menu as in a conversation. A link to a heading goes there; one to another Markdown file opens it here, and Back returns to the place it was followed from. The foot shows the address under the pointer.
- When the file of a link is not there, or its disk does not answer within 0.7 s, it is said.
- The strip at the bottom says the state, the tasks in the background, the mode and a problem of the account, and then the model with its effort. The provider (the picture on the tab), the account and the time of work (over the box to write in) are gone from it.

## A mistake found on the way

A link after a bold word was drawn with words of the text twice: the places of the signs moved when empty words were taken out in the middle. They are taken out once at the end now, and a test holds it.

## Limits

- The first 64 KiB of a file are shown, as before.
- No footnotes, no formulas, no colours in code; a picture is a link with its name.
- Markdown in a conversation is not drawn this way.
