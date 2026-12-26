//! The page above what a session of `agy` was opened with (`M25-P26`, stage 2). A conversation that is resumed from Chats is opened with its tail only (`seed.rs`); when the person scrolls up
//! past that tail the window asks the host for the `history` before its first line, and the host answers here from the program's own store (`lico-agy-store`), a page at a time, without the
//! program. The lines of the store carry numbers below zero (`lico_agy_store::seq_of`, counted from the cursor) so that they sort above every line of the log and need no table; the cursor, where the
//! first page starts, is the small file `lico_agy_store::cursor` keeps. Nothing here is written to the log: what is scrolled to is read again when it is scrolled to, and is let go when it scrolls away.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::port::AccountsPort;
use lico_agy_store::{cursor, Limits};
use lico_core::core::Shared;
use lico_core::session::Session;

/// Things said in one page, and the bytes of their text and the steps looked at: a page of the window is at most 200 lines, and 12 sayings of at most 16 lines each fit.
const PAGE_LIMITS: Limits = Limits { said: 12, bytes: 128 * 1024, rows: 20_000 };
/// How many pages of nothing but tools a read goes through to find something said: a page with no lines could not be asked above again (the window asks by its first line).
const EMPTY_ROUNDS: usize = 10;

/// What the session needs to read the page above: the conversation, the account that owns it, and where its log folder is.
struct Where {
    session: String,
    id: String,
    account: Option<String>,
    dir: std::path::PathBuf,
    oldest: i64,
}

fn locate(found: &Arc<Mutex<Session>>) -> Option<Where> {
    let s = found.lock().unwrap();
    if s.provider != "agy" {
        return None;
    }
    Some(Where { session: s.id.clone(), id: s.codex_thread.clone()?, account: s.account.clone(), dir: s.log_view().dir, oldest: s.oldest() })
}

/// Where the store of the conversation is: under the home of the account that owns it.
fn store_of(shared: &Shared, w: &Where, port: &dyn AccountsPort) -> Option<std::path::PathBuf> {
    let home = match w.account.as_deref() {
        Some(acc) => port.provider_home(shared, acc),
        None => super::agy::home(),
    };
    lico_agy_store::store_path(&home?, &w.id)
}

/// The step the page above ends below for a request `before`, with the cursor: a number below zero names a line of the store, and the first line of the log (or what is below it) asks for
/// the page that the cursor names. `None` for what the log answers, and for a session with no cursor.
fn below(w: &Where, before: i64) -> Option<(i64, i64)> {
    let cursor = cursor::read(&w.dir, &w.session)?;
    match lico_agy_store::idx_of(before, cursor) {
        Some(idx) => Some((idx, cursor)),
        None if before <= w.oldest => Some((cursor, cursor)),
        None => None,
    }
}

/// The reply of `history` for a request that the store answers, `None` when the log does.
pub fn above(shared: &Shared, found: &Arc<Mutex<Session>>, session: &str, before: i64, port: &dyn AccountsPort) -> Option<Value> {
    let w = locate(found)?;
    let (idx, cursor) = below(&w, before)?;
    let empty = || json!({"session": session, "lines": [], "oldest": before});
    let Some(path) = store_of(shared, &w, port) else { return Some(empty()) };
    let mut start = Some(idx);
    for _ in 0..EMPTY_ROUNDS {
        let Ok(page) = lico_agy_store::read_page(&path, start, PAGE_LIMITS) else { return Some(empty()) };
        let mut lines: Vec<Value> = Vec::new();
        for said in &page.said {
            for (line, text) in super::seed::page_lines(said.user, &said.text).into_iter().enumerate() {
                if let Some(seq) = lico_agy_store::seq_of(said.idx, line, cursor) {
                    lines.push(json!([seq, text]));
                }
            }
        }
        let first = lines.first().and_then(|l| l[0].as_i64());
        match (first, page.next_before) {
            // lines, and more above them: the window may ask again from the first of them
            (Some(first), Some(_)) => return Some(json!({"session": session, "lines": lines, "oldest": first - 1})),
            (Some(first), None) => return Some(json!({"session": session, "lines": lines, "oldest": first})),
            (None, Some(next)) => start = Some(next),
            (None, None) => return Some(empty()),
        }
    }
    Some(empty()) // so many steps of tools one after the other that none was said: nothing above is reached
}

/// When the lines of the store in `from..until` were written, as the runs `stamps` answers with (`[first sequence, seconds]`, oldest first): the steps that hold those lines, a step's time for
/// all of its lines. Nothing for the part of the range at or above zero (the log answers that), for a session that is not an agy conversation, or for a store that cannot be read.
pub fn runs(shared: &Shared, found: &Arc<Mutex<Session>>, from: i64, until: i64, port: &dyn AccountsPort) -> Vec<(i64, u64)> {
    let until = until.min(0);
    let Some(w) = locate(found) else { return Vec::new() };
    let Some(cursor) = cursor::read(&w.dir, &w.session) else { return Vec::new() }; // no cursor: the conversation was not opened from its store, it has no lines below zero
    let (Some(lo), Some(hi)) = (lico_agy_store::idx_of(from, cursor), lico_agy_store::idx_of(until - 1, cursor).map(|idx| idx + 1)) else { return Vec::new() };
    if until <= from {
        return Vec::new();
    }
    let Some(path) = store_of(shared, &w, port) else { return Vec::new() };
    let steps = lico_agy_store::times(&path, lo, hi).unwrap_or_default();
    steps.into_iter().filter_map(|(idx, at)| Some((lico_agy_store::seq_of(idx, 0, cursor)?, u64::try_from(at).ok()?))).collect()
}

/// Whether a number below zero means anything for this session: only an agy conversation that was opened with the tail of its store has lines below zero; for every other session a negative
/// number is a bad request, as it always was.
pub fn takes_negative(found: &Arc<Mutex<Session>>) -> bool {
    locate(found).is_some_and(|w| cursor::read(&w.dir, &w.session).is_some())
}

/// The `oldest` a read of the log reports: below the first line of the log when the store holds more above it, so that the window asks for it.
pub fn oldest(found: &Arc<Mutex<Session>>, session: &str, oldest: i64) -> i64 {
    match locate(found) {
        Some(w) if cursor::read(&w.dir, session).is_some() => oldest - 1,
        _ => oldest,
    }
}
