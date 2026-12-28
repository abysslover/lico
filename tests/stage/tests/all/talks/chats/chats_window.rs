//! Earlier conversations in the window: the card of one that called helpers and of one whose record is gone, and the times in the gutter of one that is opened again.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, seeds, Desk};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::talks::chats::helpers::{conversation, GONE, HELPER, ITS_HELPER, LONG, MAIN};
use crate::talks::chats::times::{at, moment, role, QUIET};
use crate::talks::common::{on_the_clock, own, path, place, text, valid};

const AT: u64 = 1_760_000_000;

/// The home of an account of Claude of the host of a window.
fn claude_home(desk: &Desk, account: &str) -> std::path::PathBuf {
    desk.state().join("accounts").join(account).join("claude")
}

#[test]
fn a_card_has_the_number_of_its_helpers_the_helpers_are_no_cards_and_the_card_of_a_lost_conversation_opens_nothing() {
    const LOST: [&str; 2] = ["019a2222-3333-7000-8000-00000000f002", "019a2222-3333-7000-8000-00000000f003"];
    let desk = Desk::new();
    let project = place(&desk.folder, "proj-sub");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let claude = account(&mut conn, "claude", "ClaudeWork");
    let codex = desk.folder.join("home/.codex");
    conversation(&codex, MAIN, &project, "the main question", AT + 10, None, &[]);
    conversation(&codex, HELPER, &project, "a helper's task", AT + 20, Some(MAIN), &[]);
    conversation(&codex, ITS_HELPER, &project, "a helper of a helper", AT + 30, Some(HELPER), &[]);
    conversation(&codex, LOST[0], &project, "orphan one", AT + 40, Some(GONE), &[]);
    conversation(&codex, LOST[1], &project, "orphan two", AT + 50, Some(GONE), &[]);
    conversation(&codex, LONG, &project, "fix the sidebar width", AT + 5, None, &[70, 40, 120]);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "mode": "auto", "cwd": project, "name": "Here"}));
    let window = desk.open();
    let tabs = |u: &Value| u["tabs"]["items"].as_array().unwrap().len();
    window.until(|u| tabs(u) == 1 && u["sidebar"]["shown"] == true);
    window.click(window.tab_body(text(&made["session"])));
    let side = window.until(|u| u["sidebar"]["cwd"] == path(&project) && !u["sidebar"]["parent"].is_null());
    window.click(centre(&side["sidebar"]["chats_tab_rect"]));
    let listed = window.until(|u| u["sidebar"]["tab"] == "chats" && u["sidebar"]["chats_loading"] == false && u["sidebar"]["chats_total"].as_u64() >= Some(3));
    let cards: BTreeMap<&str, &Value> = listed["sidebar"]["chats_entries"].as_array().unwrap().iter().map(|card| (card["provider_session"].as_str().unwrap_or_default(), card)).collect();
    assert!([MAIN, GONE, LONG].iter().all(|id| cards.contains_key(id)), "{:?}", cards.keys());
    assert!([HELPER, ITS_HELPER, LOST[0], LOST[1]].iter().all(|id| !cards.contains_key(id)) && cards.len() == 4, "the fourth is the session opened here: {:?}", cards.keys());

    let of = |id: &str, key: &str| cards[id][key].clone();
    let sides = |id: &str, key: &str| -> [f64; 4] { serde_json::from_value(of(id, key)).unwrap() };
    assert_eq!((of(MAIN, "count"), of(MAIN, "deleted")), (json!("2"), json!(false)));
    let (count, title, time) = (sides(MAIN, "count_rect"), sides(MAIN, "title_rect"), sides(MAIN, "time_rect"));
    assert!(count[0] < count[2] && count[2] < time[0] && time[0] - count[2] >= 5.0 && title[2] <= count[0], "left of the time with a gap, and the title ends before it: {count:?} {title:?} {time:?}");
    assert_eq!((count[1], count[3]), (time[1], time[3]), "on the line of the time");
    assert_eq!((of(LONG, "count"), sides(LONG, "count_rect")), (json!(""), [0.0; 4]));
    assert!(text(&cards[LONG]["title_shown"]).starts_with("fix the sidebar width"), "{}", cards[LONG]);

    assert_eq!((of(GONE, "count"), of(GONE, "deleted"), of(GONE, "title_shown")), (json!("2"), json!(true), json!("codex (019a2222)")));
    let gone = centre(&cards[GONE]["title_rect"]);
    window.point(gone);
    window.until(|u| u["tip"]["lines"].as_array().unwrap().iter().any(|line| text(line).starts_with("Deleted:")));
    window.click(gone);
    let said = window.until(|u| u["sidebar"]["dirmenu"]["flash"].as_str().is_some_and(|flash| !flash.is_empty()));
    assert!(text(&said["sidebar"]["dirmenu"]["flash"]).starts_with("Deleted"), "{}", said["sidebar"]["dirmenu"]);
    assert_eq!(tabs(&window.ui()), 1);
}

#[test]
fn the_gutter_of_a_conversation_that_is_opened_again_shows_when_it_was_said_and_not_when_it_was_opened() {
    let desk = Desk::new();
    let project = place(&desk.folder, "proj");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let claude = account(&mut conn, "claude", "Work");
    let moments: Vec<_> = (0..6).map(|n| moment(1, 300 * n + 7)).collect();
    let record: Vec<Value> = moments.iter().zip(0..).map(|(moment, n)| at(seeds::claude_said(path(&project), role(n), &format!("saying {n}")), moment)).collect();
    seeds::record(&seeds::claude_place(&claude_home(&desk, &claude), "w", &own("cl-old")), &record, QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "cwd": project, "mode": "auto", "resume_latest": true}));
    assert_eq!(made["resumed"], true);
    let session = text(&made["session"]);
    let window = desk.open();
    window.until(|u| u["tabs"]["items"].as_array().unwrap().len() == 1);
    window.click(window.tab_body(session));
    window.until(|u| u["selected"] == session && u["shown_lines"].as_array().unwrap().len() >= 6);
    let shown = window.until(|u| {
        let times = &u["times"];
        times["session"] == session && times["pending"] == false && times["gutter"].as_f64() > Some(0.0) && times["drawn"].as_array().unwrap().len() >= 4
    });
    let drawn: BTreeSet<String> = shown["times"]["drawn"].as_array().unwrap().iter().map(|row| text(&row[2]).to_string()).collect();
    let said: BTreeSet<String> = moments.iter().map(|(_, second)| on_the_clock(*second)).collect(); // the year, the month, the day, the hour, the minute and the second
    assert!(drawn.is_subset(&said), "times at which nobody said anything: {:?}", drawn.difference(&said));
    assert!(drawn.len() >= 3, "{drawn:?}");
}
