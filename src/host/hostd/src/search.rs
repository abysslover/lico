//! On-demand conversation search across one session or all sessions (M02-P06, S03; SR-01, SR-02).
//!
//! No index stays resident: each `session.search` call streams `.seg` files one segment at a time outside the session lock, matches case-insensitively,
//! and drops the temporary segment buffer before returning.

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

use crate::core::{self, Reply, Shared};
use crate::session::{obj, LogView, Session};

pub const MAX_QUERY_CHARS: usize = 256;
pub const DEFAULT_LIMIT: usize = 200;
pub const MAX_LIMIT: usize = 500;
const LABEL_CHARS: usize = 40;
const LINE_SNIPPET_CHARS: usize = 240;

pub fn valid_query(value: &Value) -> bool {
    matches!(value, Value::String(s) if !s.is_empty() && s.chars().count() <= MAX_QUERY_CHARS && !s.chars().any(|c| c.is_control() || lico_util::shape::dropped(c as u32)))
}

struct Target {
    id: String,
    name: String,
    view: LogView,
}

fn target_of(s: &Session) -> Option<Target> {
    if s.purged || !s.text_mode || s.provider.is_empty() {
        return None;
    }
    let name: String = crate::transfer::session_label(s).chars().take(LABEL_CHARS).collect();
    Some(Target { id: s.id.clone(), name, view: s.log_view() })
}

fn clean_snippet(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .chars()
        .filter(|c| !c.is_control() && !lico_util::shape::dropped(*c as u32))
        .take(LINE_SNIPPET_CHARS)
        .collect()
}

pub fn matches_query(raw: &[u8], needle_lower: &str, ascii_needle: bool) -> bool {
    if ascii_needle {
        let nb = needle_lower.as_bytes();
        return raw.len() >= nb.len() && raw.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb));
    }
    String::from_utf8_lossy(raw).to_lowercase().contains(needle_lower)
}

/// Socket op `session.search`: searches `target_session` (when non-empty) or all non-purged provider sessions.
pub fn search_op(shared: &Shared, query: &str, target_session: Option<&str>, limit: usize) -> Reply {
    if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS || query.chars().any(|c| c.is_control() || lico_util::shape::dropped(c as u32)) {
        return Err("bad_request");
    }
    let limit = limit.clamp(1, MAX_LIMIT);
    let scoped = target_session.filter(|s| !s.is_empty());
    let targets: Vec<Target> = match scoped {
        Some(id) => {
            let found = core::find(shared, id).ok_or("unknown_session")?;
            let s = found.lock().unwrap();
            if s.purged {
                return Err("unknown_session");
            }
            if !s.text_mode {
                Vec::new()
            } else {
                let name: String = crate::transfer::session_label(&s).chars().take(LABEL_CHARS).collect();
                vec![Target { id: s.id.clone(), name, view: s.log_view() }]
            }
        }
        None => {
            let list: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
            list.iter().filter_map(|arc| target_of(&arc.lock().unwrap())).collect()
        }
    };

    let needle_lower = query.to_lowercase();
    let ascii_needle = needle_lower.is_ascii();
    let mut matches: Vec<Value> = Vec::new();
    let mut total: usize = 0;
    for target in &targets {
        let _ = target.view.scan_each(|seq, bytes| {
            if matches_query(bytes, &needle_lower, ascii_needle) {
                total += 1;
                if matches.len() < limit {
                    matches.push(json!({
                        "session": target.id,
                        "name": target.name,
                        "seq": seq,
                        "text": clean_snippet(bytes),
                    }));
                }
            }
            true
        });
    }
    let reply = Ok(obj(json!({
        "query": query,
        "scope": if scoped.is_some() { "session" } else { "all" },
        "matches": matches,
        "total": total,
        "truncated": total > limit,
    })));
    drop(targets);
    lico_util::heap::trim_heap();
    reply
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/search_tests.rs"]
mod tests;
