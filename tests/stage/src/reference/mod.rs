//! What the messages of a program become: the lines of the record, what the person is asked, and what is sent back. It is written a second time here, on purpose apart from the host, and the host is
//! compared with it: a fault in one of the two shows. So nothing here may call the mapping of the host (`lico_text::leads`, `lico_text::sanitize`, the adapters). Only the table of the marks is
//! shared: it is data, and its own tests hold it to Unicode 15.
//!
//! A line of the record is one line of UTF-8; what a program sends is not trusted.

pub mod agy;
pub mod claude;
pub mod codex;

use serde_json::Value;
use std::collections::BTreeMap;

/// Characters of what the person is asked.
pub const MAX_PROMPT: usize = 200;
/// Bytes of a line of the record.
pub const MAX_RECORD: usize = 4096;
/// Bytes of a line of what the agent says.
pub const MAX_SAID: usize = 64 * 1024;
/// Lines shown of the result of a tool.
pub const MAX_RESULT_LINES: usize = 20;

const TAG: &str = "[agent] ";
/// A lead counts when a space or the end of the line follows it.
const LEADS: [&str; 4] = [">>", "<<", "$", ">"];
const NOTES: [&str; 21] = [
    "session started", "session closed", "provider reconnected", "provider disconnected", "tool", "tool error", "error", "patch", "input refused", "account changed", "account issue",
    "peer turn started", "peer reply", "host notice", "call summary", "continued yes", "continued no", "auto-allowed", "compacted", "new context", "person",
];
const NOTES_BEGIN: [&str; 6] = ["turn ", "exit ", "tool ", "log recovered:", "lico call ", "host verification:"];

/// What a sequence of messages became.
#[derive(Debug, Default)]
pub struct Mapped {
    pub records: Vec<String>,
    /// What waits for the person when the sequence ends: `request_id`, `prompt`, and for agy the `options`.
    pub approvals: Vec<Value>,
    /// What is sent back, in order.
    pub responses: Vec<Value>,
    /// What gave no line, with how often it came.
    pub ignored: BTreeMap<String, u64>,
}

impl Mapped {
    fn emit(&mut self, line: &str) {
        self.records.push(cut(&cleaned(line), MAX_RECORD).to_string());
    }

    fn emit_agent(&mut self, line: &str, most: usize) {
        self.records.push(agent_record(line, most));
    }

    fn ignore(&mut self, what: impl Into<String>) {
        *self.ignored.entry(what.into()).or_default() += 1;
    }

    /// The first line of what is sent to another session.
    fn emit_sent(&mut self, given: &Value) {
        let (Some(to), Some(text)) = (given["to"].as_str(), given["text"].as_str()) else { return };
        let first = cleaned(lines_of(text).find(|line| !line.trim().is_empty()).unwrap_or_default());
        if !to.is_empty() && !first.is_empty() {
            self.emit(&format!("> [to {}] {}", first_chars(&cleaned(to), 7), cut(&first, 240)));
        }
    }
}

/// `text` in at most `most` bytes, never through a character.
fn cut(text: &str, most: usize) -> &str {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn first_chars(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// What the person is asked, with `…` where it was cut.
fn prompt_of(text: &str) -> String {
    if text.chars().count() <= MAX_PROMPT { text.to_string() } else { first_chars(text, MAX_PROMPT - 1) + "…" }
}

fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}'])
}

/// `text` without each part that `ends` finds at an escape character; it is given what follows that character and says how many bytes of it go.
fn without(text: &str, ends: impl Fn(&str) -> Option<usize>) -> String {
    let (mut kept, mut rest) = (String::new(), text);
    while let Some(at) = rest.find('\x1b') {
        kept.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match ends(after) {
            Some(length) => rest = &after[length..],
            None => {
                kept.push('\x1b');
                rest = after;
            }
        }
    }
    kept + rest
}

/// The length of a title sequence: `]` and on to BEL or to an escape character with a backslash.
fn title(after: &str) -> Option<usize> {
    let end = after.strip_prefix(']')?.find(['\x07', '\x1b'])? + 1;
    let tail = &after[end..];
    if tail.starts_with('\x07') { Some(end + 1) } else { tail.starts_with("\x1b\\").then_some(end + 2) }
}

/// The length of a control sequence: `[`, digits with `;` and `?`, the characters from space to `/`, and one from `@` to `~`.
fn control(after: &str) -> Option<usize> {
    let rest = after.strip_prefix('[')?;
    let body = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';' || c == '?').trim_start_matches(|c| (' '..='/').contains(&c));
    body.starts_with(|c| ('@'..='~').contains(&c)).then(|| after.len() - body.len() + 1)
}

/// Without terminal sequences, controls and the characters that draw nothing or turn the order; a tab and a line end become a space. U+200C and U+200D stay.
pub fn cleaned(text: &str) -> String {
    let text = without(&without(&without(text, title), control), |after| after.starts_with(|c| ('@'..='_').contains(&c)).then_some(1));
    let drawn = |c: &char| {
        let unseen = matches!(*c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
        !c.is_control() && !unseen
    };
    text.replace(['\t', '\n', '\r'], " ").chars().filter(drawn).collect()
}

/// Whether a character draws nothing: what Unicode calls default-ignorable, the format characters, the marks and U+2800.
fn draws_nothing(c: char) -> bool {
    let ignorable = matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}');
    ignorable || lico_text::marks::RANGES.iter().any(|(first, last)| (*first..=*last).contains(&(c as u32)))
}

/// Whether a line begins like one the host writes, whatever draws nothing in it and whatever white space is before it.
fn reserved(line: &str) -> bool {
    let bare: String = line.chars().filter(|c| !draws_nothing(*c)).collect();
    let bare = bare.trim_start();
    let closed = |rest: &str| rest.is_empty() || rest.starts_with(' ');
    if LEADS.iter().any(|lead| bare.strip_prefix(lead).is_some_and(closed)) {
        return true;
    }
    let Some((note, after)) = bare.strip_prefix('[').and_then(|rest| rest.split_once(']')) else { return false };
    let folded = {
        let more = note.trim_start_matches(|c: char| c.is_ascii_digit());
        note.starts_with("a long line is cut") || (more.len() < note.len() && more.starts_with(" more line"))
    };
    closed(after) && (folded || NOTES.contains(&note) || NOTES_BEGIN.iter().any(|begin| note.starts_with(begin)))
}

/// A line of the agent as a line of the record: cleaned, with the tag when it begins like one of the host, and then cut.
pub fn agent_record(line: &str, most: usize) -> String {
    let clean = cleaned(line);
    let whole = if reserved(&clean) { format!("{TAG}{clean}") } else { clean };
    cut(&whole, most).to_string()
}

/// The text of a value as a person reads it: a text without quotes, anything else as JSON.
fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| if value.is_null() { String::new() } else { value.to_string() }, str::to_string)
}
