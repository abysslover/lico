//! M25-P37a: a session that is there is pinned (the host's part of the slide switch). The session is moved into the folder, its program comes back there with the same conversation and is told it is
//! a Bot, and `unpin` puts it back where it was.

use super::common::{bot_list, bot_tool_is_unknown, call_bot_tool, canonical, folders, new_of, note_of, pin_session, say, settled, start_after, starts, unpin, wait_line};
use lico_stage::http::ToolDoor;
use lico_stage::{flows, lines, wait_upto, Folder};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn a_session_in_the_bots_place_is_moved_into_the_folder_by_a_pin_and_back_by_an_unpin_with_the_same_conversation() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let a_canon = canonical(&a);
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let sid = new_of(&mut conn, "claude", json!({"name": "from the Bots"}));
    let before = conn.session(&sid);
    assert!(before["scratch"] == true && before.get("cwd").is_none() && before.get("bot").is_none(), "{before}");
    say(&mut conn, &h.log, &sid, "hello");
    let first = starts(&folder).pop().unwrap();
    let first_note = note_of(&first);
    assert!(first_note.contains("Bots place") && first_note.contains("mcp__lico__bot"), "{first_note}");
    assert!(first_note.contains("slide switch") && first_note.contains("first tab"), "{first_note}");

    // the pin moves it into the folder
    let count = settled(&folder);
    let done = pin_session(&mut conn, &sid, json!({"generation": &before["generation"], "dir": &a}));
    assert!(done["ok"] == 1 && done["moved"] == true && done["origin"] == "" && done["session"] == sid && done["dir"] == a_canon, "{done}");
    assert!(done["generation"].as_i64() > before["generation"].as_i64(), "a new program: every older target is stale");
    let seen = conn.session(&sid);
    assert!(seen["cwd"] == a_canon && seen["scratch"] == false && seen["bot"] == done["bot"] && seen["state"] == "running", "{seen}");
    assert!(seen["bot_pinned_at"].as_u64().unwrap_or(0) > 0);
    let moved = start_after(&folder, count);
    assert!(moved.cwd.as_deref() == Some(a_canon.as_str()) && moved.conversation == first.conversation && moved.argv.iter().any(|x| x == "--resume"), "{first:?} -> {moved:?}");
    let moved_note = note_of(&moved);
    let addr = done["address"].as_str().unwrap();
    assert!(moved_note.contains("pinned Bot") && moved_note.contains(&a_canon) && moved_note.contains(addr), "{moved_note}");
    assert!(moved_note.contains("slide switch") && moved_note.contains("first tabs"), "{moved_note}");
    say(&mut conn, &h.log, &sid, "again");
    assert!(lines(&h.log, &sid).iter().any(|l| l == &format!("[moved to {a_canon}]")));
    let listed = bot_list(&mut conn);
    let rows: Vec<_> = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["bot"].clone(), x["dir"].clone(), x["origin"].clone(), x["pinned_at"].as_u64().unwrap_or(0) > 0))
        .collect();
    assert_eq!(rows, [(done["bot"].clone(), json!(a_canon), json!(""), true)]);

    // the same session again is its own Bot; a second session cannot take the folder
    let again = pin_session(&mut conn, &sid, json!({}));
    assert!(again["ok"] == 1 && again["already"] == true && again["bot"] == done["bot"] && again["moved"] == false, "{again}");
    let other = new_of(&mut conn, "claude", json!({}));
    let count = settled(&folder);
    assert_eq!(pin_session(&mut conn, &other, json!({"dir": &a}))["error"], "bot_exists");
    assert!(conn.session(&other)["scratch"] == true && starts(&folder).len() == count, "the refused session did not move");

    // the unpin puts it back in the Bots place, in its scratch workspace, with the same conversation
    let count = settled(&folder);
    let gone = unpin(&mut conn, addr);
    assert!(gone["ok"] == 1 && gone["moved"] == true && gone["dir"] == "" && gone["session"] == sid, "{gone}");
    let seen = conn.session(&sid);
    assert!(seen["scratch"] == true && seen.get("cwd").is_none() && seen.get("bot").is_none() && seen["state"] == "running", "{seen}");
    let back = start_after(&folder, count);
    assert!(back.cwd == first.cwd && back.conversation == first.conversation && back.argv.iter().any(|x| x == "--resume") && note_of(&back).contains("Bots place"), "{back:?}");
    assert_eq!(bot_list(&mut conn)["bots"], json!([]));
    say(&mut conn, &h.log, &sid, "and back");
    assert!(lines(&h.log, &sid).iter().any(|l| l == "[moved to the Bots place]"));
}

