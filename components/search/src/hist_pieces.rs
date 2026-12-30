//! The pieces of a long record in the index of the conversations (`M25-P28e`).
//!
//! A record longer than a search opens (`SEARCH_FILE`, 64 MiB) is cut by its own bytes into pieces of `records::PIECE_BYTES` (32 MiB, of the decoded record for a compressed Codex one): piece `k` is the
//! lines that start in `[k * 32 MiB, (k + 1) * 32 MiB)`, so a saying is never cut. Each piece is a document of the index with the text said in it, so that every saying of the record can be told from the
//! index, and a search the index names a piece for reads that piece of the record and no other. The pieces of one conversation are documents one after the other in one unit, all with the stamp of the
//! conversation; the manifest says `p<k>/<of>` for a piece whose text the unit holds and `P<k>/<of>` for one whose text it does not (a piece that said too much, or that the conversation could not give room to:
//! it is never ruled out). The conversation is covered at its piece 0 (`group`); the others are reached from there.
//!
//! This file is a leaf: it names `hist_corpus`'s `Doc` and `Kind` and no session and no lock of the host.

use std::collections::HashSet;

use super::hist_corpus::{Doc, Kind, DOC_BYTES};

/// The most pieces a record has: `records::MAX_RECORD / records::PIECE_BYTES` (`bots_pieces` checks that these are the same number). A mask of the pieces of a record is a `u64`.
pub const MAX_PIECES: usize = 64;
/// The most text the pieces of one conversation hold in the index in all (the newest pieces have it first), so that a unit does not pass its size by more than two conversations of `DOC_BYTES`.
pub const PIECES_TEXT: usize = 2 * DOC_BYTES;

/// What the narrowing of a search says of a conversation as to its pieces: it is not one with pieces (`No`), it is one in a unit that could not tell the words apart (`Unknown`: it is not opened, as a record that
/// is too long is not), or it is one and the pieces that may hold every word are `Named` (bit `k` is piece `k`; never none: a conversation with none is ruled out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pieces {
    No,
    Unknown,
    Named(u64),
}

/// The word the manifest has for piece `k` of `of`.
pub fn token(k: u8, of: u8, text: bool) -> String {
    format!("{}{k}/{of}", if text { 'p' } else { 'P' })
}

/// The kind a manifest word is, when it is one that `token` makes: a piece of a record of 1 to `MAX_PIECES` pieces, written as `token` writes it (no sign, no zero before a number).
pub fn parse_token(word: &str) -> Option<Kind> {
    let text = match word.as_bytes().first()? {
        b'p' => true,
        b'P' => false,
        _ => return None,
    };
    let (k, of) = word[1..].split_once('/')?;
    let (k, of): (u8, u8) = (k.parse().ok()?, of.parse().ok()?);
    (usize::from(of) <= MAX_PIECES && k < of && word == token(k, of, text)).then_some(Kind::Piece { k, of, text })
}

/// Whether the pieces among `docs` (the conversations of one unit) are whole runs: each begins at piece 0, goes on piece by piece with the same number of pieces and the same stamp, and ends at the last
/// piece, with no other kind of document in between. A unit whose pieces are not so is not what a build writes.
pub fn runs_whole(docs: &[Doc]) -> bool {
    let mut open: Option<(u8, u8, &Doc)> = None; // the number of the piece to come, how many there are, the first of the run
    for doc in docs {
        match (doc.kind, open) {
            (Kind::Piece { k, of, .. }, Some((next, want, first))) => {
                if k != next || of != want || doc.stamp != first.stamp {
                    return false;
                }
                open = (k + 1 < of).then_some((k + 1, of, first));
            }
            (Kind::Piece { k, of, .. }, None) => {
                if k != 0 {
                    return false;
                }
                open = (of > 1).then_some((1, of, doc));
            }
            (_, Some(_)) => return false,
            (_, None) => {}
        }
    }
    open.is_none()
}

/// How many documents the conversation that a document stands first for has: the pieces of a record, or one.
pub fn group_len(doc: &Doc) -> usize {
    match doc.kind {
        Kind::Piece { k: 0, of, .. } => usize::from(of),
        _ => 1,
    }
}

/// Whether a document is a piece after the first: the conversation is not covered at it.
pub fn is_later(doc: &Doc) -> bool {
    matches!(doc.kind, Kind::Piece { k, .. } if k > 0)
}

/// The texts of the pieces of one conversation as the index may hold them: the newest pieces have theirs first, a piece whose text is longer than `DOC_BYTES`, or that would take the text of the
/// conversation past `PIECES_TEXT`, has none (it is in the table and is never ruled out).
pub fn bound(mut texts: Vec<Option<Vec<u8>>>) -> Vec<Option<Vec<u8>>> {
    let mut used = 0usize;
    for slot in texts.iter_mut().rev() {
        let Some(text) = slot else { continue };
        if text.len() > DOC_BYTES || used + text.len() > PIECES_TEXT {
            *slot = None;
        } else {
            used += text.len();
        }
    }
    texts
}

/// The pieces of the conversation whose first piece is document `first` of the unit that are in `wanted`, as a mask (bit `k` is piece `k`).
pub fn named(first: usize, of: usize, wanted: &HashSet<usize>) -> u64 {
    (0..of.min(MAX_PIECES)).filter(|k| wanted.contains(&(first + k))).fold(0, |mask, k| mask | 1 << k)
}

#[cfg(test)]
#[path = "../../../tests/components/search/unit/hist_pieces_tests.rs"]
mod tests;
