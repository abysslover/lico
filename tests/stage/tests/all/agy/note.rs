//! A program of agy is told where it is (M25-P39): a note stands before the words of the first prompt after each of its starts, and the person never reads it, neither in the record nor in the history.

use lico_stage::agy::{agy_host, blocks, by_start, conversation, idle, put_store, servers, talk, NOTE_URI};
use lico_stage::agy_store::Step;
use lico_stage::flows::{host_of_three, project};
use lico_stage::{lines, new_session, protocol, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::path::Path;

use super::store::open;

/// Makes a Bot of a folder or of a session; what the host answered.
#[track_caller]
pub fn pin(conn: &mut Conn, request: Value) -> Value {
    let done = conn.ok(request.clone());
    assert_eq!(protocol::reply("bot.pin", &done), [""; 0], "{request}: {done}");
    let (address, bot) = (done["address"].as_str().unwrap(), done["bot"].as_str().unwrap());
    let number = address.strip_prefix("lico://bot/").unwrap();
    assert!(number == bot && number.len() == 12 && number.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{done}");
    done
}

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
    assert!(!all.iter().any(|l| l.contains("Lico note") || l.contains("Bots place (")), "{all:?}");
}

fn real(folder: &Path) -> String {
    folder.canonicalize().unwrap().to_str().unwrap().to_string()
}

#[test]
fn a_session_of_the_bots_place_is_told_so_with_its_first_words_and_again_when_a_pin_or_an_unpin_moved_it() {
    let folder = Folder::new();
    let alpha = project(folder.path(), "alpha");
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    let entry = conn.session(&sid);
    assert!(entry["scratch"] == true && entry.get("cwd").is_none(), "{entry}");
    talk(&mut conn, &host, &sid, "where are you?");
    names(&folder, 0, &["Bots place", "slide switch", "first tab", "replaces any earlier Lico note", "mcp_lico_bot(action=\"pin\")"]);
    assert_eq!(blocks(&folder, 0)[0][1], json!({"type": "text", "text": "where are you?"}), "the words are sent as they were said");
    talk(&mut conn, &host, &sid, "and now");
    assert_eq!(kinds(&folder, 0), [vec!["resource", "text"], vec!["text"]]);
    assert!(!lines(&host.log, &sid).iter().any(|l| l.contains("Bots place")));
    unread(&host, &sid);

    let done = pin(&mut conn, json!({"op": "bot.pin", "session": sid, "dir": alpha}));
    assert_eq!(done["moved"], true, "{done}");
    idle(&mut conn, &sid);
    talk(&mut conn, &host, &sid, "again");
    talk(&mut conn, &host, &sid, "and again");
    let address = done["address"].as_str().unwrap();
    names(&folder, 1, &["this session is the pinned Bot of the folder", &real(&alpha), address, "replaces any earlier Lico note", "mcp_lico_bot(action=\"unpin\")"]);
    assert!(!note(&folder, 1).contains("Bots place") && kinds(&folder, 1).len() == 2);

    let gone = conn.ok(json!({"op": "bot.unpin", "bot": address}));
    assert!(gone["moved"] == true && protocol::reply("bot.unpin", &gone).is_empty(), "{gone}");
    idle(&mut conn, &sid);
    talk(&mut conn, &host, &sid, "third");
    names(&folder, 2, &["this session is in the Bots place"]);
    assert!(!note(&folder, 2).contains("this session is the pinned Bot"));
    assert_eq!(by_start(&folder).len(), 3, "one start for each place");
    unread(&host, &sid);
}

#[test]
fn a_bot_made_of_a_folder_is_told_that_it_is_one_and_a_session_of_another_folder_only_of_the_dashboard() {
    let folder = Folder::new();
    let (alpha, beta) = (project(folder.path(), "alpha"), project(folder.path(), "beta"));
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let made = pin(&mut conn, json!({"op": "bot.pin", "dir": alpha, "kind": "agy"}));
    talk(&mut conn, &host, made["session"].as_str().unwrap(), "who are you?");
    names(&folder, 0, &["this session is the pinned Bot of the folder", &real(&alpha), made["address"].as_str().unwrap()]);
    let (plain, _) = new_session(&mut conn, "agy", json!({"cwd": beta}));
    talk(&mut conn, &host, &plain, "hello");
    names(&folder, 1, &["mcp_lico_decision", "대시보드"]);
    assert!(!note(&folder, 1).contains("Bot"), "it is no Bot's (M31-P15)");
    assert_eq!(blocks(&folder, 1)[0][1], json!({"type": "text", "text": "hello"}));
}

#[test]
fn the_history_of_a_conversation_that_was_given_a_note_shows_what_was_said_and_not_the_note() {
    let folder = Folder::new();
    let head = format!("Content of {NOTE_URI}:\nLico note (it replaces any earlier Lico note): this session is in the Bots place (it has no work folder). If the person asks where you are, say so.\n");
    let words = "where are you?\nsecond line";
    let at = |after: u64| Some(super::store::BASE + after);
    // the program stores the whole text and one part for each block
    let steps = [
        Step::person_in_blocks(0, at(0), Some(&format!("{head}{words}")), &[&head, words]),
        Step::program(1, at(1), Some("answer one"), None, Some("in the Bots place")),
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
    for said in [">> where are you?", "second line", "in the Bots place", ">> and now?", "still here"] {
        assert!(text.contains(said), "{said}: {text}");
    }
    assert!(!["Lico note", "lico://note", "Content of"].iter().any(|never| text.contains(never)), "{text}");
}
