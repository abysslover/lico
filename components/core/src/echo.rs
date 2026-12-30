//! What the history shows of an input the host accepted: all that a person typed (`M31-P07q`), and the first lines of what another session or the host sent.
//!
//! The provider keeps the whole text in its own record; the host keeps a marked copy so that a
//! prompt does not vanish after Enter, in any window, after a restart, and for every kind of session.
//! One input costs at most `PERSON_LINES + 1` records, one of a session `ECHO_LINES + 1`. Each shown line passes the same `sanitize` as every
//! other record (a bidi override or a line separator in a person's text must not reach the log raw);
//! the counts in the marker are those of the original text.

use lico_text::{clip, sanitize};
use lico_text::leads::agent_line;

/// The most lines of a person's text: only a text of nearly empty lines is longer, since an input holds `PERSON_BYTES` bytes.
pub const PERSON_LINES: usize = 4000;
/// The most bytes of a person's text: what an input may hold (`session.rs` holds the two to each other).
pub const PERSON_BYTES: usize = 64 * 1024;
/// The bounds of a text that another session or the host sent.
pub const ECHO_LINES: usize = 12;
pub const ECHO_BYTES: usize = 2048; // of line text, newlines not counted
/// History records have no kind field: this prefix is the marker. No other kind of record may begin
/// with it (`> ` is a tool result, `$ ` a command, `[` a note): the window styles `>> ` as text a person
/// (later also another session) sent. Agent text that begins like this is tagged by both adapters (`leads`).
pub const PREFIX: &str = ">> ";

/// The records for one input: at most so many lines and bytes (a person's text: `PERSON_LINES` and all of its bytes), then one marker with
/// exact counts when anything was left out. A first line over the byte cap is cut at the cap.
/// `session`: the text came from another session (S03a): its first line is the header the host wrote, and every line after it is agent text, which is
/// tagged when it begins like a record of the host (`leads`), so that nothing a session wrote passes for what a person or the host wrote.
pub fn records_from(text: &str, session: bool) -> Vec<String> {
    let (most_lines, most_bytes) = if session { (ECHO_LINES, ECHO_BYTES) } else { (PERSON_LINES, PERSON_BYTES) };
    let total = text.split_inclusive('\n').count();
    let mut out: Vec<String> = Vec::new();
    let (mut used, mut shown_len, mut cut) = (0, 0, None);
    for (index, piece) in text.split_inclusive('\n').enumerate().take(most_lines) {
        let line = piece.strip_suffix('\n').unwrap_or(piece);
        if used + line.len() <= most_bytes {
            out.push(format!("{PREFIX}{}", if session && index > 0 { agent_line(line) } else { sanitize(line) }));
            used += line.len();
            shown_len += piece.len();
        } else {
            if out.is_empty() {
                let head = clip(line, most_bytes);
                shown_len = head.len();
                cut = Some(head.len());
                out.push(format!("{PREFIX}{}", sanitize(&head)));
            }
            break;
        }
    }
    if text.is_empty() {
        out.push(PREFIX.to_string());
    }
    if shown_len < text.len() {
        let more = total - out.len();
        let lines = match more {
            0 => String::new(),
            1 => "1 more line, ".to_string(),
            _ => format!("{more} more lines, "),
        };
        let cut = cut.map(|k| format!("a long line is cut after {k} bytes; ")).unwrap_or_default();
        out.push(format!("{PREFIX}[{cut}{lines}{} bytes not shown; the agent received all of it]", text.len() - shown_len));
    }
    out
}

/// The marker of what the session itself sent to another session (M33-P14).
pub const SENT_PREFIX: &str = "<< ";

/// The records of a text the session sent: `head` (to whom, when, how much) and the first lines of `text`, bounded as the text of another session is.
/// Without a text only the head: the text is in the history already.
pub fn records_sent(head: &str, text: Option<&str>) -> Vec<String> {
    let whole = text.map_or_else(|| head.to_string(), |text| format!("{head}\n{text}"));
    let received = |line: String| line.replace("; the agent received all of it]", "; the other session received all of it]");
    records_from(&whole, true).into_iter().map(|line| format!("{SENT_PREFIX}{}", received(line[PREFIX.len()..].to_string()))).collect()
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/echo__tests.rs"]
mod tests;
