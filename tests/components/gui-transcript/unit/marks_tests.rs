use super::*;
use crate::transcript::{compute_visible_transcript, ROLE_PEER_BG, ROLE_USER_BG, STYLE_AGENT, STYLE_USER};
use std::collections::VecDeque;

const USER: u16 = STYLE_USER | ROLE_USER_BG;

/// The lines as they are drawn, from the lines of the record; a line that names `api` opens a call.
fn drawn(lines: &[&str]) -> Vec<Entry> {
    let held: VecDeque<(i64, String)> = lines.iter().enumerate().map(|(i, line)| (i as i64, line.to_string())).collect();
    mark(compute_visible_transcript(&held, held.len(), false), |line| line.contains("'api'"))
}

fn texts(lines: &[&str]) -> Vec<String> {
    drawn(lines).into_iter().map(|entry| entry.2).collect()
}

#[test]
fn a_short_message_has_nothing_to_press_and_a_long_one_has_its_mark_in_the_first_line_only() {
    assert_eq!(texts(&[">> thanks", "You are welcome.", ">> one", ">>", ">> two"]), ["|  thanks", "You are welcome.", ">> one", "| ", "|  two"]);
    let long = format!(">> {}", "word ".repeat(30));
    assert_eq!(texts(&[&long]), [long.as_str()], "one line that is longer than a folded one is wide can be folded");
}

#[test]
fn the_line_of_another_session_keeps_its_mark_where_it_leads_to_a_call() {
    let api = ">> [from session 'api' (s012345) | 14:02 | message | 5 B]";
    let web = ">> [from session 'web' (s012346) | 14:02 | message | 5 B]";
    assert_eq!(texts(&[api, ">> hello", web, ">> hello"]), [api, "|  hello", "|  [from session 'web' (s012346) | 14:02 | message | 5 B]", "|  hello"]);
    assert_eq!(texts(&[web, ">> hello", ">> again"])[0], web, "and where there is more than one line under it");
}

#[test]
fn what_was_sent_has_the_same_marks_the_other_way_round() {
    let sent = "<< [to session 'web' (s012346) | 14:02 | 9 B]";
    assert_eq!(texts(&[sent, "<< hello", "<< again"]), [sent, "|  hello", "|  again"]);
    assert_eq!(texts(&[sent, "<< hello"]), ["|  [to session 'web' (s012346) | 14:02 | 9 B]", "|  hello"]);
}

#[test]
fn a_drawn_line_is_as_long_as_the_written_one_and_gives_it_back() {
    let lines = [">> [from session 'web' (s012346) | 14:02 | message | 5 B]", ">> see notes/a.md", ">>", "an answer | of the agent", ">> ok", "<< [to session 'web' (s012346) | 14:02 | 9 B]", "<< yes"];
    for (entry, line) in drawn(&lines).iter().zip(lines) {
        assert_eq!(entry.2.len(), line.len(), "a name of a file is where it was: {line}");
        assert_eq!(written(&entry.2, entry.3), line);
    }
}

#[test]
fn a_folded_block_and_what_the_agent_says_are_as_they_were() {
    let entries = vec![(0, 0, "\u{25b8} >> first  / 4 lines".to_string(), USER | ROLE_BLOCK_FOLDED), (4, 4, "| a | table |".to_string(), STYLE_AGENT)];
    assert_eq!(mark(entries.clone(), |_| false), entries);
    for entry in &entries {
        assert_eq!(written(&entry.2, entry.3), entry.2);
    }
    assert_eq!(written("|  x", STYLE_USER | ROLE_PEER_BG), ">> x");
    assert_eq!(written("|x", USER), "|x", "no mark of this module");
}

#[test]
fn voice_blocks_use_the_same_marks_as_typed_user_blocks() {
    assert_eq!(texts(&["[voice]", ">> first voice", ">> second voice", ">> third voice"]), [">> first voice", "|  second voice", "|  third voice"]);
    let role = crate::transcript::STYLE_VOICE | crate::transcript::ROLE_VOICE_BG;
    assert_eq!(written("|  second voice", role), ">> second voice");
    assert_eq!(texts(&["[voice]", ">> short voice"]), ["|  short voice"]);
}
