//! Markdown as it is meant to be read (`M33`). `page` takes a text apart and lays it out into rows of cells; the caller draws the rows and opens the links. A text that is not well formed is laid out
//! as far as it can be: nothing here fails, and the work grows with the length of the text and not faster.

mod blocks;
mod layout;
mod words;

pub use layout::{Ground, Page, Piece, Row};
pub use words::{Ink, Style};

/// The text laid out for `cols` cells. `cells` says how many cells a character takes (0 for one that is not shown).
pub fn page(text: &str, cols: usize, cells: fn(char) -> usize) -> Page {
    layout::lay(&blocks::parse(text), cols, cells)
}

#[cfg(test)]
#[path = "../../../tests/components/markdown/unit/tests.rs"]
mod tests;
