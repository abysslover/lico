//! Tests of the tool `decision` (M27-P02): what each action does to the board, who may do it, and what the agent reads back. The board is a real one in a temporary folder.

use super::{run, LIST_LIMIT};
use crate::testing::scratch;
use crate::Board;
use serde_json::{json, Map, Value};

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn args(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn call(b: &mut Board, who: &str, v: Value) -> Result<Value, String> {
    run(b, who, &args(v)).map(|text| serde_json::from_str(&text).unwrap())
}

const OPTIONS: &str = r#"[{"id":"A","text":"yes, deploy now","pro":"fast","con":"not reviewed"},{"id":"B","text":"no","pro":"reviewed","con":"another day"}]"#;

fn ask(b: &mut Board, who: &str, title: &str) -> i64 {
    call(b, who, json!({"action": "ask", "title": title, "options": OPTIONS, "recommend": "A"})).unwrap()["card"].as_i64().unwrap()
}

#[test]
fn an_ask_makes_an_open_card_that_says_the_answer_will_be_told_and_a_retry_is_the_same_card() {
    let mut b = board();
    let first = call(&mut b, "s1", json!({"action": "ask", "title": "Deploy the staging build?", "body": "tests pass", "options": OPTIONS, "recommend": "A. tests pass", "if_undecided": "B", "not_approved": "pushing to main", "request_id": "r1"})).unwrap();
    assert_eq!((first["state"].as_str(), first["new"].as_bool()), (Some("open"), Some(true)));
    assert!(first["note"].as_str().unwrap().contains("do not poll"));
    let card = b.card_get(first["card"].as_i64().unwrap()).unwrap();
    assert_eq!((card.asker.as_str(), card.recommendation.as_str(), card.if_undecided.as_str(), card.not_approved.as_str(), card.req.as_str()), ("s1", "A. tests pass", "B", "pushing to main", "r1"));
    let again = call(&mut b, "s1", json!({"action": "ask", "title": "Deploy the staging build?", "options": OPTIONS, "recommend": "A", "request_id": "r1"})).unwrap();
    assert_eq!((again["card"].clone(), again["new"].as_bool()), (first["card"].clone(), Some(false)), "the same request_id is the same card");
    assert_eq!(b.counts().unwrap().cards, 1);
}

#[test]
fn the_asker_is_the_caller_whatever_the_arguments_say() {
    let mut b = board();
    let id = call(&mut b, "s1", json!({"action": "ask", "title": "t", "options": OPTIONS, "recommend": "A", "asker": "s2", "session": "s2"})).unwrap()["card"].as_i64().unwrap();
    assert_eq!(b.card_get(id).unwrap().asker, "s1", "there is no argument that names who asks");
}

#[test]
fn a_question_with_options_says_what_speaks_for_each_and_which_one_the_asker_would_take() {
    let mut b = board();
    let mut ask = |options: &str, recommend: &str| call(&mut b, "s1", json!({"action": "ask", "title": "t", "options": options, "recommend": recommend}));
    for bad in ["", "I would wait", "AB. both", "C"] {
        let said = ask(OPTIONS, bad).unwrap_err();
        assert!(said.starts_with("recommend: ") && said.contains("(A, B)"), "{bad:?}: {said}");
    }
    for good in ["A", "b: it can wait", "A\u{c548}\u{c774} \u{b0ab}\u{c2b5}\u{b2c8}\u{b2e4}"] {
        assert!(ask(OPTIONS, good).is_ok(), "{good}");
    }
}

/// The owner's words of 2026-12-28: a card whose form is not filled in is not sent. Do not loosen this without the owner's yes.
#[test]
fn a_card_whose_form_is_not_filled_in_is_refused_with_what_is_missing_and_never_reaches_the_person() {
    let mut b = board();
    let id = ask(&mut b, "s1", "a whole one");
    let cases = [
        (r#"[{"id":"A","text":"yes","pro":"fast"},{"id":"B","text":"no","pro":"safe","con":"slow"}]"#, "A has no `con`"),
        (r#"[{"id":"A","text":"yes","con":"risky"},{"id":"B","text":"no","pro":"safe","con":"slow"}]"#, "A has no `pro`"),
        (r#"[{"id":"A","text":"yes"},{"id":"B","text":"no","pro":" ","con":"-"}]"#, "A has no `pro`, A has no `con`, B has no `pro`, B has no `con`"),
        ("[]", "give the options"),
        ("", "give the options"),
    ];
    for (options, missing) in cases {
        for how in [json!({"action": "ask"}), json!({"action": "replace", "card": id.to_string()})] {
            let mut card = how.clone();
            (card["title"], card["options"], card["recommend"]) = (json!("t"), json!(options), json!("A"));
            let said = call(&mut b, "s1", card).unwrap_err();
            assert!(said.starts_with("options: the card was not sent") && said.contains(missing), "{options}: {said}");
        }
    }
    assert_eq!((b.counts().unwrap().cards, b.card_get(id).unwrap().state.as_str()), (1, "open"), "nothing was made, and the card that was to be replaced stands");
}

#[test]
fn a_bad_card_is_refused_in_words_the_agent_can_act_on_and_nothing_is_made() {
    let mut b = board();
    for bad in [json!({"action": "ask", "options": OPTIONS, "recommend": "A"}), json!({"action": "ask", "title": "t", "options": "not json"}), json!({"action": "ask", "title": "two\nlines", "options": OPTIONS, "recommend": "A"})] {
        let said = call(&mut b, "s1", bad.clone()).unwrap_err();
        assert!(said.contains("not valid") && said.contains("options"), "{bad}: {said}");
    }
    assert_eq!(call(&mut b, "s1", json!({"action": "ask", "title": 5})).unwrap_err(), "title must be text");
    assert_eq!(call(&mut b, "s1", json!({"action": "ask", "title": "t", "options": [1]})).unwrap_err(), "options must be text", "the options are JSON written as text, like every argument");
    assert_eq!(call(&mut b, "s1", json!({"action": "nope"})).unwrap_err(), "action: ask, list, get, ack, withdraw, replace or amend");
    assert_eq!(call(&mut b, "s1", json!({})).unwrap_err(), "action: ask, list, get, ack, withdraw, replace or amend");
    assert_eq!(b.counts().unwrap().cards, 0);
}

#[test]
fn a_card_number_is_a_whole_number_of_one_or_more() {
    let mut b = board();
    for card in [json!("x"), json!("0"), json!("-1"), json!(""), json!("1.5")] {
        for action in ["get", "ack", "withdraw", "replace", "amend"] {
            assert_eq!(call(&mut b, "s1", json!({"action": action, "card": card, "title": "t"})).unwrap_err(), "card: the number of the card", "{action} {card}");
        }
    }
    assert_eq!(call(&mut b, "s1", json!({"action": "get"})).unwrap_err(), "card: the number of the card");
    assert_eq!(call(&mut b, "s1", json!({"action": "get", "card": "99"})).unwrap_err(), "no such card in this project");
    assert_eq!(call(&mut b, "s1", json!({"action": "get", "card": " 1 "})).unwrap_err(), "no such card in this project", "a number with spaces is read");
}

#[test]
fn only_the_asker_acks_withdraws_or_replaces_and_the_other_hears_that_the_card_is_not_theirs() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    let card = id.to_string();
    for action in ["ack", "withdraw", "replace", "amend"] {
        let said = call(&mut b, "s2", json!({"action": action, "card": card, "title": "x", "note": "x"})).unwrap_err();
        assert!(said.contains("not yours"), "{action}: {said}");
    }
    assert_eq!(b.card_get(id).unwrap().state, "open", "nothing changed");
    assert_eq!(call(&mut b, "s1", json!({"action": "withdraw", "card": card})).unwrap()["state"], "withdrawn");
    assert!(call(&mut b, "s1", json!({"action": "withdraw", "card": card})).unwrap_err().contains("not open"));
}

#[test]
fn a_replace_gives_the_new_number_and_the_old_one_is_withdrawn() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    let got = call(&mut b, "s1", json!({"action": "replace", "card": id.to_string(), "title": "Deploy the staging build?", "options": OPTIONS, "recommend": "A"})).unwrap();
    assert_eq!((got["replaces"].as_i64(), got["state"].as_str()), (Some(id), Some("open")));
    assert_eq!(b.card_get(id).unwrap().state, "withdrawn");
    assert_eq!(b.card_get(got["card"].as_i64().unwrap()).unwrap().replaces, id);
}

#[test]
fn an_ack_before_the_answer_is_refused_and_after_it_moves_the_delivery_and_done_closes_the_card() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    let card = id.to_string();
    assert!(call(&mut b, "s1", json!({"action": "ack", "card": card})).unwrap_err().contains("no answer yet"));
    b.answer(id, "A", "after the tests", "terminal").unwrap();
    assert_eq!(call(&mut b, "s1", json!({"action": "ack", "card": card})).unwrap()["delivery"], "seen", "seen is the default");
    assert_eq!(call(&mut b, "s1", json!({"action": "ack", "card": card, "kind": "started"})).unwrap()["delivery"], "started");
    assert_eq!(call(&mut b, "s1", json!({"action": "ack", "card": card, "kind": "done"})).unwrap()["delivery"], "done");
    assert_eq!(b.card_get(id).unwrap().state, "done");
    assert_eq!(call(&mut b, "s1", json!({"action": "ack", "card": card, "kind": "finished"})).unwrap_err(), "kind: seen, started or done");
}

#[test]
fn list_shows_my_open_and_answered_cards_with_the_answer_and_never_a_closed_one_and_all_shows_every_open_card() {
    let mut b = board();
    let open = ask(&mut b, "s1", "still open");
    let answered = ask(&mut b, "s1", "answered one");
    let closed = ask(&mut b, "s1", "closed one");
    let theirs = ask(&mut b, "s2", "theirs");
    let theirs_answered = ask(&mut b, "s2", "theirs, answered");
    b.answer(answered, "B", "not now", "window").unwrap();
    b.answer(theirs_answered, "A", "go", "window").unwrap();
    b.withdraw_own(closed, "s1").unwrap();
    let mine = call(&mut b, "s1", json!({"action": "list"})).unwrap();
    let cards = mine["cards"].as_array().unwrap();
    assert_eq!(cards.iter().map(|c| c["card"].as_i64().unwrap()).collect::<Vec<_>>(), [open, answered], "oldest first, none of the closed or of another's");
    assert_eq!(cards[1]["answer"], json!({"option": "B", "note": "not now"}));
    assert_eq!(cards[1]["delivery"], "pending", "a resumed session reads what it waits on");
    assert!(cards[0].get("answer").is_none());
    let all = call(&mut b, "s1", json!({"action": "list", "scope": "all"})).unwrap();
    let ids: Vec<i64> = all["cards"].as_array().unwrap().iter().map(|c| c["card"].as_i64().unwrap()).collect();
    assert_eq!(ids, [open, answered, theirs], "every open card of the project, and my answered one; not another's answered card");
    let other = &all["cards"][2];
    assert!(other.get("mine").is_none() && other.get("answer").is_none() && other.get("delivery").is_none(), "another's card shows no answer: {other}");
}

#[test]
fn list_is_bounded_and_keeps_the_newest() {
    let mut b = board();
    for i in 0..(LIST_LIMIT + 5) {
        call(&mut b, &format!("s{i}"), json!({"action": "ask", "title": format!("card {i}"), "options": OPTIONS, "recommend": "A"})).unwrap();
    }
    let all = call(&mut b, "s0", json!({"action": "list", "scope": "all"})).unwrap();
    let titles: Vec<&str> = all["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len() as i64, LIST_LIMIT);
    assert_eq!(titles.last().copied(), Some(format!("card {}", LIST_LIMIT + 4).as_str()));
}

#[test]
fn get_shows_the_card_to_everyone_of_the_project_and_the_answer_only_to_the_asker() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    b.answer(id, "A", "go", "window").unwrap();
    let card = id.to_string();
    let mine = call(&mut b, "s1", json!({"action": "get", "card": card})).unwrap();
    assert_eq!((mine["title"].as_str(), mine["mine"].as_bool(), mine["answer"].clone(), mine["delivery"].as_str()), (Some("Deploy?"), Some(true), json!({"option": "A", "note": "go"}), Some("pending")));
    assert_eq!(mine["options"][0]["id"], "A");
    let theirs = call(&mut b, "s2", json!({"action": "get", "card": card})).unwrap();
    assert_eq!(theirs["title"], "Deploy?");
    assert!(theirs.get("answer").is_none() && theirs.get("mine").is_none() && theirs.get("delivery").is_none(), "{theirs}");
}

#[test]
fn no_action_answers_a_card() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    for action in ["answer", "decide", "choose", "approve"] {
        assert!(call(&mut b, "s1", json!({"action": action, "card": id.to_string(), "option": "A"})).is_err(), "{action}");
    }
    assert_eq!((b.counts().unwrap().answers, b.card_get(id).unwrap().state), (0, "open".to_string()));
}

