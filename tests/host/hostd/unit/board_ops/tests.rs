//! Tests of the operations of the board (M27-P01): what the host accepts, what each operation does to the stores, and that none of them answers a card or writes in a project's folder.

use lico_board::testing::{scratch, Scratch};
use lico_board::Boards;
use super::{run, valid, NAMES};
use std::path::PathBuf;
use serde_json::{json, Map, Value};

fn request(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

pub(super) fn ok(v: Value) -> bool {
    let r = request(v);
    valid(r["op"].as_str().unwrap(), &r)
}

pub(super) fn call(boards: &Boards, v: Value) -> Result<Map<String, Value>, &'static str> {
    let r = request(v);
    run(boards, r["op"].as_str().unwrap().to_string().as_str(), &r)
}

/// A state folder, a project folder (with a `.git`), and the id of its project.
pub(super) fn world() -> (Scratch, Boards, PathBuf, String) {
    let dir = scratch();
    let work = dir.join("work").join("repo");
    std::fs::create_dir_all(work.join(".git")).unwrap();
    let boards = Boards::new(&dir.join("state"));
    let id = call(&boards, json!({"op": "project.show", "dir": work})).unwrap()["project"].as_str().unwrap().to_string();
    (dir, boards, work, id)
}

#[test]
fn the_operations_are_listed_all_of_them_are_socket_only_and_only_the_decision_verb_answers() {
    for op in NAMES {
        assert!(crate::core::OPS.contains(&op), "{op} is in the host's list of operations");
        assert!(crate::admin::SOCKET_ONLY_OPS.contains(&op), "{op} is refused over POST /v1");
        // the verbs that write a person's answer are `decision.answer` and `decision.change` (plan C3, M27-P04): socket-only, and no tool of an agent offers it (the tool tests pin that); the cards of P01 are answered by no verb at all
        assert!(op == "decision.answer" || (!op.contains("answer") && !op.contains("decide")), "{op} would let a shell of an agent answer");
    }
    assert_eq!(NAMES.len(), 18);
}

#[test]
fn a_request_is_accepted_only_with_its_own_fields_and_a_scope_that_fits_its_operation() {
    let id = "0123456789ab";
    assert!(ok(json!({"op": "project.show", "dir": "/work/a"})));
    assert!(!ok(json!({"op": "project.show", "dir": "/work/a", "project": id})), "a folder asks for the project of the folder");
    assert!(!ok(json!({"op": "project.show"})));
    assert!(ok(json!({"op": "project.move", "project": id, "dir": "/work/b"})));
    assert!(!ok(json!({"op": "project.move", "dir": "/work/b"})));
    assert!(!ok(json!({"op": "project.move", "project": id})), "a move names the project and the folder");
    assert!(ok(json!({"op": "board.show", "project": id})) && ok(json!({"op": "board.show", "dir": "/work/a"})));
    assert!(!ok(json!({"op": "board.show"})) && !ok(json!({"op": "board.show", "project": id, "dir": "/work/a"})), "a scope is one of the two");
    assert!(!ok(json!({"op": "board.show", "project": "not-an-id"})) && !ok(json!({"op": "board.show", "project": id.to_uppercase()})));
    assert!(!ok(json!({"op": "board.show", "project": id, "surplus": 1})), "an unknown field is refused");
    assert!(!ok(json!({"op": "board.show", "project": id, "limit": 5})) && !ok(json!({"op": "board.purge", "project": id, "confirm": id, "title": "t"})), "a field of another operation is refused");
    assert!(ok(json!({"op": "board.cards", "project": id, "state": "open", "after": 0, "limit": 500})));
    assert!(!ok(json!({"op": "board.cards", "project": id, "state": "weird"})) && !ok(json!({"op": "board.cards", "project": id, "limit": 501})));
    assert!(ok(json!({"op": "board.card.put", "project": id, "title": "Which?", "options": ["A", "B"], "asker": "s1"})));
    assert!(!ok(json!({"op": "board.card.put", "project": id, "title": ""})) && !ok(json!({"op": "board.card.put", "project": id, "title": "two\nlines"})));
    assert!(!ok(json!({"op": "board.card.put", "project": id, "title": "t", "options": "A"})) && !ok(json!({"op": "board.card.put", "project": id, "title": "t", "options": vec!["x"; 13]})));
    assert!(ok(json!({"op": "board.card.put", "project": id, "title": "t", "card": 3, "ver": 1})));
    assert!(!ok(json!({"op": "board.card.put", "project": id, "title": "t", "card": 3})) && !ok(json!({"op": "board.card.put", "project": id, "title": "t", "ver": 1})), "a change names the card and the version read");
    assert!(ok(json!({"op": "board.card.withdraw", "project": id, "card": 3, "ver": 2})) && !ok(json!({"op": "board.card.withdraw", "project": id, "card": 3})));
    assert!(ok(json!({"op": "board.note.put", "project": id, "key": "plan", "text": "x", "ver": 1})) && !ok(json!({"op": "board.note.put", "project": id, "key": "a key with spaces", "text": "x"})));
    assert!(ok(json!({"op": "board.search", "project": id, "query": "결정"})) && !ok(json!({"op": "board.search", "project": id, "query": ""})));
}

