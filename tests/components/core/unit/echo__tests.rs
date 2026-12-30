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
