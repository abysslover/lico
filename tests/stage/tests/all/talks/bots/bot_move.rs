//! M25-P28d: the directory of a pinned Bot is moved with its Bot (`bot.move`, `lico bot move ADDRESS NEWDIR`, former folders, file index rebuild, refusals, paused Bots).

use super::common::{
    assert_cli_json, bot_host, bot_list, bot_session, call_bot_tool, canonical, chat_handles, file_paths, files_world, find, folders, fresh_files, index_host, librarian_world, lose_program,
    move_bot, note_of, pin, record, say, settled, start_after, starts, wait_line, DEEP_ID, IN_ID, OUT_ID,
};
use lico_stage::http::ToolDoor;
use lico_stage::{flows, lines, protocol, wait_upto, Conn, Folder};
use serde_json::{json, Value};
use std::time::Duration;

const NEW_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000e1";
const NOTE: &str = "2026-12-08 decided: the ferry timetable is in the blue binder.\n";

fn listed(conn: &mut Conn, bot: &str) -> Value {
    bot_list(conn)["bots"].as_array().unwrap().iter().find(|x| x["bot"] == bot).cloned().unwrap()
}

#[test]
fn a_move_keeps_the_address_the_note_the_session_and_the_conversation_and_brings_the_program_back_in_the_new_folder() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let (a_canon, b_canon) = (canonical(&a), canonical(&b));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let made = pin(&mut conn, &a, "claude", json!({}));
    let sid = made["session"].as_str().unwrap().to_string();
    let address = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    assert!(!call_bot_tool(&ToolDoor::of(folder.path(), &sid), json!({"action": "remember", "text": NOTE})).0);
    let note_file = folder.join(&format!("bot_memory/{bot}.txt"));
    let kept = std::fs::read(&note_file).unwrap();
    let first = starts(&folder).pop().unwrap();
    let count = settled(&folder);

    let done = move_bot(&mut conn, &address, &b, json!({}));
    assert!(done["ok"] == 1 && done["bot"] == bot && done["address"] == address && done["session"] == sid && done["moved"] == true, "{done}");
    assert!(done["from"] == a_canon && done["dir"] == b_canon && done["generation"].as_i64() > made["generation"].as_i64(), "{done}");
    let seen = conn.session(&sid);
    assert!(seen["bot"] == bot && seen["cwd"] == b_canon && seen["state"] == "running", "{seen}");
    let item = listed(&mut conn, &bot);
    assert!(item["dir"] == b_canon && item["former"] == json!([a_canon]) && item["dir_missing"] == false, "{item}");
    let moved = start_after(&folder, count);
    assert!(moved.cwd.as_deref() == Some(b_canon.as_str()) && moved.conversation == first.conversation && moved.argv.iter().any(|x| x == "--resume"), "{first:?} -> {moved:?}");
    let told = note_of(&moved);
    assert!(told.contains(&b_canon) && told.contains(&address) && !told.contains(&a_canon), "{told}");
    say(&mut conn, &h.log, &sid, "again");
    assert!(lines(&h.log, &sid).iter().any(|l| l == &format!("[moved to {b_canon}]")));
    assert!(std::fs::read(&note_file).unwrap() == kept && conn.ok(json!({"op": "bot.memory", "bot": &address}))["text"] == NOTE);
    assert!(std::fs::read_dir(&a).unwrap().count() == 0 && std::fs::read_dir(&b).unwrap().count() == 0);

    // the folder it left is free for another Bot, and a move back is a move like any other
    let other = pin(&mut conn, &a, "claude", json!({}));
    assert!(other["ok"] == 1 && other["bot"] != bot, "{other}");
    assert_eq!(move_bot(&mut conn, &address, &a, json!({}))["error"], "bot_exists");
    conn.ok(json!({"op": "bot.unpin", "bot": &other["bot"]}));
    let back = move_bot(&mut conn, &address, &a, json!({}));
    assert!(back["ok"] == 1 && back["from"] == b_canon && back["dir"] == a_canon, "{back}");
    assert_eq!(listed(&mut conn, &bot)["former"], json!([b_canon]));
    let printed = assert_cli_json(&h.cli(&["bot", "move", &address, b.to_str().unwrap()]), 0);
    assert_eq!(printed["moved"], true, "{printed}");
}