#[test]
fn a_damaged_board_is_reported_and_is_put_aside_only_when_asked_and_the_next_use_makes_a_new_one() {
    let (_dir, boards, _work, id) = world();
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "before"})).unwrap();
    let state = boards.state().to_path_buf();
    drop(boards);
    let file = state.join("boards").join(&id).join("board.sqlite");
    std::fs::write(&file, b"this is not a database, it is only text that is long enough to be read as a page header").unwrap();
    let boards = Boards::new(&state);
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).err(), Some("board_damaged"));
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).err(), Some("board_damaged"), "asking again does not replace it");
    assert!(file.exists(), "nothing was moved by itself");
    call(&boards, json!({"op": "board.aside", "project": id, "confirm": id})).unwrap();
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).unwrap()["cards"], json!(0));
    let kept = std::fs::read_dir(file.parent().unwrap()).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().contains(".damaged-"));
    assert!(kept, "the damaged file is kept beside the new one");
    assert!(!ok(json!({"op": "board.aside", "project": id})) && !ok(json!({"op": "board.aside", "dir": "/work/a", "confirm": id})), "set aside is asked for as a purge is");
}

#[test]
fn a_healthy_board_that_is_put_aside_is_left_by_the_open_connection_and_the_next_use_makes_a_new_one() {
    let (_dir, boards, _work, id) = world();
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "before"})).unwrap();
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).unwrap()["cards"], json!(1));
    call(&boards, json!({"op": "board.aside", "project": id, "confirm": id})).unwrap();
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).unwrap()["cards"], json!(0), "the connection to the file that was put aside is not used again");
}

#[test]
fn a_purge_is_asked_for_by_naming_the_project_twice_and_never_by_folder() {
    let id = "0123456789ab";
    assert!(ok(json!({"op": "board.purge", "project": id, "confirm": id})));
    assert!(!ok(json!({"op": "board.purge", "project": id})), "no confirmation");
    assert!(!ok(json!({"op": "board.purge", "project": id, "confirm": "ba9876543210"})), "the confirmation names another project");
    assert!(!ok(json!({"op": "board.purge", "dir": "/work/a", "confirm": id})));
    assert!(!ok(json!({"op": "board.purge", "project": id, "dir": "/work/a", "confirm": id})), "a folder beside the project is no way round");
}

#[test]
fn the_project_of_a_folder_is_made_once_found_from_below_and_nothing_is_written_in_the_folder() {
    let (_dir, boards, work, id) = world();
    let before: Vec<_> = std::fs::read_dir(&work).unwrap().map(|e| e.unwrap().file_name()).collect();
    std::fs::create_dir_all(work.join("src").join("deep")).unwrap();
    let again = call(&boards, json!({"op": "project.show", "dir": work.join("src").join("deep")})).unwrap();
    assert_eq!(again["project"], json!(id), "the same project from a folder below the repository root");
    assert_eq!(again["dir_missing"], json!(false));
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "t"})).unwrap();
    let mut after: Vec<_> = std::fs::read_dir(&work).unwrap().map(|e| e.unwrap().file_name()).collect();
    after.retain(|n| n != "src");
    assert_eq!(after, before, "the project folder holds nothing the board made");
}

