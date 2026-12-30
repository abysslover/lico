//! A program of agy is told of the Dashboard decision tool in a folder: a note stands before the words of the first prompt after each of its starts, and the person never reads it, neither in the record nor in the history.

use lico_stage::agy::{agy_host, blocks, conversation, put_store, servers, talk, NOTE_URI};
use lico_stage::agy_store::Step;
use lico_stage::flows::{host_of_three, project};
use lico_stage::{lines, new_session, wait_until, Folder, Host};
use serde_json::json;

use super::store::open;

/// What the prompts of a start were made of.
fn kinds(folder: &Folder, start: usize) -> Vec<Vec<String>> {
    blocks(folder, start).iter().map(|prompt| prompt.iter().map(|b| b["type"].as_str().unwrap().to_string()).collect()).collect()
}

/// The note of a start: one line before the words of its first prompt, and in no other.
#[track_caller]
pub fn note(folder: &Folder, start: usize) -> String {
    let all = kinds(folder, start);
    assert!(all[0] == ["resource", "text"] && all[1..].iter().all(|later| later == &["text"]), "the program keeps it, so it is given once for a start: {all:?}");
    let given = blocks(folder, start)[0][0]["resource"].clone();
    assert!(given["uri"] == NOTE_URI && given["mimeType"] == "text/plain", "{given}");
    let text = given["text"].as_str().unwrap().to_string();
    assert!(!text.contains('\n'), "{text}");
    text
}

/// A place is told with the tool, as the program names it, exactly when this start was given the tool.
#[track_caller]
fn names(folder: &Folder, start: usize, words: &[&str]) {
    let text = note(folder, start);
    words.iter().for_each(|word| assert!(text.contains(word), "{word}: {text}"));
    assert!(!servers(folder, start).is_empty());
}

fn unread(host: &Host, session: &str) {
    let all = lines(&host.log, session);
    assert!(!all.iter().any(|l| l.contains("Lico note")), "{all:?}");
}

#[test]
fn a_session_in_a_folder_is_told_of_the_dashboard_once_and_a_scratch_session_gets_no_note() {
    let folder = Folder::new();
    let beta = project(folder.path(), "beta");
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();

    let (scratch, _) = new_session(&mut conn, "agy", json!({}));
    let entry = conn.session(&scratch);
    assert!(entry["scratch"] == true && entry.get("cwd").is_none(), "{entry}");
    talk(&mut conn, &host, &scratch, "hello scratch");
    assert_eq!(kinds(&folder, 0), [vec!["text"]], "a session with no folder gets no Lico note");

    let (plain, _) = new_session(&mut conn, "agy", json!({"cwd": beta}));
    talk(&mut conn, &host, &plain, "hello");
    names(&folder, 1, &["mcp_lico_decision", "대시보드", "replaces any earlier Lico note"]);
    assert!(!note(&folder, 1).contains("Bot"), "it is no Bot's (M31-P15)");
    assert_eq!(blocks(&folder, 1)[0][1], json!({"type": "text", "text": "hello"}));
    talk(&mut conn, &host, &plain, "second");
    assert_eq!(kinds(&folder, 1), [vec!["resource", "text"], vec!["text"]]);
    unread(&host, &plain);
}

#[test]
fn the_history_of_a_conversation_that_was_given_a_note_shows_what_was_said_and_not_the_note() {
    let folder = Folder::new();
    let head = format!("Content of {NOTE_URI}:\nLico note (it replaces any earlier Lico note): use mcp_lico_decision for Dashboard questions.\n");
    let words = "where are you?\nsecond line";
    let at = |after: u64| Some(super::store::BASE + after);
    let steps = [
        Step::person_in_blocks(0, at(0), Some(&format!("{head}{words}")), &[&head, words]),
        Step::program(1, at(1), Some("answer one"), None, Some("working in folder")),
        Step::person(2, at(5), "and now?"),
        Step::program(3, at(6), Some("answer two"), None, Some("still here")),
        Step::person_in_blocks(4, at(9), Some(&head), &[&head]), // a note and no words says nothing
    ];
    put_store(&folder, conversation(), &steps);
    let host = agy_host(&folder);
    let made = open(&folder, &mut host.conn());
    let sid = made["session"].as_str().unwrap();
    wait_until(|| lines(&host.log, sid).iter().any(|l| l.contains("still here")));
    let text = lines(&host.log, sid).join("\n");
    for said in [">> where are you?", "second line", "working in folder", ">> and now?", "still here"] {
        assert!(text.contains(said), "{said}: {text}");
    }
    assert!(!["Lico note", "lico://note", "Content of"].iter().any(|never| text.contains(never)), "{text}");
}
