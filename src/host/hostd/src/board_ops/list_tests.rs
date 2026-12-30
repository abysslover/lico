//! Tests of the list by tabs (M27-P04c, `decision.list` with a `tab`): what the host accepts, what a page says, that the counts and the tabs are the host's, and the wait for a change that the Dashboard holds instead
//! of asking again and again. The list of before (no `tab`) is pinned by `tests.rs` and stays as it was.

use super::tests::{call, ok, world};
use lico_board::Boards;
use serde_json::{json, Value};
use std::sync::Arc;

const OPTIONS: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#;

fn ask(boards: &Boards, id: &str, title: &str) -> i64 {
    boards.with(id, |b| b.ask(&lico_board::cards::Ask { title, body: "a body that a row does not carry", options: OPTIONS, asker: "s1", ..Default::default() }).map(|c| c.0.id)).unwrap()
}

#[test]
fn the_list_by_tabs_takes_a_tab_and_its_own_fields_and_nothing_else() {
    let id = "0123456789ab";
    for tab in ["unanswered", "recorded", "decided", "all"] {
        assert!(ok(json!({"op": "decision.list", "project": id, "tab": tab, "limit": 50})), "{tab}");
    }
    assert!(ok(json!({"op": "decision.list", "project": id, "tab": "all", "cursor": "1700.42", "after_rev": 12, "hold_ms": 25000})));
    assert!(ok(json!({"op": "decision.list", "project": id, "state": "open", "limit": 5})), "the list of before is the same");
    assert!(ok(json!({"op": "decision.list", "dir": "/work/a"})));
    for bad in [
        json!({"tab": "open"}),
        json!({"tab": "all", "cursor": "1700"}),
        json!({"tab": "all", "cursor": "-1.2"}),
        json!({"tab": "all", "after_rev": -1}),
        json!({"tab": "all", "after_rev": 1, "hold_ms": 25001}),
        json!({"tab": "all", "hold_ms": 100}),
        json!({"tab": "all", "state": "open"}),
        json!({"cursor": "1700.42"}),
        json!({"after_rev": 3}),
        json!({"hold_ms": 100}),
    ] {
        let mut request = json!({"op": "decision.list", "project": id});
        request.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(!ok(request.clone()), "{request}");
    }
}

#[test]
fn a_page_holds_slim_rows_the_counts_of_all_four_tabs_the_cursor_and_the_revision() {
    let (_dir, boards, work, id) = world();
    let dir = work.to_string_lossy().to_string();
    let first = ask(&boards, &id, "first");
    let second = ask(&boards, &id, "second");
    std::thread::sleep(std::time::Duration::from_millis(5)); // the answer is the newer change of the two cards
    call(&boards, json!({"op": "decision.answer", "dir": dir, "card": first, "option": "A", "via": "window"})).unwrap();
    let all = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all", "limit": 1})).unwrap();
    assert_eq!(all["counts"], json!({"unanswered": 1, "recorded": 1, "decided": 0, "automatic": 0, "all": 2}), "a card that was answered and not yet told is Recorded");
    assert_eq!(all["rows"].as_array().unwrap().len(), 1);
    let row = &all["rows"][0];
    assert_eq!(row["card"].as_i64(), Some(first));
    assert_eq!(row.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>(), ["answer", "asker", "by", "card", "created_at", "delivery", "state", "tab", "title", "updated_at"].iter().map(|s| s.to_string()).collect(), "no body and no options in a row: the page of a card asks decision.get");
    assert_eq!(row["answer"], "yes", "the words of the option the person chose");
    assert!(all["next"].is_string() && all["rev"].as_u64().unwrap() > 0 && all["project"] == json!(id));
    let next = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all", "limit": 1, "cursor": all["next"]})).unwrap();
    assert_eq!((next["rows"][0]["card"].as_i64(), next["next"].clone()), (Some(second), Value::Null), "the answered card is the newest change, so it is the first page; the second page is the other card and has no next");
    let recorded = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "recorded"})).unwrap();
    assert_eq!((recorded["rows"][0]["card"].as_i64(), recorded["rows"][0]["tab"].as_str(), recorded["rows"][0]["delivery"].as_str()), (Some(first), Some("recorded"), Some("pending")));
    boards.with(&id, |b| b.delivery_told(first, 9, false, false).map(|_| ())).unwrap();
    let after = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "decided"})).unwrap();
    assert_eq!((after["counts"]["recorded"].as_i64(), after["counts"]["decided"].as_i64(), after["rows"][0]["card"].as_i64()), (Some(0), Some(1), Some(first)), "the telling moves the card to Decided");
    assert_eq!(call(&boards, json!({"op": "decision.get", "dir": dir, "card": first})).unwrap()["body"], "a body that a row does not carry", "the body comes with decision.get");
}

#[test]
fn a_list_that_names_the_revision_it_saw_is_answered_at_once_when_the_board_has_moved_on() {
    let (_dir, boards, work, id) = world();
    let dir = work.to_string_lossy().to_string();
    ask(&boards, &id, "one");
    let seen = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all"})).unwrap()["rev"].as_u64().unwrap();
    ask(&boards, &id, "two");
    let started = std::time::Instant::now();
    let now = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all", "after_rev": seen, "hold_ms": 25000})).unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(now["rev"].as_u64().unwrap() > seen && now["rows"].as_array().unwrap().len() == 2 && now.get("unchanged").is_none());
}

#[test]
fn a_list_that_is_current_waits_for_a_change_and_answers_unchanged_when_none_comes() {
    let (_dir, boards, work, id) = world();
    let boards = Arc::new(boards);
    let dir = work.to_string_lossy().to_string();
    ask(&boards, &id, "one");
    let seen = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all"})).unwrap()["rev"].as_u64().unwrap();
    let started = std::time::Instant::now();
    let quiet = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all", "after_rev": seen, "hold_ms": 200})).unwrap();
    assert_eq!((quiet["unchanged"].as_bool(), quiet["rev"].as_u64(), quiet.get("rows").is_none(), quiet.get("counts").is_none()), (Some(true), Some(seen), true, true), "nothing changed: no rows are read or sent");
    assert!(started.elapsed() >= std::time::Duration::from_millis(190), "{:?}", started.elapsed());
    let writer = {
        let (boards, id) = (boards.clone(), id.clone());
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            ask(&boards, &id, "the card that ends the wait");
        })
    };
    let woken = call(&boards, json!({"op": "decision.list", "dir": dir, "tab": "all", "after_rev": seen, "hold_ms": 20000})).unwrap();
    writer.join().unwrap();
    assert_eq!((woken["rows"].as_array().map(Vec::len), woken["counts"]["all"].as_i64(), woken.get("unchanged").is_none()), (Some(2), Some(2), true), "the change ended the wait and the page carries it");
}