#[test]
fn a_session_that_is_in_its_folder_already_is_pinned_where_it_is_and_nothing_restarts_and_the_unpin_leaves_it_there() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let claude = new_of(&mut conn, "claude", json!({"cwd": &a}));
    let codex = new_of(&mut conn, "codex", json!({"cwd": &b}));
    let count = settled(&folder);
    let first = pin_session(&mut conn, &claude, json!({}));
    assert!(first["ok"] == 1 && first["moved"] == false && first.get("origin") == Some(&Value::Null) && first["dir"] == canonical(&a), "{first}");
    let second = pin_session(&mut conn, &codex, json!({"dir": &b}));
    assert!(second["ok"] == 1 && second["moved"] == false && second["dir"] == canonical(&b), "{second}");
    assert_eq!(starts(&folder).len(), count, "no program was stopped or started for a pin in the folder it is in");
    assert!(conn.session(&claude)["bot"] == first["bot"] && conn.session(&codex)["bot"] == second["bot"]);
    for (address, sid, dir) in [(first["address"].as_str().unwrap(), &claude, &a), (second["address"].as_str().unwrap(), &codex, &b)] {
        let gone = unpin(&mut conn, address);
        assert!(gone["ok"] == 1 && gone["moved"] == false && gone.get("dir") == Some(&Value::Null), "{gone}");
        assert_eq!(conn.session(sid)["cwd"], canonical(dir));
    }
    assert_eq!(starts(&folder).len(), count);
}

#[test]
fn what_cannot_be_moved_now_is_refused_and_nothing_is_written_a_turn_that_runs_a_folder_that_is_not_there() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let orphan = new_of(&mut conn, "claude", json!({}));
    assert_eq!(pin_session(&mut conn, &orphan, json!({}))["error"], "folder_missing");
    let sid = new_of(&mut conn, "claude", json!({}));
    say(&mut conn, &h.log, &sid, "hello");
    assert_eq!(pin_session(&mut conn, &sid, json!({"dir": a.join("nope")}))["error"], "folder_missing");
    assert_eq!(pin_session(&mut conn, &sid, json!({"dir": "relative"}))["error"], "folder_not_absolute");
    let stale = conn.session(&sid)["generation"].as_i64().unwrap() + 5;
    assert_eq!(pin_session(&mut conn, &sid, json!({"generation": stale, "dir": &a}))["error"], "stale_generation");
    assert_eq!(pin_session(&mut conn, "s0000000000000000", json!({"dir": &a}))["error"], "unknown_session");
    for bad in [json!({"op": "bot.pin", "session": &sid, "kind": "claude"}), json!({"op": "bot.pin", "dir": &a, "kind": "claude", "generation": 1})] {
        assert_eq!(conn.refused(bad), "bad_request");
    }

    // a turn that runs: nothing stops for a move, nothing is recorded
    let person_turn = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &sid, "generation": person_turn, "request_id": "r-slow", "text": "slow:25"}));
    wait_line(&h.log, &sid, "tick 1", Duration::from_secs(20));
    let count = settled(&folder);
    assert_eq!(pin_session(&mut conn, &sid, json!({"dir": &a}))["error"], "busy");
    assert!(bot_list(&mut conn)["bots"] == json!([]) && conn.session(&sid)["scratch"] == true && starts(&folder).len() == count);
    wait_line(&h.log, &sid, "tick 24", Duration::from_secs(20));
    wait_upto(Duration::from_secs(20), || (conn.session(&sid)["activity"] == "idle").then_some(()));
    let done = pin_session(&mut conn, &sid, json!({"dir": &a}));
    assert!(done["ok"] == 1 && done["moved"] == true, "{done}");

    // the default is the folder used last: a session made in `b` is the last
    let _ = new_of(&mut conn, "claude", json!({"cwd": &b}));
    let third = new_of(&mut conn, "claude", json!({}));
    assert_eq!(pin_session(&mut conn, &third, json!({}))["dir"], canonical(&b), "no folder named: the folder used last");
}

#[test]
fn an_unpin_that_cannot_move_now_leaves_the_bot_and_a_place_that_is_gone_is_the_bots_place() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let sid = new_of(&mut conn, "claude", json!({"cwd": &a}));
    say(&mut conn, &h.log, &sid, "hello");
    let done = pin_session(&mut conn, &sid, json!({"dir": &b}));
    assert!(done["ok"] == 1 && done["moved"] == true && done["origin"] == canonical(&a), "{done}");
    conn.ok(json!({"op": "input", "session": &sid, "generation": &done["generation"], "request_id": "r-slow", "text": "slow:25"}));
    wait_line(&h.log, &sid, "tick 1", Duration::from_secs(20));
    let addr = done["address"].as_str().unwrap();
    assert_eq!(unpin(&mut conn, addr)["error"], "busy");
    let bots: Vec<Value> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["bot"].clone()).collect();
    assert!(bots == [done["bot"].clone()] && conn.session(&sid)["cwd"] == canonical(&b), "the Bot is as it was");
    wait_line(&h.log, &sid, "tick 24", Duration::from_secs(20));
    wait_upto(Duration::from_secs(20), || (conn.session(&sid)["activity"] == "idle").then_some(()));
    std::fs::remove_dir_all(&a).unwrap();
    let gone = unpin(&mut conn, addr);
    assert!(gone["ok"] == 1 && gone["moved"] == true && gone["dir"] == "", "{gone}");
    let seen = conn.session(&sid);
    assert!(seen["scratch"] == true && seen.get("bot").is_none(), "{seen}");

    // a place that is still there is where it goes back to: from `b` into `c`, and out again to `b`
    let c = folder.folder("gamma");
    let sid2 = new_of(&mut conn, "claude", json!({"cwd": &b}));
    let moved = pin_session(&mut conn, &sid2, json!({"dir": &c}));
    assert!(moved["origin"] == canonical(&b) && moved["dir"] == canonical(&c), "{moved}");
    let back = unpin(&mut conn, moved["address"].as_str().unwrap());
    assert!(back["moved"] == true && back["dir"] == canonical(&b) && conn.session(&sid2)["cwd"] == canonical(&b), "{back}");
}

