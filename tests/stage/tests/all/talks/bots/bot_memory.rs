//! M25-P28c-2: a pinned Bot keeps one note of its own, the host's part (`lico://bot/<id>/memory`, `bot` tool `memory`/`remember`, `bot.memory`, `lico bot memory`, previous version).

use super::common::{assert_cli_json, bot_list, bot_memory, bot_tool_is_unknown, call_bot_tool, folders, mode, new_of, note_of, pin, say, settled, starts};
use lico_stage::http::ToolDoor;
use lico_stage::{flows, wait_upto, Folder};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::talks::common::known;

const FIRST: &str = "2026-12-02 decided: the Bot only reads and keeps this note.\n2026-12-02 done: the search, where it is written: the plan of the librarian.\n";
const SECOND: &str = concat!(
    "2026-12-02 decided: the Bot only reads and keeps this note.\n",
    "2026-12-02 done: the search, where it is written: the plan of the librarian.\n",
    "2026-12-02 open: the listener of slash commands.\n",
);

fn the_file(folder: &Folder, bot: &str, before: bool) -> PathBuf {
    folder.join(&format!("bot_memory/{bot}{}.txt", if before { ".before" } else { "" }))
}

fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

#[test]
fn a_pinned_bot_writes_its_one_note_whole_through_the_tool_and_the_person_reads_it_and_the_version_before() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));

    let (made_addr, count);
    {
        let h = flows::host_of_three(&folder, "yes");
        let mut conn = h.conn();
        let made = pin(&mut conn, &a, "claude", json!({}));
        let other = pin(&mut conn, &b, "claude", json!({}));
        let made_bot = made["bot"].as_str().unwrap().to_string();
        made_addr = made["address"].as_str().unwrap().to_string();
        let made_sid = made["session"].as_str().unwrap().to_string();
        let other_bot = other["bot"].as_str().unwrap().to_string();
        let other_addr = other["address"].as_str().unwrap().to_string();
        let other_sid = other["session"].as_str().unwrap().to_string();

        let as_bot = ToolDoor::of(folder.path(), &made_sid);
        let as_other = ToolDoor::of(folder.path(), &other_sid);
        let (st, listed_tools) = as_bot.rpc("tools/list", Some(json!({})), Some(1), &[]);
        assert_eq!(st, 200, "{listed_tools}");
        let tool = listed_tools["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "bot").unwrap();
        let props: BTreeSet<&str> = tool["inputSchema"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(props, BTreeSet::from(["action", "dir", "query", "kind", "chat", "before", "text"]), "{}", tool["inputSchema"]);
        assert!(tool["inputSchema"]["properties"]["action"]["description"].as_str().unwrap().contains("memory|remember"));

        // no note yet: the tool says so in words that are no note, the op answers with an empty text, the list has no size
        let (err, text) = call_bot_tool(&as_bot, json!({"action": "memory"}));
        assert!(!err && text.starts_with("There is no note yet"), "{text}");
        let empty = bot_memory(&mut conn, &made_addr, json!({}));
        assert!(
            empty["text"] == "" && empty["bytes"] == 0 && empty["at"].is_null() && empty["pinned"] == true && empty["previous"] == false && empty["address"] == format!("{made_addr}/memory"),
            "{empty}"
        );
        let listed = bot_list(&mut conn);
        let items = listed["bots"].as_array().unwrap();
        assert_eq!(items.len(), 2, "{listed}");
        assert!(items.iter().all(|item| item.get("memory_bytes").is_none()), "{listed}");
        assert_eq!(assert_cli_json(&h.cli(&["bot", "memory", &made_addr]), 0)["bytes"], 0);

        // the Bot writes the note whole
        let (err, text) = call_bot_tool(&as_bot, json!({"action": "remember", "text": FIRST}));
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert!(!err && saved == json!({"saved": true, "changed": true, "bytes": FIRST.len(), "address": format!("{made_addr}/memory")}), "{text}");
        assert_eq!(call_bot_tool(&as_bot, json!({"action": "memory"})), (false, FIRST.to_string()));
        let got = bot_memory(&mut conn, &made_addr, json!({}));
        assert!(got["text"] == FIRST && got["bytes"] == FIRST.len() && got["pinned"] == true && got["previous"] == false, "{got}");
        assert!((got["at"].as_f64().unwrap() - now_secs()).abs() < 60.0, "{got}");
        assert_eq!(bot_memory(&mut conn, &format!("{made_addr}/memory"), json!({}))["text"], FIRST);
        assert_eq!(bot_memory(&mut conn, &made_bot, json!({}))["text"], FIRST);
        assert_eq!(bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"], "");
        let file = the_file(&folder, &made_bot, false);
        assert!(mode(&file) == 0o600 && mode(file.parent().unwrap()) == 0o700);
        let listed = bot_list(&mut conn);
        let by_bot = |id: &str| listed["bots"].as_array().unwrap().iter().find(|x| x["bot"] == id).unwrap();
        assert!(by_bot(&made_bot)["memory_bytes"] == FIRST.len() && by_bot(&other_bot).get("memory_bytes").is_none(), "{listed}");

        // the second note replaces the first whole and the first is kept as the version before; the same text again changes nothing
        let (err, text) = call_bot_tool(&as_bot, json!({"action": "remember", "text": SECOND}));
        assert!(!err && serde_json::from_str::<Value>(&text).unwrap()["changed"] == true, "{text}");
        assert!(bot_memory(&mut conn, &made_addr, json!({}))["text"] == SECOND && bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"] == FIRST);
        let (err, text) = call_bot_tool(&as_bot, json!({"action": "remember", "text": SECOND}));
        assert!(!err && serde_json::from_str::<Value>(&text).unwrap()["changed"] == false && bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"] == FIRST, "{text}");
        assert_eq!(std::fs::read_to_string(the_file(&folder, &made_bot, true)).unwrap(), FIRST);
        assert_eq!(std::fs::read_to_string(the_file(&folder, &made_bot, false)).unwrap(), SECOND);

        // what is refused leaves the note as it was, and the words say what to do
        let too_long = "x".repeat(65_537);
        for (args, why) in [
            (json!({"action": "remember"}), "bad_request"),
            (json!({"action": "remember", "text": "  \n"}), "empty"),
            (json!({"action": "remember", "text": "a\u{0000}b"}), "bad_text"),
            (json!({"action": "remember", "text": "a\u{001b}[31mb"}), "bad_text"),
            (json!({"action": "remember", "text": too_long}), "too_long"),
        ] {
            let (err, text) = call_bot_tool(&as_bot, args);
            assert!(err && text.contains(why), "{why}: {text}");
        }
        assert_eq!(call_bot_tool(&as_bot, json!({"action": "memory"})), (false, SECOND.to_string()));
        for (size, advised) in [(49_152usize, false), (49_153, true)] {
            let (err, text) = call_bot_tool(&as_bot, json!({"action": "remember", "text": "m".repeat(size)}));
            let parsed: Value = serde_json::from_str(&text).unwrap();
            assert!(!err && parsed.get("advice").is_some() == advised && parsed["bytes"] == size, "{text}");
        }
        let (err, text) = call_bot_tool(&as_bot, json!({"action": "remember", "text": "n".repeat(65_536)}));
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert!(!err && parsed.get("advice").is_some() && parsed["bytes"] == 65_536, "{text}");
        assert_eq!(bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"], "m".repeat(49_153));
        assert!(!call_bot_tool(&as_bot, json!({"action": "remember", "text": SECOND})).0);
        assert!(!call_bot_tool(&as_bot, json!({"action": "remember", "text": FIRST})).0);
        assert!(bot_memory(&mut conn, &made_addr, json!({}))["text"] == FIRST && bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"] == SECOND);

        // the other Bot has a note of its own; a session that is no Bot has none and cannot write one
        assert!(call_bot_tool(&as_other, json!({"action": "memory"})).1.starts_with("There is no note yet"));
        assert!(!call_bot_tool(&as_other, json!({"action": "remember", "text": "the note of beta\n"})).0);
        assert_eq!(call_bot_tool(&as_bot, json!({"action": "memory"})).1, FIRST);
        assert_eq!(call_bot_tool(&as_other, json!({"action": "memory"})).1, "the note of beta\n");
        assert_eq!(std::fs::read_to_string(the_file(&folder, &other_bot, false)).unwrap(), "the note of beta\n");
        let in_folder = new_of(&mut conn, "claude", json!({"cwd": &a}));
        bot_tool_is_unknown(&ToolDoor::of(folder.path(), &in_folder), json!({"action": "memory"}));
        let place = new_of(&mut conn, "claude", json!({}));
        let as_place = ToolDoor::of(folder.path(), &place);
        for args in [json!({"action": "memory"}), json!({"action": "remember", "text": "mine now"})] {
            let (err, text) = call_bot_tool(&as_place, args);
            assert!(err && text.contains("unknown_bot"), "{text}");
        }
        assert!(!folder.join(&format!("bot_memory/{place}.txt")).exists());

        // the person's reads via CLI and IPC
        let printed = h.cli(&["bot", "memory", &made_addr]);
        assert!(printed.status.code() == Some(0) && String::from_utf8_lossy(&printed.stdout) == FIRST);
        let printed = h.cli(&["bot", "memory", &format!("{made_addr}/memory"), "--previous"]);
        assert!(printed.status.code() == Some(0) && String::from_utf8_lossy(&printed.stdout) == SECOND);
        assert_eq!(assert_cli_json(&h.cli(&["bot", "memory", "lico://bot/000000000000"]), 2)["error"], "unknown_bot");
        assert_ne!(h.cli(&["bot", "memory"]).status.code(), Some(0));
        assert_ne!(h.cli(&["bot", "memory", &made_addr, "--other"]).status.code(), Some(0));
        assert_eq!(conn.refused(json!({"op": "bot.memory", "bot": "lico://bot/xyz"})), "bad_request");
        assert_eq!(conn.refused(json!({"op": "bot.memory", "bot": &made_addr, "text": "x"})), "bad_request");
        assert_eq!(conn.refused(json!({"op": "bot.memory", "bot": &made_addr, "previous": "yes"})), "bad_request");

        // a note stays when its Bot is let go and is read by its address; an address with no Bot and no note is unknown
        conn.ok(json!({"op": "bot.unpin", "bot": &other_addr}));
        let kept = bot_memory(&mut conn, &other_addr, json!({}));
        assert!(kept["ok"] == 1 && kept["text"] == "the note of beta\n" && kept["pinned"] == false, "{kept}");
        assert_eq!(conn.refused(json!({"op": "bot.memory", "bot": "lico://bot/000000000000/memory"})), "unknown_bot");
        say(&mut conn, &h.log, &made_sid, "hello");
        known(&folder, &made_sid); // written down: the next host needs it to bring the program back
        count = settled(&folder);
    }

    // a new host on the same folder: the note is there, and the program that is brought back is told how big it is and how old
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();
    let kept = bot_memory(&mut conn, &made_addr, json!({}));
    assert!(kept["ok"] == 1 && kept["text"] == FIRST, "{kept}");
    assert_eq!(bot_memory(&mut conn, &made_addr, json!({"previous": true}))["text"], SECOND);
    let restarted = wait_upto(Duration::from_secs(20), || {
        let all = starts(&folder);
        (all.len() > count).then(|| all.into_iter().last().unwrap())
    });
    let note = note_of(&restarted);
    assert!(
        note.contains(&format!("{made_addr}/memory")) && note.contains(&format!("the note is {} bytes, written ", FIRST.len())) && note.contains("action=\"remember\""),
        "{note}"
    );
}
