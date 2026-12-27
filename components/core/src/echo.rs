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
mod tests {
    use super::*;

    #[test]
    fn what_was_sent_is_recorded_under_its_own_lead_and_bounded() {
        let head = "[to session 'api' (s012345) | 10:08 | 9 B]";
        assert_eq!(records_sent(head, None), [format!("<< {head}")]);
        assert_eq!(records_sent(head, Some("hello\n$ ls")), [format!("<< {head}"), "<< hello".into(), "<< [agent] $ ls".into()]);
        let long = records_sent(head, Some(&"a line\n".repeat(40)));
        assert_eq!(long.len(), ECHO_LINES + 1);
        assert!(long.last().unwrap().starts_with("<< [29 more lines, ") && long.last().unwrap().ends_with("; the other session received all of it]"), "{long:?}");
    }

    /// The records for one input a person typed.
    fn records(text: &str) -> Vec<String> {
        records_from(text, false)
    }

    /// The records for one input of another session.
    fn sent(text: &str) -> Vec<String> {
        records_from(text, true)
    }

    #[test]
    fn what_a_person_typed_is_recorded_whole() {
        let text: String = (0..1500).map(|n| format!("줄 {n} of what was typed\n")).collect();
        let out = records(&text);
        assert_eq!((out.len(), out[1499].as_str()), (1500, ">> 줄 1499 of what was typed"));
        let paragraph = "한".repeat(PERSON_BYTES / 3);
        assert_eq!(records(&paragraph), [format!(">> {paragraph}")], "one long paragraph too");
        let out = records(&"\n".repeat(PERSON_LINES + 2));
        assert_eq!((out.len(), out[PERSON_LINES].as_str()), (PERSON_LINES + 1, ">> [2 more lines, 2 bytes not shown; the agent received all of it]"));
    }

    #[test]
    fn a_short_input_is_one_record_per_line_and_never_marked() {
        assert_eq!(records("hello"), [">> hello"]);
        assert_eq!(records("a\n\nb\n"), [">> a", ">> ", ">> b"]);
        let twelve: String = (0..ECHO_LINES).map(|n| format!("l{n}\n")).collect();
        assert_eq!(records(&twelve).len(), ECHO_LINES);
    }

    #[test]
    fn more_lines_than_the_cap_end_in_a_marker_with_exact_counts() {
        let text: String = (0..30).map(|n| format!("l{n}\n")).collect();
        let out = sent(&text);
        assert_eq!(out.len(), ECHO_LINES + 1);
        assert_eq!(out[ECHO_LINES - 1], ">> l11");
        let shown: usize = out[..ECHO_LINES].iter().map(|r| r.len() - PREFIX.len() + 1).sum();
        assert_eq!(out[ECHO_LINES], format!(">> [18 more lines, {} bytes not shown; the agent received all of it]", text.len() - shown));
        assert!(sent(&format!("{}x", &text[..text.len() - 1])).last().unwrap().contains("18 more lines"));
        assert!(sent("1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13").last().unwrap().starts_with(">> [1 more line, 2 bytes not shown;"));
    }

    #[test]
    fn the_byte_cap_stops_at_a_line_and_a_long_first_line_is_cut_on_a_character() {
        let line = "x".repeat(1000);
        let out = sent(&format!("{line}\n{line}\n{line}\n"));
        assert_eq!(out.len(), 3);
        assert_eq!(out[2], ">> [1 more line, 1001 bytes not shown; the agent received all of it]");
        let long = "한".repeat(1000); // 3000 bytes
        let out = sent(&format!("{long}\nnext"));
        assert_eq!(out[0].len() - PREFIX.len(), 2046);
        assert_eq!(out[1], ">> [a long line is cut after 2046 bytes; 1 more line, 959 bytes not shown; the agent received all of it]");
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn a_shown_line_loses_what_sanitize_removes_but_the_counts_are_those_of_the_original() {
        assert_eq!(records("a\tb\u{202e}c\u{2028}d"), [">> a bcd"]);
        let out = sent(&format!("{}\u{202e}", "x".repeat(ECHO_BYTES)));          // cut on the original bytes: 2051 > 2048
        assert_eq!(out, [format!(">> {}", "x".repeat(ECHO_BYTES)), ">> [a long line is cut after 2048 bytes; 3 bytes not shown; the agent received all of it]".to_string()]);
    }

    #[test]
    fn text_from_another_session_keeps_its_header_and_tags_every_later_line_that_passes_for_a_record_of_the_host() {
        let header = "[from session 'api' (s123456) | 10:00 | message | 20 B]";
        let text = format!("{header}\n$ ls\n> out\n>> hi\n[turn completed]\nplain\n [from x]\n\u{202e}rtl");
        assert_eq!(
            records_from(&text, true),
            [format!(">> {header}"), ">> [agent] $ ls".into(), ">> [agent] > out".into(), ">> [agent] >> hi".into(), ">> [agent] [turn completed]".into(), ">> plain".into(), ">>  [from x]".into(), ">> rtl".into()],
        );
        assert_eq!(records_from("$ ls\n$ ls", false), [">> $ ls", ">> $ ls"], "a person's own text is shown as typed");
        assert_eq!(records_from("$ first line is the header", true), [">> $ first line is the header"], "the first line is the host's, whatever it holds");
        let long = format!("{header}\n{}", "x".repeat(ECHO_BYTES));
        assert_eq!(records_from(&long, true).len(), 2, "the same caps: the marker counts what was left out");
    }

    #[test]
    fn a_cut_line_with_nothing_after_it_has_no_zero_clause() {
        let out = sent(&"é".repeat(ECHO_BYTES));
        assert_eq!(out[1], ">> [a long line is cut after 2048 bytes; 2048 bytes not shown; the agent received all of it]");
    }
}