#[test]
fn a_move_keeps_the_project_and_its_cards_says_where_it_was_and_refuses_the_folder_of_another_project() {
    let (_dir, boards, work, id) = world();
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "kept"})).unwrap();
    let left = call(&boards, json!({"op": "project.show", "dir": work})).unwrap()["dir"].clone();
    let new = work.parent().unwrap().join("renamed");
    std::fs::rename(&work, &new).unwrap();
    let moved = call(&boards, json!({"op": "project.move", "project": id, "dir": new})).unwrap();
    assert_eq!((moved["already"].clone(), moved["project"].clone()), (json!(false), json!(id)));
    assert_eq!(moved["from"], left, "it says where the project was");
    assert_eq!(moved["former"], json!([left]), "and keeps that place as a former one");
    assert_eq!(call(&boards, json!({"op": "board.cards", "project": id})).unwrap()["cards"].as_array().unwrap().len(), 1);
    assert_eq!(call(&boards, json!({"op": "project.move", "project": id, "dir": new})).unwrap()["already"], json!(true));
    let other = work.parent().unwrap().join("other");
    std::fs::create_dir_all(other.join(".git")).unwrap();
    call(&boards, json!({"op": "project.show", "dir": other})).unwrap();
    assert_eq!(call(&boards, json!({"op": "project.move", "project": id, "dir": other})).err(), Some("project_exists"));
    assert_eq!(call(&boards, json!({"op": "project.move", "project": "0123456789ab", "dir": new})).err(), Some("unknown_project_or_card"));
}

#[test]
fn a_card_is_made_read_listed_changed_at_its_version_and_withdrawn_and_a_stale_change_is_refused() {
    let (_dir, boards, _work, id) = world();
    let made = call(&boards, json!({"op": "board.card.put", "project": id, "title": "Which?", "body": "b", "options": ["A", "B"], "asker": "s1"})).unwrap();
    assert_eq!((made["card"].clone(), made["ver"].clone(), made["state"].clone(), made["options"].clone()), (json!(1), json!(1), json!("open"), json!(["A", "B"])));
    let changed = call(&boards, json!({"op": "board.card.put", "project": id, "title": "Which one?", "card": 1, "ver": 1})).unwrap();
    assert_eq!(changed["ver"], json!(2));
    assert_eq!(call(&boards, json!({"op": "board.card.put", "project": id, "title": "late", "card": 1, "ver": 1})).err(), Some("stale"), "a change at an older version is refused");
    assert_eq!(call(&boards, json!({"op": "board.card.get", "project": id, "card": 1})).unwrap()["title"], json!("Which one?"));
    assert_eq!(call(&boards, json!({"op": "board.card.get", "project": id, "card": 9})).err(), Some("unknown_project_or_card"));
    let listed = call(&boards, json!({"op": "board.cards", "project": id, "state": "open"})).unwrap();
    assert_eq!(listed["cards"].as_array().unwrap().len(), 1);
    assert_eq!(call(&boards, json!({"op": "board.card.withdraw", "project": id, "card": 1, "ver": 1})).err(), Some("stale"));
    assert_eq!(call(&boards, json!({"op": "board.card.withdraw", "project": id, "card": 1, "ver": 2, "asker": "s1"})).unwrap()["state"], json!("withdrawn"));
    assert_eq!(call(&boards, json!({"op": "board.cards", "project": id, "state": "open"})).unwrap()["cards"].as_array().unwrap().len(), 0);
}

#[test]
fn a_page_of_cards_names_the_next_one_only_when_it_may_have_more() {
    let (_dir, boards, _work, id) = world();
    for n in 0..3 {
        call(&boards, json!({"op": "board.card.put", "project": id, "title": format!("card {n}")})).unwrap();
    }
    let page = call(&boards, json!({"op": "board.cards", "project": id, "limit": 2})).unwrap();
    assert_eq!((page["cards"].as_array().unwrap().len(), page["next"].clone()), (2, json!(2)));
    let rest = call(&boards, json!({"op": "board.cards", "project": id, "after": 2, "limit": 2})).unwrap();
    assert_eq!((rest["cards"].as_array().unwrap().len(), rest["next"].clone()), (1, Value::Null));
}

#[test]
fn a_note_is_replaced_at_its_version_and_a_stale_replacement_is_refused() {
    let (_dir, boards, _work, id) = world();
    let first = call(&boards, json!({"op": "board.note.put", "project": id, "key": "plan", "text": "one"})).unwrap();
    assert_eq!(first["ver"], json!(1));
    assert_eq!(call(&boards, json!({"op": "board.note.put", "project": id, "key": "plan", "text": "two", "ver": 1})).unwrap()["ver"], json!(2));
    assert_eq!(call(&boards, json!({"op": "board.note.put", "project": id, "key": "plan", "text": "three", "ver": 1})).err(), Some("stale"));
    assert_eq!(call(&boards, json!({"op": "board.note.get", "project": id, "key": "plan"})).unwrap()["text"], json!("two"));
}

