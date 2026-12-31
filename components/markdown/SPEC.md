# lico-markdown 0.0.3: the specification

**Purpose.** Take a Markdown text apart and lay it out for a window that shows rows of cells: headings, paragraphs, lists, quotes, tables, code and rules, with their bold, italic, struck, code and linked words. Written in M33 for the files window of Lico.

It is a model only: it draws nothing, reads no file and opens no link. The caller does that with what the rows say.

## Public API

| Name | Meaning |
|---|---|
| `Parsed` | Opaque parsed document (blocks and links) produced by `parse` and reused by `lay` across width changes; exposes `block_span_at(line) -> Option<(usize, usize)>`. |
| `parse(text) -> Parsed` | Parse Markdown into blocks and links without laying out rows. |
| `lay(parsed, cols, cells) -> Page` | Lay out a `Parsed` document for `cols` cells. |
| `page(text, cols, cells) -> Page` | Shorthand for `lay(&parse(text), cols, cells)`. `cells` says how many cells a character takes (0 for one that is not shown). |
| `Page { rows, links }` | The rows from top to bottom, and where the links go; `Style::link` is the place in `links`. |
| `Page::row_of(line) -> usize` | The first row of the line `line` of the text, or of the last one before it. |
| `Row { pieces, ground, from, to, under, bars, large, line }` | One line on the screen: its words, what it stands on, from which cell to which, whether a line is drawn under it, the cells of the bars of quotes, how large its letters are in hundredths, and the line of the text it comes from (the first is 0). |
| `Row::text(cells) -> String` | The words of the row without their style. |
| `Piece { at, text, style }` | Words of one style, and the cell they begin at. |
| `Style { ink, bold, italic, struck, link }`, `Ink` | How the words look; the colours are the caller's. |
| `Ground` | Bare, code, or the head of a table. |

## Invariants

- **I1** Every text is laid out; nothing fails on one that is not well formed.
- **I2** The work grows with the length of the text and not faster, also for a text made to be slow.
- **I3** HTML in a text is never carried out: a comment is left out, anything else is shown as it is written.
- **I4** The lines of the rows never go back, so a place in the text is found again after another layout.

## Not covered

Footnotes, formulas, pictures (their name is shown as a link) and the colouring of code.

## Dependencies

None.

## Tests

`src/tests.rs` (each rule with its edges, and texts made to be slow) and `tests/contract.rs` (the public names).

## Changes

0.0.3: Track `end_line` (exclusive 0-based source line) on every parsed `Block` and expose `Parsed::block_span_at(line) -> Option<(usize, usize)>` for innermost leaf block lookup with table full-span and container fallback (`M33-P103`).

0.0.2: Export `Parsed`, `parse`, and `lay` so callers can cache parsed blocks across resize layouts (`page` stays as shorthand). Remove redundant allocations and scans: move `said` instead of cloning, parse table headers once, compute bracket/backtick maps lazily per run, index `Links::number` with a `HashMap`, and restyle words during wrapping without cloning `Word`/`Piece` strings (`M33-P101`).

## Versioning

Another form of the text that is understood is a patch; another meaning of a field of `Row` is a minor.