#[test]
fn an_amend_takes_my_answered_card_back_for_a_correction_and_is_not_an_answer() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    let card = id.to_string();
    assert!(call(&mut b, "s1", json!({"action": "amend", "card": card, "note": "x"})).unwrap_err().contains("no answer yet"), "an open card has nothing to amend");
    b.answer(id, "A", "go", "window").unwrap();
    for bad in [json!({"action": "amend", "card": card}), json!({"action": "amend", "card": card, "note": "  "}), json!({"action": "amend", "card": card, "note": "x".repeat(501)})] {
        assert_eq!(call(&mut b, "s1", bad).unwrap_err(), "note: what was wrong, 1 to 500 bytes");
    }
    let got = call(&mut b, "s1", json!({"action": "amend", "card": card, "note": "I read the old tests"})).unwrap();
    assert_eq!((got["card"].as_i64(), got["state"].as_str()), (Some(id), Some("open")));
    let card_now = b.card_get(id).unwrap();
    assert_eq!((card_now.state.as_str(), card_now.amended_by.as_str()), ("open", "s1"));
    let mine = call(&mut b, "s1", json!({"action": "get", "card": card})).unwrap();
    assert!(mine.get("answer").is_none(), "no answer stands: {mine}");
    assert_eq!(mine["amended"], "I read the old tests");
    let listed = call(&mut b, "s1", json!({"action": "list"})).unwrap();
    assert_eq!((listed["cards"][0]["state"].as_str(), listed["cards"][0].get("answer").is_none()), (Some("open"), true), "an amended card is an open card in the list");
    assert!(call(&mut b, "s1", json!({"action": "ack", "card": card})).unwrap_err().contains("no answer yet"), "and nothing to acknowledge");
}

#[test]
fn a_closed_card_is_not_amended_in_words_the_agent_can_act_on() {
    let mut b = board();
    let id = ask(&mut b, "s1", "Deploy?");
    b.answer(id, "A", "", "window").unwrap();
    call(&mut b, "s1", json!({"action": "ack", "card": id.to_string(), "kind": "done"})).unwrap();
    assert_eq!(call(&mut b, "s1", json!({"action": "amend", "card": id.to_string(), "note": "x"})).unwrap_err(), "only an answered card can be amended, not a closed one");
}
