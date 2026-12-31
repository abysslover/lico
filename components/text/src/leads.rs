//! How a history record begins says who wrote it. A record has no kind field: the window styles `>> ` as text a person sent, and reads `[turn …]` as the
//! edge of a turn; the rigs and the people reading a log take `$ ` for a command, `> ` for its output and the bracketed texts for the host's own notes.
//! Text from the agent (what it says, what a command prints) is written by someone else, so a line of it that begins like one of those would pass for
//! what the host wrote. Such a line gets `[agent] ` in front, once; the text itself is kept as it is.
//! The decision is made on a skeleton of the line (characters that draw nothing removed, leading white space removed), not on the line, so that it does
//! not depend on a complete list of invisible characters; the characters `sanitize` drops are gone before it runs.

use crate::{clip, sanitize};

pub const TAG: &str = "[agent] ";

/// Leads of a person's text, of what the session sent to another one (`<<`, M33-P14), a command and its output. A lead counts when a space or the end of the record follows it.
const LEADS: &[&str] = &[">>", "<<", "$", ">"];
/// The host's own notes, whole bracket texts (`[session started] model=…` is one of them).
const NOTES: &[&str] = &[
    "session started", "session closed", "provider reconnected", "provider disconnected", "tool", "tool error", "error", "patch", "input refused",
    "account changed", "account issue", "peer turn started", "peer reply", "host notice", "call summary",
    "continued yes", "continued no", "auto-allowed", "compacted", "not compacted", "new context", "person", "voice",
];
/// Bracket texts that begin like this: `[turn started]`, `[turn completed]`, `[turn failed] …`, `[exit 0]`, `[exit unknown]`,
/// `[log recovered: 12 byte(s) of a damaged tail and 1 segment(s) set aside]` (written by `registry` when a log is recovered).
const NOTE_STEMS: &[&str] = &["turn ", "exit ", "tool ", "log recovered:", "lico call ", "host verification:"];

/// Characters that draw nothing (Unicode's default-ignorable set, with the ones `sanitize::dropped` lists, and the two line separators).
pub fn invisible(c: char) -> bool {
    matches!(c as u32,
        0x00ad | 0x034f | 0x061c | 0x115f..=0x1160 | 0x17b4..=0x17b5 | 0x180b..=0x180f | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f
        | 0x3164 | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff0..=0xfff8 | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a | 0xe0000..=0xe0fff)
}

/// Those, and the ones that draw nothing alone or only on the character before them: the format characters, the nonspacing and enclosing marks and U+2800 (`marks`).
pub fn ignorable(c: char) -> bool {
    crate::marks::covers(c) || invisible(c)
}

fn skeleton(record: &str) -> String {
    record.chars().filter(|c| !ignorable(*c)).collect::<String>().trim_start().to_string()
}

/// The bracket texts of the echo's marker: `[3 more lines, 10 bytes not shown; …]`, `[a long line is cut after 2048 bytes; …]`.
fn fold_marker(note: &str) -> bool {
    let digits = note.chars().take_while(char::is_ascii_digit).count();
    note.starts_with("a long line is cut") || (digits > 0 && note[digits..].starts_with(" more line"))
}

/// Whether a record begins like something the host writes.
pub fn reserved(record: &str) -> bool {
    let skeleton = skeleton(record);
    let closed = |rest: &str| rest.is_empty() || rest.starts_with(' ');
    if LEADS.iter().any(|lead| skeleton.strip_prefix(lead).is_some_and(closed)) {
        return true;
    }
    let Some((note, after)) = skeleton.strip_prefix('[').and_then(|inner| inner.split_once(']')) else { return false };
    closed(after) && (NOTES.contains(&note) || NOTE_STEMS.iter().any(|stem| note.starts_with(stem)) || fold_marker(note))
}