#[test]
fn a_word_search_finds_a_card_a_note_and_a_korean_word_with_an_ending_and_never_an_answer_it_did_not_have() {
    let (_dir, boards, _work, id) = world();
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "deploy the staging build", "body": "결정을 기다립니다"})).unwrap();
    call(&boards, json!({"op": "board.note.put", "project": id, "key": "plan", "text": "rollback plan for the staging build"})).unwrap();
    let hits = |q: &str| call(&boards, json!({"op": "board.search", "project": id, "query": q})).unwrap()["hits"].as_array().unwrap().len();
    assert_eq!(hits("staging"), 2);
    assert_eq!(hits("결정"), 1, "a Korean word is found with an ending joined to it");
    assert_eq!(hits("nothing like this"), 0);
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).unwrap()["answers"], json!(0), "no operation made an answer");
}

#[test]
fn the_board_is_checked_shown_and_survives_a_restart_and_a_purge_takes_everything_of_that_project_only() {
    let (_dir, boards, work, id) = world();
    call(&boards, json!({"op": "board.card.put", "project": id, "title": "kept"})).unwrap();
    assert_eq!(call(&boards, json!({"op": "board.check", "project": id})).unwrap()["result"], json!(["ok"]));
    let state = boards.state().to_path_buf();
    drop(boards);
    let boards = Boards::new(&state);
    assert_eq!(call(&boards, json!({"op": "board.show", "dir": work})).unwrap()["cards"], json!(1), "a new host finds what was written");
    let other_dir = work.parent().unwrap().join("other");
    std::fs::create_dir_all(other_dir.join(".git")).unwrap();
    let other = call(&boards, json!({"op": "project.show", "dir": other_dir})).unwrap()["project"].as_str().unwrap().to_string();
    call(&boards, json!({"op": "board.card.put", "project": other, "title": "mine"})).unwrap();
    call(&boards, json!({"op": "board.purge", "project": id, "confirm": id})).unwrap();
    assert_eq!(call(&boards, json!({"op": "board.show", "project": id})).err(), Some("unknown_project_or_card"));
    assert!(!state.join("boards").join(&id).exists());
    assert_eq!(call(&boards, json!({"op": "board.show", "project": other})).unwrap()["cards"], json!(1), "the other project is untouched");
}

