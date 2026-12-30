//! The person's own colours (`M31-P20`): a table that says for a colour of the program the colour to paint in its place. The window has no palette (see `theme.rs`), so a colour is named by
//! itself. The table is asked where the theme is, before it: in the light look the mirrored colour of the new one is painted.
//!
//! As the mode of the theme it is a thread-local for one frame (`scoped`), so that the tables of two windows in one process never mix.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// From a colour of the program to the one painted in its place, both `0x00RRGGBB`.
pub type Table = HashMap<u32, u32>;

thread_local! {
    static TABLE: RefCell<Option<Rc<Table>>> = const { RefCell::new(None) };
}

/// Paints with `table` for as long as it lives and puts the one it found back when it ends; an empty table is none.
pub struct Scope(Option<Rc<Table>>);

pub fn scoped(table: &Rc<Table>) -> Scope {
    let next = (!table.is_empty()).then(|| Rc::clone(table));
    Scope(TABLE.with(|t| t.replace(next)))
}

impl Drop for Scope {
    fn drop(&mut self) {
        TABLE.with(|t| t.replace(self.0.take()));
    }
}

/// The colour (`0xAARRGGBB`) the person wants in the place of `color`; its alpha stays.
#[inline]
pub fn chosen(color: u32) -> u32 {
    TABLE.with(|t| match t.borrow().as_ref() {
        Some(table) => table.get(&(color & 0x00FF_FFFF)).map_or(color, |to| (color & 0xFF00_0000) | to),
        None => color,
    })
}

/// A colour as it is written: `#1a2b3c`.
pub fn parse(word: &str) -> Option<u32> {
    let digits = word.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

#[cfg(test)]
#[path = "../../../tests/components/gui-primitives/unit/look_tests.rs"]
mod tests;
