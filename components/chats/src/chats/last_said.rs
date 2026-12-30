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
mod tests {
    use super::*;

    struct TempRecord(std::path::PathBuf, std::path::PathBuf);

    impl std::ops::Deref for TempRecord {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.1
        }
    }

    impl Drop for TempRecord {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn record(name: &str, lines: &[Value]) -> TempRecord {
        let dir = std::env::temp_dir().join(format!("lico_last_said_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        TempRecord(dir, path)
    }

    fn said(who: &str, text: &str) -> Value {
        json!({"type": who, "message": {"role": who, "content": [{"type": "text", "text": text}]}})
    }

    #[test]
    fn the_last_words_of_both_are_given_in_their_order_and_nothing_that_a_program_said_for_the_person() {
        let tool = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": "a file"}]}});
        let mut lines = vec![
            said("user", "an old question"), said("assistant", "an old answer"), said("user", "Build it\nand test it"), said("assistant", "It is **done**: `make` ran.\n\n- all\n- passed"), tool,
        ];
        lines.extend(["[from lico | 14:22 | new context]\nThis session", "[from session 'A' (s1) | 14:27 | message]\nhello", "<task-notification>x</task-notification>", "This session is being continued from a previous conversation that ran out of context."].map(|t| said("user", t)));
        let path = record("c.jsonl", &lines);
        assert_eq!(in_record("claude", &path).0, [(true, "Build it and test it".to_string()), (false, "It is done: make ran. all passed".to_string())]);
        lines.push(said("user", "Now the next one"));
        assert_eq!(in_record("claude", &record("d.jsonl", &lines)).0.last().unwrap(), &(true, "Now the next one".to_string()), "asked and not answered yet: the question stands last");
        assert!(in_record("claude", Path::new("/nowhere.jsonl")).0.is_empty());
    }

    #[test]
    fn a_codex_record_is_read_too_and_a_long_saying_is_cut() {
        let turn = |who: &str, text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": who, "content": [{"type": "input_text", "text": text}]}});
        let path = record("r.jsonl", &[turn("user", "<environment_context>x"), turn("user", "Look at it"), turn("assistant", &"word ".repeat(400))]);
        let last = in_record("codex", &path).0;
        assert_eq!(last[0], (true, "Look at it".to_string()));
        assert!(!last[1].0 && last[1].1.chars().count() == CHARS + 1 && last[1].1.ends_with('…'));
    }
}
