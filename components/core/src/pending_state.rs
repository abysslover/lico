//! What an agent asked for that the person must still allow, as a session keeps it (M28-P07e): the requests that wait (`Record`, each holding a share of the bytes of text kept for
//! decisions, `Held`), what the person allowed for as long as the session lives (`keeps`) and the single-use yes of a capture or a clipboard read (`grants`). Data and the words of
//! a refusal; `pending` decides when to add, answer or drop a request. A leaf: it names nothing of the host, so that `session` can hold its type when it becomes a component.

use crate::grants::Grants;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// How long a request waits (seconds). A request not answered by then is dropped, and the agent is told.
pub const EXPIRY: u64 = 12 * 3600;

/// A share of the held bytes; the bytes are given back when the request is gone, whichever way it went.
pub struct Held {
    pub total: Arc<AtomicUsize>,
    pub bytes: usize,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.total.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}


pub struct Record {
    pub id: i64,
    pub tool: &'static str,
    pub target: String, // what it is for: a session id for `send`
    pub who: String,    // how the person was shown that target, in the words the asker is told with
    pub text: String,
    pub expires: u64,
    pub _held: Held,
}

#[derive(Default)]
pub struct Pending {
    pub records: Vec<Record>,
    pub keeps: Vec<(&'static str, String)>, // what the person allowed for as long as this session lives: (tool, target)
    pub grants: Grants, // the single-use yes of a capture or a clipboard read, until the agent calls again (S07a)
}

impl Pending {
    pub fn has(&self, id: i64) -> bool {
        self.records.iter().any(|r| r.id == id)
    }
}


impl Record {
    /// What the request was, as the asker is told: `send to session 'reader' (s111111)`; a creation is named by what it would make.
    pub fn named(&self) -> String {
        if self.tool == "send" { format!("send to {}", self.who) } else { self.who.clone() }
    }

    pub fn declined_words(&self) -> String {
        format!("declined: the person did not allow this {}. Do not ask again unless the person tells you to.", self.named())
    }

    pub fn expired_words(&self) -> String {
        format!("expired: the person did not decide within {} hours, so the {} was dropped and nothing was done. Ask again only if it still matters.", EXPIRY / 3600, self.named())
    }
}

/// Whether `tool` is one whose yes allows a later call instead of doing the thing (the words of the notice differ).
pub fn starts_later(tool: &str) -> bool {
    matches!(tool, "capture" | "clipboard_read" | "clipboard_write" | "computer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_later_names_exactly_the_screen_and_clipboard_tools() {
        for tool in ["capture", "clipboard_read", "clipboard_write", "computer"] {
            assert!(starts_later(tool), "{tool}");
        }
        for tool in ["send", "create", "history", "llm_endpoints", "bot", ""] {
            assert!(!starts_later(tool), "{tool}");
        }
    }
}
