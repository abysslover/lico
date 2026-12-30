//! Characters that draw nothing on their own, or only on the character before them: the format characters (Cf), the nonspacing marks (Mn) and the enclosing
//! marks (Me) of Unicode 15.0.0, and U+2800 (the blank braille pattern, a symbol that draws an empty cell). `leads` leaves them out of the skeleton on which it
//! decides whether a line begins like a record of the host, so that a lead cannot be hidden behind one.
//! The table is pinned to one version of Unicode: it does not follow the compiler's or the system's. To move to another version, take the categories from its
//! `UnicodeData.txt`, and change `UNICODE`, the counts and the digest in the tests on purpose.
//! The second table is of the opening brackets (Ps) and the initial quotation marks (Pi) that are not ASCII, pinned the same way: `leads` gives a space to a
//! line that begins with one of them, or with an ASCII `[`.

mod openers;
mod table;

pub use table::RANGES;

/// Whether `c` is one of them.
pub fn covers(c: char) -> bool {
    if c.is_ascii() {
        return false; // the table starts at U+00AD
    }
    let code = c as u32;
    let at = RANGES.partition_point(|&(_, last)| last < code);
    RANGES.get(at).is_some_and(|&(first, _)| first <= code)
}

/// Whether `c` is an opening bracket or an initial quotation mark that is not ASCII (a reader takes it for the `[` of a header, as it takes `[` itself).
pub fn opens(c: char) -> bool {
    if c.is_ascii() {
        return false; // the table starts at U+00AB; the ASCII bracket is the rule's own word
    }
    let code = c as u32;
    let at = openers::RANGES.partition_point(|&(_, last)| last < code);
    openers::RANGES.get(at).is_some_and(|&(first, _)| first <= code)
}

#[cfg(test)]
#[path = "../../../../tests/components/text/unit/marks/mod__tests.rs"]
mod tests;