#[test]
fn a_program_in_the_bots_place_has_the_tool_bot_and_a_program_in_a_folder_has_not_and_a_pin_asked_in_a_turn_is_made_when_the_turn_is_over() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let in_folder = new_of(&mut conn, "claude", json!({"cwd": &b}));
    let sid = new_of(&mut conn, "claude", json!({"name": "asks"}));
    for (who, offered) in [(&sid, true), (&in_folder, false)] {
        let door = ToolDoor::of(folder.path(), who);
        let (st, body) = door.rpc("tools/list", None, Some(1), &[]);
        assert_eq!(st, 200, "{body}");
        let names: Vec<&str> = body["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.contains(&"bot"), offered, "{who}: {names:?}");
        let compact = serde_json::to_string(&body["result"]).unwrap();
        assert!(compact.len() <= 5840 + if offered { 770 } else { 980 }, "len={}", compact.len());
    }
    bot_tool_is_unknown(&ToolDoor::of(folder.path(), &in_folder), json!({"action": "status"}));

    let door = ToolDoor::of(folder.path(), &sid);
    let call_json = |args: Value| -> (bool, Value) {
        let (err, text) = call_bot_tool(&door, args);
        (err, if err { json!(text) } else { serde_json::from_str(&text).unwrap() })
    };
    let (err, status) = call_json(json!({"action": "status"}));
    assert!(!err && status["place"] == "bots" && status["pinned"] == false && status["pin_into"] == canonical(&b), "{status}");
    assert!(call_json(json!({"action": "bogus"})).0 && call_json(json!({"action": "unpin"})).0, "not a Bot: nothing to let go");

    // asked in a turn: the move waits for the turn to be over
    say(&mut conn, &h.log, &sid, "hello");
    let count = settled(&folder);
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &sid, "generation": g, "request_id": "r-slow", "text": "slow:30"}));
    wait_line(&h.log, &sid, "tick 1", Duration::from_secs(20));
    let (err, asked) = call_json(json!({"action": "pin", "dir": &a}));
    assert!(!err && asked["pinned"] == false && asked["after_this_turn"] == true, "{asked}");
    assert!(bot_list(&mut conn)["bots"] == json!([]) && starts(&folder).len() == count, "nothing moved while the turn ran");
    wait_upto(Duration::from_secs(30), || (!bot_list(&mut conn)["bots"].as_array().unwrap().is_empty()).then_some(()));
    wait_upto(Duration::from_secs(30), || (conn.session(&sid)["state"] == "running").then_some(()));
    let seen = conn.session(&sid);
    assert!(seen["cwd"] == canonical(&a) && seen["state"] == "running" && seen.get("bot").is_some(), "{seen}");
    assert!(note_of(&start_after(&folder, count)).contains("pinned Bot"));

    // as a Bot it says so, and it lets itself go from a turn that is not busy
    let door = ToolDoor::of(folder.path(), &sid);
    let (err, text) = call_bot_tool(&door, json!({"action": "status"}));
    let status: Value = serde_json::from_str(&text).unwrap();
    assert!(!err && status["place"] == "bot" && status["pinned"] == true && status["dir"] == canonical(&a), "{status}");
    let (err, text) = call_bot_tool(&door, json!({"action": "unpin"}));
    let letting: Value = serde_json::from_str(&text).unwrap();
    assert!(!err && letting["unpinned"] == true && letting["moved"] == true && letting["dir"] == "", "{letting}");
    assert!(bot_list(&mut conn)["bots"] == json!([]) && conn.session(&sid)["scratch"] == true);
}

#[test]
fn a_session_that_came_from_the_bots_place_and_is_deleted_takes_its_scratch_workspace_with_it_and_its_bot_is_gone() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let sid = new_of(&mut conn, "claude", json!({}));
    say(&mut conn, &h.log, &sid, "hello");
    let scratch = PathBuf::from(starts(&folder).pop().unwrap().cwd.unwrap());
    assert!(scratch.is_dir());
    let done = pin_session(&mut conn, &sid, json!({"dir": &a}));
    assert!(done["ok"] == 1 && done["origin"] == "", "{done}");
    assert!(scratch.is_dir(), "the place it left stays while the Bot lives: the unpin goes back there");
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.purge", "session": &sid, "generation": g}));
    assert!(bot_list(&mut conn)["bots"] == json!([]) && !scratch.exists() && a.is_dir());
}