/// One line of agent text as a record: cleaned, and tagged when it begins like a record of the host.
/// Applying it to its own result changes nothing: `[agent] ` is not a lead.
pub fn agent_line(line: &str) -> String {
    let clean = sanitize(line);
    if reserved(&clean) {
        format!("{TAG}{clean}")
    } else {
        clean
    }
}

/// Whether a skeleton begins with a character that a reader takes for the bracket of the header the host writes in front of a text from another session: an ASCII
/// `[`, or an opening bracket or initial quotation mark of another script (Unicode Ps and Pi, `marks::opens`: a fullwidth bracket, a corner bracket). Only that
/// character is looked at, not the letters after it: a letter of another script (a Cyrillic o, a fullwidth f) can stand for each of those of `from`, and no list
/// of such letters is complete.
fn header_like(skeleton: &str) -> bool {
    skeleton.chars().next().is_some_and(|first| first == '[' || crate::marks::opens(first))
}

/// A line of text from another session that begins with a bracket like the header the host writes in front of it (`header_like`) gets one leading space, so that no
/// line but the host's own begins that way (S03a). Judged on the skeleton, like `reserved`: white space or a character that draws nothing in front does not hide it.
/// The text is kept as it is. The cost is a space in front of every line of an agent's own that begins with such a bracket (`[1] ...`, a line in curly quotes) and of
/// the host's own notes in the lines of a history. A quote in front of it (`> [from ...`) is not a line start and is not looked at.
pub fn defuse(line: &str) -> String {
    if header_like(&skeleton(line)) {
        format!(" {line}")
    } else {
        line.to_string()
    }
}

/// The record for one line of agent text: the bound is applied after the tag.
pub fn agent_record(line: &str, max: usize) -> String {
    clip(&agent_line(line), max)
}

/// A text an agent wrote, cleaned once; `removed` is how many characters it lost (escape sequences count by their characters, a line end that changes does not).
#[derive(Debug, PartialEq)]
pub struct Cleaned {
    pub text: String,
    pub removed: usize,
}

/// The characters of a text that are removed for what they hide, besides those `strip` drops: U+200C and U+200D stay (see `lico_util::shape::dropped`) and so do the two
/// selectors that make a character text or emoji, which stay only alone (`agent_text`).
fn hidden(c: char) -> bool {
    let code = c as u32;
    !matches!(code, 0x200c | 0x200d | 0xfe0e | 0xfe0f) && (invisible(c) || matches!(code, 0xfff9..=0xfffb | 0x13430..=0x1343f) || lico_util::shape::dropped(code))
}

fn selector(c: char) -> bool {
    matches!(c, '\u{fe0e}' | '\u{fe0f}')
}

/// The text of an agent as it is shown to a person and handed to a session: line ends are line feeds; escape sequences, controls and every character that draws
/// nothing or moves what is drawn are gone; a tab, a line feed, the spaces, the marks that go on a letter and the joiners of a script or an emoji stay.
/// A selector stays when it is alone and stands directly after a character that is not a space (a run of them carries data and a lone one at a start or after a
/// space changes nothing). Cleaning what is clean changes nothing. The count is of characters, escape sequences included, after the line ends are set.
pub fn agent_text(text: &str) -> Cleaned {
    let lines = text.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = crate::strip(&lines, true).chars().filter(|c| !hidden(*c)).collect();
    let mut clean = String::with_capacity(chars.len());
    for (k, &c) in chars.iter().enumerate() {
        if selector(c) {
            let alone = k > 0 && !selector(chars[k - 1]) && chars.get(k + 1).is_none_or(|next| !selector(*next));
            if !alone || chars[k - 1].is_whitespace() || matches!(chars[k - 1], '\u{200c}' | '\u{200d}') {
                continue;
            }
        }
        clean.push(c);
    }
    Cleaned { removed: lines.chars().count() - clean.chars().count(), text: clean }
}

#[cfg(test)]
#[path = "../../../tests/components/text/unit/leads__tests.rs"]
mod tests;
