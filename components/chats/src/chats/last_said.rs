//! What was said last in a conversation (M33-P39, the owner's words of 2026-12-28): the last words of the person and the last words of the agent, as the box beside a card of the Chats tab shows them. They are read
//! when they are asked for, of one conversation, so that they are those of this moment: from the end of the program's own record, or from the record of the session that holds it where there is none (`agy`).
//! What a program put in the person's place (a hand-over of Lico, a message of another session, the summary of a shortened conversation, the notice of a task) is not the person's.

use std::path::Path;

use lico_core::core::Shared;
use lico_sayings::{claude_msg_text, codex_msg_text};
use lico_text::leads;
use serde_json::{json, Value};

use super::{model, ChatItem};

/// How much of a saying is given.
const CHARS: usize = 700;
/// How many lines of a session's record are looked at.
const LINES: i64 = 2_000;

/// Whether a text in the person's place was written by a program.
fn of_a_program(text: &str) -> bool {
    ["[from lico ", "[from session ", "[peer reply from ", "[lico call ", "This session is being continued from a previous conversation"].iter().any(|lead| text.trim_start().starts_with(lead))
}

/// A saying as running text: one line, the marks of its format taken away, cut at `CHARS`.
fn plain(text: &str) -> String {
    let text = text.replace("**", "").replace('`', "");
    let words = text.split_whitespace().filter(|w| !w.chars().all(|c| matches!(c, '#' | '-' | '|' | ':'))).collect::<Vec<_>>().join(" ");
    let mut cut: String = words.chars().filter(|c| !c.is_control()).take(CHARS).collect();
    if words.chars().count() > CHARS {
        cut.push('…');
    }
    cut
}

/// The last saying of each, the older first.
#[derive(Default)]
struct Last(Vec<(bool, String)>);

impl Last {
    /// The next saying, going back from the end; true when both are there.
    fn take(&mut self, person: bool, text: &str) -> bool {
        let said = plain(text);
        if !said.is_empty() && !(person && of_a_program(text)) && !self.0.iter().any(|(who, _)| *who == person) {
            self.0.insert(0, (person, said));
        }
        self.0.len() == 2
    }
}

/// From the end of the record of the program.
fn in_record(provider: &str, file: &Path) -> Last {
    let mut last = Last::default();
    let _ = model::backwards(file, &mut |line| {
        let Ok(v) = serde_json::from_slice::<Value>(line) else { return false };
        let said = match (provider, v["type"].as_str()) {
            ("claude", Some(who @ ("user" | "assistant"))) => claude_msg_text(&v, who == "user").map(|text| (who == "user", text)),
            ("claude", _) => None,
            _ => codex_msg_text(&v),
        };
        said.is_some_and(|(person, text)| last.take(person, &text))
    });
    last
}

/// From the end of the record of the session: `>> ` begins a line of the person, and what does not begin like a line of the host is the agent's.
fn in_session(shared: &Shared, session: &str) -> Last {
    let mut last = Last::default();
    let Some((view, until)) = lico_core::core::find(shared, session).map(|s| { let s = s.lock().unwrap(); (s.log_view(), s.last_seq() + 1) }) else { return last };
    let Ok(records) = view.read((until - LINES).max(0), until, LINES as usize) else { return last };
    let mut said: Vec<(Option<bool>, String)> = Vec::new(); // each run of lines of one side; none for the host
    for (_, record) in &records {
        for line in String::from_utf8_lossy(record).lines() {
            let (who, text) = match line.strip_prefix(">> ").or((line == ">>").then_some("")) {
                Some(text) => (Some(true), text),
                None if leads::reserved(line) => (None, ""),
                None => (Some(false), line.strip_prefix(leads::TAG).unwrap_or(line)),
            };
            match said.last_mut() {
                Some(run) if run.0 == who => { run.1.push('\n'); run.1.push_str(text); }
                _ => said.push((who, text.to_string())),
            }
        }
    }
    for (who, text) in said.iter().rev() {
        if who.is_some_and(|person| last.take(person, text)) {
            break;
        }
    }
    last
}

/// What was said last in the conversation of `it`: `[{"person": true, "text": "..."}, ...]`, the older first; empty when nothing is known.
pub(super) fn of(shared: &Shared, it: &ChatItem) -> Value {
    let mut last = it.file.as_deref().map(|file| in_record(&it.provider, file)).unwrap_or_default();
    if last.0.is_empty() {
        last = it.open_session.as_deref().map(|session| in_session(shared, session)).unwrap_or_default();
    }
    last.0.into_iter().map(|(person, text)| json!({"person": person, "text": text})).collect()
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/last_said__tests.rs"]
mod tests;
