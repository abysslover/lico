//! What a window reads back of a session (M28-P07e, moved out of `core` so that the kernel names no reader of a program's own store): the older records of its log
//! (`history`) and when its records were written (`stamps`), also for an `agy` conversation whose lines live in the program's own store (`chats::agy_history`).

use serde_json::{json, Value};

use crate::port::AccountsPort;
use lico_core::core::{find, Reply, Shared};
use lico_core::session::obj;

/// Older records of a session, read from its log on demand: up to `limit` records before sequence `before`, oldest first.
/// The reply says which `before` it answers: a window that has let that line go does not put the page above another one.
pub fn history(shared: &Shared, session: &str, before: i64, limit: i64, port: &dyn AccountsPort) -> Reply {
    let mut page = page(shared, session, before, limit, port)?;
    page.insert("before".to_string(), json!(before));
    Ok(page)
}

fn page(shared: &Shared, session: &str, before: i64, limit: i64, port: &dyn AccountsPort) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    if before < 0 && !crate::chats::agy_history::takes_negative(&found) { return Err("bad_request"); } // a number below zero names a line of an agy conversation's store, nothing else has one
    let (view, text_mode, oldest) = { let s = found.lock().unwrap(); (s.log_view(), s.text_mode, s.oldest()) };
    if let Some(page) = crate::chats::agy_history::above(shared, &found, session, before, port) { return Ok(obj(page)); } // the page above the tail of an agy conversation is the program's own store's (`M25-P26`)
    let limit = limit.clamp(1, 200);
    let from = (before - limit).max(oldest.min(before));
    let records = view.read(from, before, limit as usize).map_err(|_| "busy")?;
    let lines: Vec<Value> = records.iter().map(|(seq, data)| {
        if text_mode { json!([seq, String::from_utf8_lossy(data)]) } else { json!([seq, format!("{:08} {}", seq, lico_util::hex::hex(&data[..data.len().min(44)]))]) }
    }).collect();
    Ok(obj(json!({"session": session, "lines": lines, "oldest": crate::chats::agy_history::oldest(&found, session, oldest)})))
}

/// When the records of a session were written (`M24-P11a`): the run that covers `from` and every run that begins before `until`, as `[first sequence, unix seconds]`, oldest first and at most 2,048. Empty where the host knows nothing (a log made before the times were kept): `approx` then holds an estimate for the lines below `exact_from`, the first recorded line (`M25-P10`, `stamps/approx.rs`).
pub fn stamps(shared: &Shared, session: &str, from: i64, until: i64, port: &dyn AccountsPort) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    if (from < 0 || until < 0) && !crate::chats::agy_history::takes_negative(&found) { return Err("bad_request"); }
    let answer = found.lock().unwrap().stamps(from.max(0), until.max(0));
    let mut runs = crate::chats::agy_history::runs(shared, &found, from, until, port); // below zero: the lines of an agy conversation's own store (`M25-P26`)
    runs.extend(answer.runs);
    Ok(obj(json!({"session": session, "stamps": runs, "approx": answer.approx, "exact_from": answer.exact_from, "from": from, "until": until})))
}
