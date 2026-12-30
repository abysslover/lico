//! The things said in a record, collected line by line (`M25-P20`): the one place that decides what a saying is, for the opening of a tab, the follower and the adapters of `records`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};

use lico_util::time::parse_iso8601_ts;
use serde_json::Value;

use crate::messages::{claude_msg_text, codex_msg_text, is_codex_system_text};

/// One thing said, as a record keeps it: whose, what, and when (seconds; `None` when the line carries no readable time).
pub type Turn = (bool, String, Option<u64>);

/// The things said in a record, taken one line of it at a time (`M25-P20`): the one place that decides what a saying is, for the opening of a tab, the follower and the adapters of `records`.
/// Only the newest `limit` bytes of text are kept (the oldest sayings go first, and are counted in `dropped`), so that a record of a gigabyte is read in a bounded memory.
pub struct Sayings {
    claude: bool,
    turns: VecDeque<Turn>,
    events: VecDeque<Turn>,
    bytes: usize,
    limit: usize,
    /// How many sayings were dropped from the front because of the bound.
    pub dropped: usize,
}

impl Sayings {
    pub fn new(provider: &str, limit: usize) -> Sayings {
        Sayings { claude: provider == "claude", turns: VecDeque::new(), events: VecDeque::new(), bytes: 0, limit, dropped: 0 }
    }

    fn keep(&mut self, event: bool, turn: Turn) {
        self.bytes += turn.1.len();
        let queue = if event { &mut self.events } else { &mut self.turns };
        queue.push_back(turn);
        while self.bytes > self.limit {
            let oldest = if event { self.events.pop_front() } else { self.turns.pop_front() };
            let Some(old) = oldest else { break };
            self.bytes -= old.1.len();
            self.dropped += 1;
        }
    }

    /// One line of the record, parsed.
    pub fn feed(&mut self, v: &Value) {
        let at = v.get("timestamp").and_then(Value::as_str).and_then(parse_iso8601_ts); // both programs stamp every line of the record
        if self.claude {
            let user = match v.get("type").and_then(Value::as_str) {
                Some("user") => true,
                Some("assistant") => false,
                _ => return,
            };
            if let Some(t) = claude_msg_text(v, user) {
                self.keep(false, (user, t, at));
            }
        } else if let Some((user, text)) = codex_msg_text(v) {
            self.keep(false, (user, text, at));
        } else if v.get("type").and_then(Value::as_str) == Some("event_msg") {
            let ptype = v.pointer("/payload/type").and_then(Value::as_str).unwrap_or("");
            let said = v.pointer("/payload/message").and_then(Value::as_str).filter(|m| !m.trim().is_empty());
            match (ptype, said) {
                ("user_message", Some(m)) if !is_codex_system_text(m) => self.keep(true, (true, m.to_string(), at)),
                ("agent_message", Some(m)) => self.keep(true, (false, m.to_string(), at)),
                _ => {}
            }
        }
    }

    /// What was said, oldest first. `fallback`: a record that has no message of its own is read from its events (what opening a conversation does); the follower does not, a message and its
    /// event are two lines that may fall on two sides of a look, and a thing said would be shown twice.
    pub fn finish(self, fallback: bool) -> Vec<Turn> {
        if self.turns.is_empty() && fallback {
            self.events.into()
        } else {
            self.turns.into()
        }
    }
}

/// The things said in the lines of a record, as `Sayings` takes them.
pub fn read_turns(provider: &str, reader: impl Read, fallback: bool) -> Vec<Turn> {
    let mut said = Sayings::new(provider, usize::MAX);
    for line in BufReader::new(reader).lines().flatten() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            said.feed(&v);
        }
    }
    said.finish(fallback)
}

#[cfg(test)]
#[path = "../../../tests/components/sayings/unit/said__tests.rs"]
mod tests;
