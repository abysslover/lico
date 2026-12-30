//! The long records read in pieces, as the host uses them (`M25-P28e`): what the build reads of a record longer than a search opens, what a search reads of it, and what that costs against the budget of the call.
//!
//! `lico_records::pieces` cuts a record by its own bytes into pieces of 32 MiB; `hist_pieces` is how the index holds them. The build reads the whole record once, as a stream, and keeps the text of each piece
//! (`texts_for_index`); a search the index names pieces for reads those pieces and no others (`read`), newest first, and judges the sayings of them together as it judges any conversation's. Each piece costs
//! the bytes it is (a Codex rollout counts `CODEX_WEIGHT` times, as it is stored compressed and read decoded) and, for a Codex rollout, a share of the bytes decoded and thrown away to get to it
//! (`SKIP_DIVISOR`): the budget of a call (`HUGE_BYTES`) pays for the pieces a call can read in its time, and the ones it cannot pay for are counted and left.

use std::path::Path;

use super::bots_chats::{BIG_FILE, CODEX_WEIGHT};
use crate::chats::ChatItem;
use crate::core::Shared;
use lico_search::hist_corpus::{self, READ_BYTES};
use lico_search::hist_pieces::{self, MAX_PIECES};
use lico_records::{Found, Refusal, PIECE_BYTES};

const _: () = assert!(MAX_PIECES as u64 == lico_records::MAX_RECORD / PIECE_BYTES, "a mask of the pieces of a record is a u64, one bit for each of them");

/// A piece of a compressed Codex rollout is reached by decoding what is before it: of the bytes decoded and thrown away, one in this many counts against the budget (a decode is faster than a read of the lines).
const SKIP_DIVISOR: u64 = 4;

/// What reading piece `k` of the record of `handle` costs a search against its budget: the bytes of the piece, and for a Codex rollout `CODEX_WEIGHT` times that and a share of the bytes before it.
pub(super) fn piece_cost(handle: &str, k: u64) -> u64 {
    if handle.starts_with("codex:") {
        PIECE_BYTES * CODEX_WEIGHT + k * PIECE_BYTES / SKIP_DIVISOR
    } else {
        PIECE_BYTES
    }
}

/// Of the pieces in `mask` of the record of `handle`, those that `budget` pays for, the newest first (the budget is taken as they are paid for): the mask of them, and how many pieces were left.
pub(super) fn afford(handle: &str, mask: u64, budget: &mut u64) -> (u64, usize) {
    let (mut paid, mut left) = (0u64, 0usize);
    for k in (0..MAX_PIECES as u64).rev().filter(|k| mask >> k & 1 == 1) {
        let cost = piece_cost(handle, k);
        if cost <= *budget {
            *budget -= cost;
            paid |= 1 << k;
        } else {
            left += 1;
        }
    }
    (paid, left)
}

/// The pieces in `mask` as one conversation, oldest first: each is read by `piece` (newest first, so that a call that is cut keeps the newest). A piece that holds nothing said is passed over; any other
/// refusal ends the read with it. `Empty` when no piece held anything.
fn merged(piece: impl Fn(u64) -> Result<Found, Refusal>, mask: u64) -> Result<Found, Refusal> {
    let mut found: Vec<Found> = Vec::new();
    for k in (0..MAX_PIECES as u64).rev().filter(|k| mask >> k & 1 == 1) {
        match piece(k) {
            Ok(one) => found.push(one),
            Err(Refusal::Empty) => {}
            Err(other) => return Err(other),
        }
    }
    found.reverse();
    let mut rest = found.into_iter();
    let mut whole = rest.next().ok_or(Refusal::Empty)?;
    for next in rest {
        whole.said.extend(next.said);
        whole.left_out += next.left_out;
        whole.skipped += next.skipped;
    }
    Ok(whole)
}

/// The home that holds the record of `item`, and the program: none for a conversation that is not one a record is cut for.
fn source<'a>(shared: &Shared, item: &'a ChatItem) -> Option<(&'static str, std::path::PathBuf, &'a str)> {
    let program = lico_records::PROGRAMS.iter().copied().find(|p| *p == item.provider)?;
    let home = super::continued::home_for(shared, program, item.account.as_deref())?;
    Some((program, home, item.provider_session.as_str()))
}

/// The pieces in `mask` of the conversation `item`, read as one conversation (the newest `READ_BYTES` of what was said in each).
pub(super) fn read(shared: &Shared, item: &ChatItem, mask: u64) -> Result<Found, Refusal> {
    let (program, home, id) = source(shared, item).ok_or(Refusal::NotFound)?;
    read_in(program, &home, id, mask, PIECE_BYTES)
}

/// One piece `k` of the conversation `item` (the newest `READ_BYTES` of what was said in it), for early-exit newest-first piece searching (`M33-P32`).
pub(super) fn read_piece(shared: &Shared, item: &ChatItem, k: u64) -> Result<Found, Refusal> {
    let (program, home, id) = source(shared, item).ok_or(Refusal::NotFound)?;
    lico_records::piece(program, &home, id, k, READ_BYTES, BIG_FILE, PIECE_BYTES)
}

/// `read` with the size of a piece given (the tests cut small records into small pieces).
pub(super) fn read_in(program: &str, home: &Path, id: &str, mask: u64, size: u64) -> Result<Found, Refusal> {
    merged(|k| lico_records::piece(program, home, id, k, READ_BYTES, BIG_FILE, size), mask)
}

/// The text of each piece of a long record for the index, in the order of the pieces: what was said in it as the index holds it, none for a piece that said more than a search reads of it (it is in the
/// table and is never ruled out), and a piece that holds nothing said has an empty text. The record is read once, as a stream. The refusal that ended the pass (a record that cannot be read, one that is being
/// written, one with more pieces than a record has).
pub(super) fn texts_for_index(shared: &Shared, item: &ChatItem) -> Result<Vec<Option<Vec<u8>>>, Refusal> {
    let (program, home, id) = source(shared, item).ok_or(Refusal::NotFound)?;
    texts_in(program, &home, id, PIECE_BYTES)
}

/// `texts_for_index` with the size of a piece given.
pub(super) fn texts_in(program: &str, home: &Path, id: &str, size: u64) -> Result<Vec<Option<Vec<u8>>>, Refusal> {
    let mut texts: Vec<Option<Vec<u8>>> = Vec::new();
    lico_records::pieces(program, home, id, READ_BYTES, BIG_FILE, size, &mut |_, piece| {
        texts.push(match piece {
            Ok(found) if found.left_out == 0 => hist_corpus::doc_text(found.said.iter().map(|s| s.text.as_str())),
            Ok(_) => None,
            Err(_) => Some(Vec::new()), // `Empty`: the pass gives no other refusal to this closure
        });
    })?;
    Ok(hist_pieces::bound(texts))
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/bots_pieces_tests.rs"]
mod tests;