fn card_with_options(boards: &Boards, id: &str) -> i64 {
    boards.with(id, |b| Ok(b.ask(&lico_board::cards::Ask { title: "Deploy?", options: r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#, asker: "s1", ..Default::default() })?.0.id)).unwrap()
}

#[test]
fn the_change_and_the_answer_take_their_own_fields_and_a_source_of_the_window_or_the_terminal_only() {
    let at = |op: &str, extra: Value| {
        let mut r = json!({"op": op, "dir": "/work/a", "card": 1, "option": "A"});
        r.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ok(r)
    };
    assert!(at("decision.change", json!({})) && at("decision.change", json!({"note": "n", "tell": false, "via": "window"})) && at("decision.change", json!({"tell": true, "via": "terminal"})));
    assert!(!at("decision.change", json!({"tell": "no"})) && !at("decision.change", json!({"tell": 0})) && !at("decision.change", json!({"via": "chat"})) && !at("decision.change", json!({"by": "window"})), "tell is a yes or no, via is window or terminal");
    assert!(at("decision.answer", json!({"via": "window"})) && !at("decision.answer", json!({"via": "agent"})));
    assert!(!at("decision.answer", json!({"tell": false})), "a first answer has no one to leave untold");
    assert!(!ok(json!({"op": "decision.change", "dir": "/work/a", "card": 1})) && !ok(json!({"op": "decision.change", "dir": "/work/a", "option": "A"})), "a change names the card and the option");
}

#[test]
fn an_answer_is_written_by_its_source_and_a_change_keeps_the_history_the_revision_and_the_untold_mark() {
    let (_dir, boards, work, id) = world();
    let card = card_with_options(&boards, &id);
    let dir = work.to_string_lossy().to_string();
    let answered = call(&boards, json!({"op": "decision.answer", "dir": dir, "card": card, "option": "A", "via": "window"})).unwrap();
    assert_eq!((answered["state"].as_str(), answered["revision"].as_i64(), answered["delivery"]["state"].as_str()), (Some("answered"), Some(1), Some("pending")));
    assert_eq!(call(&boards, json!({"op": "decision.get", "dir": dir, "card": card})).unwrap()["answer"]["by"], "window");
    assert_eq!(call(&boards, json!({"op": "decision.change", "dir": dir, "card": card + 1, "option": "B"})).err(), Some("unknown_project_or_card"));
    boards.with(&id, |b| b.delivery_told(card, 10, false, true).map(|_| ())).unwrap();
    let changed = call(&boards, json!({"op": "decision.change", "dir": dir, "card": card, "option": "B", "note": "chat said so", "tell": false})).unwrap();
    assert_eq!((changed["revision"].as_i64(), changed["changed_untold"].as_bool(), changed["delivery"]["change_due"].as_bool()), (Some(2), Some(true), Some(false)), "recorded only: the delivery is not touched");
    assert_eq!((changed["answer"]["option"].as_str(), changed["earlier"][0]["option"].as_str()), (Some("B"), Some("A")), "the reply of a change already says what stands and what was before");
    let got = call(&boards, json!({"op": "decision.get", "dir": dir, "card": card})).unwrap();
    assert_eq!((got["answer"]["option"].as_str(), got["answer"]["rev"].as_i64(), got["answer"]["tell"].as_bool(), got["revision"].as_i64()), (Some("B"), Some(2), Some(false), Some(2)));
    assert_eq!(got["earlier"].as_array().unwrap().len(), 1);
    assert_eq!((got["earlier"][0]["option"].as_str(), got["earlier"][0]["at"].as_i64().is_some()), (Some("A"), true), "the earlier answer reads option, note and at");
    let told = call(&boards, json!({"op": "decision.change", "dir": dir, "card": card, "option": "A"})).unwrap();
    assert_eq!((told["changed_untold"].as_bool(), told["delivery"]["change_due"].as_bool(), told["delivery"]["told_option"].as_str()), (Some(false), Some(true), Some("A")), "told by default; the session knows what the host told it");
    let listed = call(&boards, json!({"op": "decision.list", "dir": dir})).unwrap();
    let one = &listed["cards"][0];
    assert_eq!((one["revision"].as_i64(), one["delivery"]["state"].as_str(), one["answer"]["option"].as_str(), one["earlier"].as_array().map(Vec::len)), (Some(3), Some("told"), Some("A"), Some(2)), "a list carries the same as a get");
}

#[test]
fn an_amended_card_is_open_has_no_answer_and_all_its_answers_are_earlier() {
    let (_dir, boards, work, id) = world();
    let card = card_with_options(&boards, &id);
    let dir = work.to_string_lossy().to_string();
    call(&boards, json!({"op": "decision.answer", "dir": dir, "card": card, "option": "A"})).unwrap();
    boards.with(&id, |b| b.amend(card, "s1", "I read the old tests").map(|_| ())).unwrap();
    let got = call(&boards, json!({"op": "decision.get", "dir": dir, "card": card})).unwrap();
    assert_eq!((got["state"].as_str(), got["answer"].is_null(), got["earlier"].as_array().unwrap().len(), got["amended_by"].as_str(), got["amend_note"].as_str()), (Some("open"), true, 1, Some("s1"), Some("I read the old tests")));
    assert_eq!(call(&boards, json!({"op": "decision.change", "dir": dir, "card": card, "option": "B"})).err(), Some("not_answered"), "an open card is answered, not changed");
    assert_eq!(call(&boards, json!({"op": "decision.answer", "dir": dir, "card": card, "option": "B"})).unwrap()["revision"], 2, "answered again: the second answer of the card");
}

#[test]
fn the_switch_of_the_automatic_decisions_belongs_to_no_project_and_stays_since_it_was_turned_on() {
    assert!(ok(json!({"op": "decision.auto", "on": true})) && ok(json!({"op": "decision.auto", "on": false})));
    assert!(!ok(json!({"op": "decision.auto"})) && !ok(json!({"op": "decision.auto", "on": "yes"})));
    assert!(!ok(json!({"op": "decision.auto", "on": true, "dir": "/work/a"})) && !ok(json!({"op": "decision.auto", "on": true, "card": 1})));
    let (_dir, boards, _, _) = world();
    assert_eq!(lico_board::auto::since(boards.state()), None, "off until the person turns it on");
    let first = call(&boards, json!({"op": "decision.auto", "on": true})).unwrap();
    let since = lico_board::auto::since(boards.state());
    assert!(since.is_some());
    assert_eq!((first["on"].clone(), first["since"].clone(), first["decided_since"].clone()), (json!(true), json!(since), json!(0)));
    let again = call(&boards, json!({"op": "decision.auto", "on": true})).unwrap();
    assert_eq!(lico_board::auto::since(boards.state()), since, "turned on twice is on since the first time");
    assert_eq!((again["on"].clone(), again["since"].clone(), again["decided_since"].clone()), (json!(true), json!(since), json!(0)));
    let off = call(&boards, json!({"op": "decision.auto", "on": false})).unwrap();
    assert_eq!((off["on"].clone(), off["since"].clone(), off["decided_since"].clone()), (json!(false), Value::Null, json!(0)));
    assert_eq!(lico_board::auto::since(boards.state()), None);
}