#[test]
fn what_cannot_be_moved_is_refused_and_nothing_is_changed_the_record_the_session_and_the_program() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta", "gamma"]);
    let (a, b, c) = (fs.remove(0), fs.remove(0), fs.remove(0));
    let (a_canon, b_canon, c_canon) = (canonical(&a), canonical(&b), canonical(&c));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let first = pin(&mut conn, &a, "claude", json!({}));
    let second = pin(&mut conn, &b, "claude", json!({}));
    let sid = first["session"].as_str().unwrap().to_string();
    let addr = first["address"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let record_file = folder.join("bots.json");
    let count = settled(&folder);
    let before = std::fs::read(&record_file).unwrap();

    let refused = [
        (json!({"op": "bot.move", "bot": "lico://bot/000000000000", "dir": &c}), "unknown_bot"),
        (json!({"op": "bot.move", "bot": &addr, "dir": "relative"}), "folder_not_absolute"),
        (json!({"op": "bot.move", "bot": &addr, "dir": c.join("nope")}), "folder_missing"),
        (json!({"op": "bot.move", "bot": &addr, "dir": &b}), "bot_exists"),
        (json!({"op": "bot.move", "bot": "xyz", "dir": &c}), "bad_request"),
        (json!({"op": "bot.move", "bot": &addr}), "bad_request"),
        (json!({"op": "bot.move", "dir": &c}), "bad_request"),
        (json!({"op": "bot.move", "bot": &addr, "dir": &c, "stray": 1}), "bad_request"),
        (json!({"op": "bot.move", "bot": &addr, "dir": ""}), "bad_request"),
    ];
    for (req, error) in refused {
        assert_eq!(conn.refused(req), error);
    }
    for bad in [json!({"op": "bot.move", "bot": &addr, "dir": &c, "stray": 1}), json!({"op": "bot.move", "bot": &addr})] {
        assert!(!protocol::request(&bad).is_empty(), "{bad}");
    }
    assert!(std::fs::read(&record_file).unwrap() == before && starts(&folder).len() == count && conn.session(&sid)["cwd"] == a_canon);

    // the Bot's own folder named again is no move
    let same = move_bot(&mut conn, &addr, &a, json!({}));
    assert!(same["ok"] == 1 && same["moved"] == false && same["already"] == true && same["dir"] == a_canon && same["from"] == a_canon, "{same}");
    assert!(std::fs::read(&record_file).unwrap() == before && starts(&folder).len() == count);

    // a turn that runs: nothing stops for a move, nothing is recorded
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &sid, "generation": g, "request_id": "r-slow", "text": "slow:25"}));
    wait_line(&h.log, &sid, "tick 1", Duration::from_secs(20));
    let count = settled(&folder);
    assert_eq!(move_bot(&mut conn, &addr, &c, json!({}))["error"], "busy");
    assert!(std::fs::read(&record_file).unwrap() == before && starts(&folder).len() == count && conn.session(&sid)["cwd"] == a_canon);
    wait_line(&h.log, &sid, "tick 24", Duration::from_secs(20));
    wait_upto(Duration::from_secs(20), || (conn.session(&sid)["activity"] == "idle").then_some(()));
    let done = move_bot(&mut conn, &addr, &c, json!({}));
    assert!(done["ok"] == 1 && done["moved"] == true && done["dir"] == c_canon, "{done}");
    let listed = bot_list(&mut conn);
    let dirs: Vec<&str> = listed["bots"].as_array().unwrap().iter().map(|x| x["dir"].as_str().unwrap()).collect();
    assert!(dirs == [c_canon.as_str(), b_canon.as_str()] && second["ok"] == 1);
}

#[test]
fn a_bot_whose_folder_is_gone_is_not_brought_back_and_a_move_says_where_it_is_now_and_brings_it_back() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let a_canon = canonical(&a);
    let h = bot_host(&folder, 3000);
    let mut conn = h.conn();

    let made = pin(&mut conn, &a, "claude", json!({}));
    let sid = made["session"].as_str().unwrap().to_string();
    let addr = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.resume", "session": &sid, "generation": g}));
    let first = starts(&folder).pop().unwrap();

    let there = folder.join("moved");
    std::fs::rename(&a, &there).unwrap();
    lose_program(&mut conn, &sid);
    wait_upto(Duration::from_secs(15), || (conn.session(&sid)["state"] == "disconnected").then_some(()));
    assert!(conn.session(&sid)["bot_dir_missing"] == true && listed(&mut conn, &bot)["dir_missing"] == true && find(&mut conn, &addr, "ferry", json!({}))["error"] == "folder_missing");
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(conn.session(&sid)["state"], "disconnected");

    let count = starts(&folder).len();
    let there_canon = canonical(&there);
    let done = move_bot(&mut conn, &addr, &there, json!({}));
    assert!(done["ok"] == 1 && done["from"] == a_canon && done["dir"] == there_canon, "{done}");
    let back = wait_upto(Duration::from_secs(15), || {
        let s = conn.session(&sid);
        (s["state"] == "running").then_some(s)
    });
    assert!(back["cwd"] == there_canon && back["bot"] == bot && back.get("bot_dir_missing").is_none(), "{back}");
    let moved = start_after(&folder, count);
    assert!(moved.cwd.as_deref() == Some(there_canon.as_str()) && moved.conversation == first.conversation && moved.argv.iter().any(|x| x == "--resume"), "{moved:?}");
    let item = listed(&mut conn, &bot);
    assert!(item["dir_missing"] == false && item["former"] == json!([a_canon]), "{item}");
    assert_eq!(find(&mut conn, &addr, "ferry", json!({}))["ok"], 1);
}

