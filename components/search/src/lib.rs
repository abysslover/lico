//! Words search of the conversations of this machine (`lico-search`):
//! `bot_find` (query terms, folding, snippet, secret redaction, file mtime stamp),
//! `hist_pieces` and `hist_corpus` (the conversations as FM-index units of a fixed size of said text).

pub mod bot_find;
pub mod hist_corpus;
pub mod hist_pieces;

extern "C" {
    fn setpriority(which: i32, who: u32, prio: i32) -> i32;
}

/// The calling thread asks for the least share of the processor (Linux keeps a nice value for each thread):
/// background index builds and usage counts are a favour to later searches, never a cost to the live call.
pub fn lower_priority() {
    unsafe { setpriority(0, 0, 19) };
}
