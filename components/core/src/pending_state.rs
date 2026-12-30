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

/// The word of a tool that is put to the person, as the program holds it; none for any other word (M31-P12: a request that was handed over names its tool in text).
pub fn known_tool(tool: &str) -> Option<&'static str> {
    ["send", "broadcast", "fleet", "history", "create", "llm_endpoints", "capture", "clipboard_read", "clipboard_write", "computer"].into_iter().find(|t| *t == tool)
}

/// Whether `tool` is one whose yes allows a later call instead of doing the thing (the words of the notice differ).
pub fn starts_later(tool: &str) -> bool {
    matches!(tool, "capture" | "clipboard_read" | "clipboard_write" | "computer")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(tool: &'static str, who: &str, total: &Arc<AtomicUsize>, bytes: usize) -> Record {
        total.fetch_add(bytes, Ordering::Relaxed);
        Record { id: 7, tool, target: "s0000000000000001".into(), who: who.into(), text: String::new(), expires: 0, _held: Held { total: total.clone(), bytes } }
    }

    #[test]
    fn a_request_is_named_by_what_it_would_do_and_a_send_by_whom_it_is_sent_to() {
        let total = Arc::new(AtomicUsize::new(0));
        let send = record("send", "session 'reader' (s111111)", &total, 0);
        let create = record("create", "a new Codex session in /work", &total, 0);
        assert_eq!(send.named(), "send to session 'reader' (s111111)");
        assert_eq!(create.named(), "a new Codex session in /work", "a creation is named by what it would make, with no word before it");
        assert_eq!(send.declined_words(), "declined: the person did not allow this send to session 'reader' (s111111). Do not ask again unless the person tells you to.");
        assert_eq!(create.expired_words(), "expired: the person did not decide within 12 hours, so the a new Codex session in /work was dropped and nothing was done. Ask again only if it still matters.");
    }

    #[test]
    fn the_bytes_a_request_held_are_given_back_when_it_is_gone_and_a_request_is_found_by_its_number() {
        let total = Arc::new(AtomicUsize::new(0));
        let mut pending = Pending::default();
        pending.records.push(record("send", "a", &total, 300));
        pending.records.push(record("send", "b", &total, 50));
        assert_eq!(total.load(Ordering::Relaxed), 350);
        assert!(pending.has(7) && !pending.has(8));
        pending.records.pop();
        assert_eq!(total.load(Ordering::Relaxed), 300, "only the share of the request that went");
        drop(pending);
        assert_eq!(total.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn starts_later_names_exactly_the_screen_and_clipboard_tools() {
        for tool in ["capture", "clipboard_read", "clipboard_write", "computer"] {
            assert!(starts_later(tool), "{tool}");
        }
        for tool in ["send", "broadcast", "fleet", "create", "history", "llm_endpoints", "bot", ""] {
            assert!(!starts_later(tool), "{tool}");
        }
        assert_eq!(known_tool("broadcast"), Some("broadcast"));
        assert_eq!(known_tool("fleet"), Some("fleet"));
    }
}