#[test]
fn a_bot_the_person_closed_stays_closed_by_a_move_and_the_tool_of_a_bot_has_no_move() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = bot_host(&folder, 2500);
    let mut conn = h.conn();

    let made = pin(&mut conn, &a, "claude", json!({}));
    let sid = made["session"].as_str().unwrap().to_string();
    let addr = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let asked = call_bot_tool(&ToolDoor::of(folder.path(), &sid), json!({"action": "move", "dir": &b}));
    assert!(asked.0 && !asked.1.contains("move"), "{asked:?}");
    assert_eq!(listed(&mut conn, &bot)["dir"], canonical(&a));

    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    assert_eq!(move_bot(&mut conn, &addr, &b, json!({}))["ok"], 1);
    std::thread::sleep(Duration::from_millis(1200));
    let st = conn.session(&sid);
    assert!(st["state"] == "disconnected" && listed(&mut conn, &bot)["paused"] == true && st["cwd"] == canonical(&b), "{st}");
    let g = st["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.resume", "session": &sid, "generation": g}));
    wait_upto(Duration::from_secs(15), || (conn.session(&sid)["state"] == "running").then_some(()));
}

#[test]
fn a_moved_bot_reads_the_conversations_of_the_folder_it_left_and_of_the_new_one_until_another_bot_takes_the_old_folder() {
    let folder = Folder::new();
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let gamma = folders(&folder, &["gamma"]).remove(0);
    record(&folder, &gamma, NEW_ID, &[("user", "the ferry now leaves from the new pier"), ("assistant", "Noted.")]);
    std::fs::write(gamma.join("pier.txt"), "The ferry leaves from the new pier.\n").unwrap();

    let address = pin(&mut conn, &a, "claude", json!({}))["address"].as_str().unwrap().to_string();
    assert_eq!(move_bot(&mut conn, &address, &gamma, json!({}))["ok"], 1);

    let mut expected_ferry = vec![format!("claude:{IN_ID}"), format!("claude:{NEW_ID}")];
    expected_ferry.sort();
    let chats = find(&mut conn, &address, "ferry", json!({"kind": "chats"}));
    assert_eq!(chat_handles(&chats), expected_ferry, "{}", chats["text"]);
    let mut expected_binder = vec![format!("claude:{IN_ID}"), format!("claude:{DEEP_ID}")];
    expected_binder.sort();
    assert_eq!(chat_handles(&find(&mut conn, &address, "binder", json!({"kind": "chats"}))), expected_binder);
    let files = find(&mut conn, &address, "ferry", json!({"kind": "files"}));
    let ftext = files["text"].as_str().unwrap();
    assert!(files["dir"] == canonical(&gamma) && ftext.contains("pier.txt") && !ftext.contains("plan.txt"), "{ftext}");
    assert_eq!(bot_session(&mut conn, &address, &format!("claude:{IN_ID}"), json!({}))["ok"], 1);
    assert_eq!(bot_session(&mut conn, &address, &format!("claude:{NEW_ID}"), json!({}))["ok"], 1);
    assert_eq!(bot_session(&mut conn, &address, &format!("claude:{OUT_ID}"), json!({}))["error"], "not_in_folder");

    // a project of its own is pinned in the folder it left: its conversations are that Bot's from then on
    let taker = pin(&mut conn, &a, "claude", json!({}));
    assert_eq!(taker["ok"], 1, "{taker}");
    assert_eq!(chat_handles(&find(&mut conn, &address, "ferry", json!({"kind": "chats"}))), [format!("claude:{NEW_ID}")]);
    assert_eq!(bot_session(&mut conn, &address, &format!("claude:{IN_ID}"), json!({}))["error"], "not_in_folder");
    assert_eq!(bot_session(&mut conn, taker["address"].as_str().unwrap(), &format!("claude:{IN_ID}"), json!({}))["ok"], 1);
}

#[test]
fn the_index_of_the_files_of_a_bot_is_forgotten_at_a_move_and_made_again_for_the_new_folder() {
    let folder = Folder::new();
    let h = index_host(&folder);
    let mut conn = h.conn();
    let a = files_world(&folder);
    let b = folders(&folder, &["beta"]).remove(0);
    std::fs::write(b.join("pier.txt"), "The ferry leaves from the new pier.\n").unwrap();

    let made = pin(&mut conn, &a, "claude", json!({}));
    let address = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    fresh_files(&mut conn, &address, "ferry");
    let kept = folder.join(&format!("bot_index/{bot}"));
    assert!(kept.join("manifest").is_file(), "{}", kept.display());

    assert_eq!(move_bot(&mut conn, &address, &b, json!({}))["ok"], 1);
    assert!(!kept.exists(), "made for the paths of the old folder");
    let again = fresh_files(&mut conn, &address, "ferry");
    assert!(file_paths(&again) == ["pier.txt"] && kept.join("manifest").is_file(), "{again}");
}
