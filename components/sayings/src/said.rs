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
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    /// What was said and by whom, without the times (those have their own test).
    fn said_in(provider: &str, reader: impl Read) -> Vec<(bool, String)> {
        read_turns(provider, reader, true).into_iter().map(|(user, text, _)| (user, text)).collect()
    }

    #[test]
    fn the_transcript_of_a_resumed_claude_chat_has_what_was_said_and_not_the_markup_of_a_command_or_orcas_wake_up() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"}}
{"type":"user","message":{"role":"user","content":"You have 1 orchestration message. Run `orca orchestration check --terminal term_1`."}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}
"#;
        let turns = said_in("claude", Cursor::new(text.as_bytes().to_vec()));
        assert_eq!(turns, vec![(true, "/orchestration fix the bug".to_string()), (true, "plan the release".to_string()), (false, "done".to_string())]);
    }

    #[test]
    fn the_transcript_of_a_resumed_codex_chat_has_no_wake_up_sentence_either_as_a_record_or_as_an_event() {
        let wake_up = "You have 1 orchestration message. Run `orca orchestration check`.";
        let item = |text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}}).to_string();
        let event = |text: &str| json!({"type": "event_msg", "payload": {"type": "user_message", "message": text}}).to_string();
        let both = [item(wake_up), item("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", Cursor::new(both.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
        let events = [event(wake_up), event("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", Cursor::new(events.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
    }

    #[test]
    fn each_saying_of_a_claude_or_codex_record_carries_the_time_of_its_line() {
        let claude = r#"{"type":"user","timestamp":"2026-11-27T23:29:05.123Z","message":{"role":"user","content":"first question"}}
{"type":"assistant","timestamp":"2026-11-27T23:29:40.000Z","message":{"role":"assistant","content":[{"type":"text","text":"first answer"}]}}
{"type":"user","message":{"role":"user","content":"a line with no time"}}
{"type":"user","timestamp":"not a time","message":{"role":"user","content":"a line with a bad time"}}
{"type":"user","timestamp":"2026-11-28T01:07:00+09:00","message":{"role":"user","content":"a line with an offset"}}
"#;
        let turns = read_turns("claude", Cursor::new(claude.as_bytes().to_vec()), true);
        assert_eq!(turns.iter().map(|t| t.2).collect::<Vec<_>>(), vec![Some(1_795_822_145), Some(1_795_822_180), None, None, Some(1_795_795_620)]);
        let codex = |at: &str, text: &str| json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}]}}).to_string();
        let turns = read_turns("codex", Cursor::new(codex("2026-11-28T00:00:00Z", "said").into_bytes()), true);
        assert_eq!(turns, vec![(false, "said".to_string(), Some(1_795_824_000))]);
        let event = json!({"timestamp": "2026-11-28T00:00:01Z", "type": "event_msg", "payload": {"type": "agent_message", "message": "by event"}}).to_string();
        assert_eq!(read_turns("codex", Cursor::new(event.into_bytes()), true), vec![(false, "by event".to_string(), Some(1_795_824_001))], "the fallback of events has the time too");
    }
}
