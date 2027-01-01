//! The helpers of a conversation of agy (M31-P07z): the program says nothing of them over its connection, so the host reads the files it keeps, and the window says how many work and lists them.

use lico_stage::agy::{conversation, knows, opened, put_store, store_path};
use lico_stage::agy_store::Step;
use lico_stage::{centre, new_session, wait_for, wait_until, Desk, Folder, Programs};
use serde_json::{json, Map, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::rows::long_turns;
use super::store::BASE;

/// The files the program keeps, in the shape of agy 1.6.4: `swarm` are the members, each a name, a conversation, how it wakes and its model; `alone` are the others, each a conversation, a role and its steps.
fn keeps(folder: &Folder, swarm: &[(&str, &str, &str, &str)], alone: &[(&str, &str, Vec<Step>)]) {
    let kept = folder.join("home/.gemini/antigravity-cli/brain").join(conversation()).join(".system_generated");
    ["swarm", "subagents"].iter().for_each(|name| std::fs::create_dir_all(kept.join(name)).unwrap());
    let member = |conversation: &str, role: &str, wakes: &str, model: &str| {
        let mut m = json!({"conversation_id": conversation, "role": role, "phase": "RUNNING", "wake_mode": wakes, "killed": false});
        if !model.is_empty() {
            m["applied_model"] = json!(model);
        }
        m
    };
    let mut members = Map::from_iter([("coordinator".to_string(), member(conversation(), "coordinator", "working", ""))]);
    let mut board = String::new();
    for (n, (name, conversation, wakes, model)) in swarm.iter().enumerate() {
        members.insert(name.to_string(), member(conversation, "worker", wakes, model));
        board += &format!("{}\n", json!({"seq": n + 1, "agent": "coordinator", "kind": "brief", "text": format!("@{name} the work of {name}")}));
        put_store(folder, conversation, &long_turns(1));
    }
    std::fs::write(kept.join("swarm/members.json"), json!({"members": members}).to_string()).unwrap();
    std::fs::write(kept.join("swarm/board.jsonl"), board).unwrap();
    for (conversation, role, steps) in alone {
        put_store(folder, conversation, steps);
        let said = json!({"conversationId": conversation, "subagentDescriptor": {"typeName": "self", "role": role}, "state": "SUBAGENT_STATE_ALIVE"});
        std::fs::write(kept.join("subagents").join(format!("{conversation}.json")), said.to_string()).unwrap();
    }
}

#[test]
fn the_helpers_at_work_are_counted_under_the_conversation_and_a_click_lists_them_until_they_are_done() {
    let desk = Desk::new();
    desk.set("LICO_FOLLOW_EVERY_MS", "250");
    desk.host(0, &Programs::new().with(&desk.folder, "agy", &[]).args(&desk.folder));
    let work = desk.folder.folder("work");
    desk.last_in(&work, json!({}));
    put_store(&desk.folder, conversation(), &long_turns(2));
    knows(&desk.folder, &[conversation()]);
    // one that an earlier start of the program left behind
    keeps(&desk.folder, &[("left-over", "l-1", "working", "")], &[]);
    lico_stage::seeds::changed_at(&store_path(&desk.folder, "l-1"), BASE);
    let mut conn = desk.conn();
    let window = desk.open();
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": work, "resume_id": conversation()}));
    wait_until(|| opened(&window.folder) == [("session/resume".to_string(), Some(conversation().to_string()))]);
    std::thread::sleep(Duration::from_millis(800)); // three looks of the host
    window.to_front(&sid);
    window.point((700.0, 300.0)); // away from the tab, whose hint would draw the window again
    window.quiet(Duration::from_millis(1500));
    let row = conn.session(&sid);
    assert!(row.get("helpers").is_none() && row.get("background").is_none(), "{row}");

    let mut busy = long_turns(1);
    busy.push(Step::tool(2, Some(BASE + 100), "a tool at work").with_status(2));
    keeps(&window.folder, &[("busy", "b-1", "working", "claude-opus-5-5-high"), ("waiter", "w-1", "mentions", "gemini-helium-high")], &[("s-1", "Code Reader", busy), ("s-2", "Quick Look", long_turns(1))]);
    lico_stage::seeds::changed_at(&store_path(&window.folder, conversation()), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()); // its own work is no helper's
    let row = wait_for(|| Some(conn.session(&sid)).filter(|r| r["background"] == 2 && r["helpers"].as_array().is_some_and(|h| h.len() == 4)));
    let mut states: Vec<(&str, &str)> = row["helpers"].as_array().unwrap().iter().map(|h| (h["name"].as_str().unwrap(), h["state"].as_str().unwrap())).collect();
    states.sort();
    assert_eq!(states, [("Code Reader", "works"), ("Quick Look", "done"), ("busy", "works"), ("waiter", "waits")]);
    let of_busy = row["helpers"].as_array().unwrap().iter().find(|h| h["name"] == "busy").unwrap();
    let of_waiter = row["helpers"].as_array().unwrap().iter().find(|h| h["name"] == "waiter").unwrap();
    assert_eq!(of_busy["text"], "the work of busy");
    assert_eq!(of_busy["model"], "claude-opus-5-5-high");
    assert_eq!(of_waiter["model"], "gemini-helium-high");

    // the conversation is in front already: the helpers alone make the window draw it again
    let u = window.until(|u| u["helpers"]["button"].is_array() && u["activity_line"] == "2 swarm at work, 1 waits [Claude Opus 5.5 (High), Gemini Helium (High)]"); // (a look of the host can fall between two of the files)
    assert_eq!(u["helpers"]["rows"], json!([]));
    window.click(centre(&u["helpers"]["button"]));
    let list = window.until(|u| u["helpers"]["open"] == true && u["helpers"]["rows"].as_array().is_some_and(|rows| rows.len() == 4))["helpers"].take(); // (the first look of the host can fall between two of the files)
    let rows: Vec<&str> = list["rows"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(rows[..2].iter().all(|row| row.contains("at work")), "those at work come first: {rows:?}");
    assert!(rows.iter().any(|row| row.starts_with("busy | Claude Opus 5.5 (High) | at work")), "{rows:?}");
    assert!(rows.iter().any(|row| row.starts_with("waiter | Gemini Helium (High) | waits")), "{rows:?}");
    window.key("Escape");
    assert_eq!(window.until(|u| u["helpers"]["open"] == false)["selected"], sid.as_str(), "it closes the list and nothing else");

    keeps(&window.folder, &[], &[("s-1", "Code Reader", long_turns(1))]);
    wait_until(|| conn.session(&sid).get("background").is_none());
    window.until(|u| u["activity_line"] == "");
}
