//! Words search of a Bot's folder and of the conversations of this machine (M28-P02). The five modules form one layer with no edge to the host:
//! `bot_find` at the bottom (reading rules, words, files, commits, redaction), `bot_corpus` (the manifest and the segments of a Bot's index),
//! `bot_index` (the build of that index on a thread of its own, and the search that uses it), `hist_pieces` and `hist_corpus` (the conversations
//! as FM-index units of a fixed size of said text; they name each other and stay together).

pub mod bot_corpus;
pub mod bot_find;
pub mod bot_index;
pub mod hist_corpus;
pub mod hist_pieces;
