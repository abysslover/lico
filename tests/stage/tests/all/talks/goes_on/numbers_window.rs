//! The number of a context in the window (M33-P59): in the light green line of the conversation, in the box of a tab and of a card of Chats, and in the word search. The name of the tab stays.

use lico_stage::accounts::{account, home_of};
use lico_stage::{centre, flows, new_session, seeds, wait_for, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

fn shot(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        w.shot().png(&dir.join(name));
    }
}

fn says(conn: &mut Conn, w: &Window, session: &str, words: &str) {
    let generation = conn.session(session)["generation"].as_i64().unwrap();
    flows::says(conn, session, generation, words);
    w.until(|u| u["screen"].as_array().is_some_and(|rows| rows.iter().any(|l| l.as_str().is_some_and(|l| l.contains(words)))) && u["selected"] == session);
    wait_until(|| conn.session(session)["activity"] == "idle");
}

/// The conversation of a session, once the registry has it.
fn held(desk: &Desk, session: &str) -> Option<String> {
    let all: Value = serde_json::from_slice(&std::fs::read(desk.state().join("registry/sessions.json")).ok()?).ok()?;
    all["sessions"].as_array()?.iter().find(|s| s["session"] == session)?["provider_session"].as_str().map(str::to_string)
}

fn tip(w: &Window, wanted: impl Fn(&[&str]) -> bool) -> Vec<String> {
    wait_for(|| {
        let tip = w.ui()["tip"]["lines"].take();
        let lines: Vec<&str> = tip.as_array()?.iter().filter_map(Value::as_str).collect();
        wanted(&lines).then(|| lines.iter().map(|l| l.to_string()).collect())
    })
}

#[test]
fn the_line_the_boxes_and_the_search_say_the_number_of_the_context_and_who_answered_in_it() {
    let desk = Desk::new();
    let work = desk.folder.folder("work").canonicalize().unwrap();
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    let mut conn = desk.conn();
    let own = account(&mut conn, "claude", "Main");
    let (session, _) = new_session(&mut conn, "claude", json!({"cwd": work, "name": "writer", "account": own, "mode": "auto"}));
    let w = desk.open();
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|tabs| tabs.len() == 1));
    w.click(w.tab_body(&session));
    says(&mut conn, &w, &session, "paint the harbour");
    let first = wait_for(|| held(&desk, &session));
    for (number, words) in [(1, "draw the ferry"), (2, "write the timetable")] {
        let generation = conn.session(&session)["generation"].clone();
        conn.ok(json!({"op": "session.renew", "session": session, "generation": generation}));
        let line = format!("[new context] #{number} / Claude / The conversation goes on from here");
        w.until(|u| u["screen"].as_array().is_some_and(|rows| rows.iter().any(|l| l.as_str().is_some_and(|l| l.contains(&line)))));
        assert_eq!(w.tab(&session)["label"], "writer", "the name of the tab stays");
        shot(&w, &format!("numbers_1_line_{number}.png"));
        says(&mut conn, &w, &session, words);
    }

    // the box of the tab, in both languages
    for (language, since, until) in [("en", "Context #2, Claude, Main, simulator, since ", ""), ("ko", "컨텍스트 #2, Claude, Main, simulator, ", "부터")] {
        conn.ok(json!({"op": "settings.set", "language": language}));
        w.point((700.0, 500.0));
        w.point(centre(&w.tab(&session)["rect"]));
        let lines = tip(&w, |lines| lines.iter().any(|l| l.starts_with(since) && l.ends_with(until)));
        assert_eq!(lines[0], "writer");
        let before: Vec<&String> = lines.iter().filter(|l| l.starts_with('#')).collect();
        assert!(before.len() == 2 && before[0].starts_with("#1, Claude, simulator, ") && before[1].starts_with("#0, Claude, simulator, "), "the newest first: {lines:?}");
        shot(&w, &format!("numbers_2_tab_{language}.png"));
    }
    conn.ok(json!({"op": "settings.set", "language": "en"}));

    // the records as the program writes them: the conversation of the first context, and the one that goes on
    let last = wait_for(|| held(&desk, &session).filter(|now| *now != first));
    let home = home_of_claude(&desk, &own);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    seeds::claude(&home, "-work", &first, work.to_str().unwrap(), "paint the harbour", "It is a walnut green.", now - 60);
    seeds::claude(&home, "-work", &last, work.to_str().unwrap(), "write the timetable", "It is on walnut paper.", now);

    // the card of Chats
    w.click(centre(&w.ui()["sidebar"]["chats_tab_rect"]));
    let card = w.when(|u| u["sidebar"]["chats_entries"].as_array()?.iter().find(|e| e["open_session"] == session.as_str() && e["title_rect"].is_array()).cloned());
    w.point(centre(&card["title_rect"]));
    let lines = tip(&w, |lines| lines.iter().any(|l| l.starts_with("Context #2, Claude")));
    assert!(lines.iter().any(|l| l.starts_with("#1, Claude")), "{lines:?}");
    shot(&w, "numbers_3_card.png");

    // the search: the earlier conversation has its own number
    let found = wait_for(|| Some(conn.ok(json!({"op": "find.words", "query": "walnut"}))).filter(|found| found["matched"] == 2));
    let of = |id: &str| found["hits"].as_array().unwrap().iter().find(|hit| hit["handle"].as_str().unwrap().contains(id)).unwrap_or_else(|| panic!("{found}"))["context"].clone();
    assert_eq!([of(&first), of(&last)], [json!({"number": 0, "program": "claude", "models": ["simulator"]}), json!({"number": 2, "program": "claude", "models": ["simulator"]})]);
    let printed = desk.cli(&["find", "walnut"]);
    let printed = String::from_utf8_lossy(&printed.stdout).to_string();
    assert!(printed.contains("[context #0, Claude, simulator]") && printed.contains("[context #2, Claude, simulator]"), "{printed}");
    let button = w.ui()["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "words").unwrap()["rect"].clone();
    w.click(centre(&button));
    w.until(|u| u["panel"]["title"] == "Search words" && u["panel"]["text_entry"] == true);
    w.type_text("walnut");
    w.until(|u| u["panel"]["input"] == "walnut");
    w.key("Return");
    let panel = w.when(|u| Some(u["panel"].clone()).filter(|p| p["words"]["asked"] == "walnut" && p["words"]["pending"] == false));
    let mut numbers: Vec<&str> = panel["words"]["hits"].as_array().unwrap().iter().map(|hit| hit["context"].as_str().unwrap()).collect();
    numbers.sort();
    assert_eq!(numbers, ["#0", "#2"], "{panel}");
    shot(&w, "numbers_4_search.png");
}

/// Where the program of an account keeps its records.
fn home_of_claude(desk: &Desk, account: &str) -> PathBuf {
    let own = home_of(&desk.folder, account).join("claude");
    if own.exists() { own } else { desk.state().join("accounts").join(account).join("claude") }
}
