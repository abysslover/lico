//! M25-P28a: a pinned Bot, the host's part. A Bot is the session of one work directory, with an address of its own (`lico://bot/<12 hex>`), kept alive by the host and never closed by the memory
//! guard. Tried with the doubles of the programs, never the real ones.

use super::common::{assert_cli_json, bot_host, bot_list, canonical, folders, lose_program, mode, next_id, pin, say, valid_address};
use lico_stage::{flows, host, lines, protocol, registered, wait_until, wait_upto, Folder, Start};
use serde_json::{json, Value};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::time::Duration;

#[test]
fn a_pin_makes_one_bot_for_a_folder_with_an_address_of_its_own_and_a_second_pin_is_refused() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = flows::host_of_three(&folder, "yes");
    let mut conn = h.conn();

    let first = pin(&mut conn, &a, "claude", json!({}));
    assert_eq!(first["ok"], 1, "{first}");
    let first_sid = first["session"].as_str().unwrap().to_string();
    let first_bot = first["bot"].as_str().unwrap().to_string();
    let seen = conn.session(&first_sid);
    assert!(
        seen["bot"] == first_bot && seen["cwd"] == canonical(&a) && seen["mode"] == "default" && seen["name"] == "Bot" && seen["provider"] == "claude" && seen["state"] == "running",
        "{seen}"
    );
    assert!(seen.get("bot_dir_missing").is_none());

    // one for each directory: the same folder again, by a link to it as well, is refused whatever the program
    let link = folder.join("link");
    symlink(&a, &link).unwrap();
    for (dir, kind) in [(&a, "claude"), (&a, "codex"), (&link, "codex")] {
        let again = pin(&mut conn, dir, kind, json!({}));
        assert!(again["ok"] == 0 && again["error"] == "bot_exists", "{again}");
    }
    let other = pin(&mut conn, &b, "codex", json!({}));
    assert!(other["ok"] == 1 && other["bot"] != first_bot, "{other}");
    let other_bot = other["bot"].as_str().unwrap().to_string();

    let listed = bot_list(&mut conn);
    let summary: Vec<_> = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["bot"].as_str().unwrap().to_string(),
                x["dir"].as_str().unwrap().to_string(),
                x["program"].as_str().unwrap().to_string(),
                x["state"].as_str().unwrap().to_string(),
                x["paused"].as_bool().unwrap(),
                x["dir_missing"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (first_bot.clone(), canonical(&a), "claude".into(), "running".into(), false, false),
            (other_bot.clone(), canonical(&b), "codex".into(), "running".into(), false, false),
        ]
    );
    assert_eq!(mode(&folder.join("bots.json")), 0o600);

    // what is refused, and why
    let refused = [
        (json!({"op": "bot.pin", "dir": "relative", "kind": "claude"}), "folder_not_absolute"),
        (json!({"op": "bot.pin", "dir": a.join("nope"), "kind": "claude"}), "folder_missing"),
        (json!({"op": "bot.pin", "dir": &a, "kind": "terminal"}), "bad_request"),
        (json!({"op": "bot.pin", "dir": &a, "kind": "claude", "stray": 1}), "bad_request"),
    ];
    for (req, error) in refused {
        assert_eq!(conn.refused(req), error);
    }
    assert_eq!(conn.refused(json!({"op": "bot.unpin", "bot": "lico://bot/000000000000"})), "unknown_bot");
    let upper = first_bot.to_uppercase();
    for bad in ["", "lico://bot/xyz", "lico://bots/", "lico://bots/a/../b", upper.as_str()] {
        assert_eq!(conn.refused(json!({"op": "bot.unpin", "bot": bad})), "bad_request", "{bad}");
    }

    // the place is the address the person sees (M27-P04)
    assert_eq!(conn.refused(json!({"op": "bot.unpin", "bot": format!("lico://bots/{first_bot}")})), "unknown_bot");
    let listed_now = bot_list(&mut conn)["bots"].as_array().unwrap().iter().find(|x| x["bot"] == first_bot).cloned().unwrap();
    let place = listed_now["place"].as_str().unwrap().to_string();
    assert!(place == format!("lico://bots{}", canonical(&a)) && !place.contains(&first_bot), "{listed_now}");
    assert_eq!(conn.refused(json!({"op": "bot.memory", "bot": &place})), "bad_request");

    // unpin by the place and by the bare id; the session stays, an ordinary one; re-pin gets a fresh address
    let gone = conn.ok(json!({"op": "bot.unpin", "bot": &place}));
    assert!(gone["session"] == first_sid && protocol::reply("bot.unpin", &gone).is_empty(), "{gone}");
    let after_unpin = conn.session(&first_sid);
    assert!(after_unpin.get("bot").is_none() && after_unpin["state"] == "running");
    let again = pin(&mut conn, &a, "agy", json!({}));
    assert!(again["ok"] == 1 && again["bot"] != first_bot && again["bot"] != other_bot, "{again}");
    conn.ok(json!({"op": "bot.unpin", "bot": &other_bot}));
    let remaining: Vec<_> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["bot"].clone()).collect();
    assert_eq!(remaining, [again["bot"].clone()]);

    // a record that cannot be read is said, never written over, and no session is made for it
    let rec = folder.join("bots.json");
    std::fs::write(&rec, "{not a record").unwrap();
    let before = conn.call(json!({"op": "status"}))["sessions"].as_array().unwrap().len();
    assert_eq!(conn.refused(json!({"op": "bot.pin", "dir": &b, "kind": "claude"})), "settings_failed");
    assert_eq!(conn.refused(json!({"op": "bot.list"})), "settings_failed");
    assert_eq!(std::fs::read_to_string(&rec).unwrap(), "{not a record");
    assert_eq!(conn.call(json!({"op": "status"}))["sessions"].as_array().unwrap().len(), before);
}

#[test]
fn a_lost_program_is_brought_back_and_a_second_loss_waits_before_the_next_try() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let h = bot_host(&folder, 2500);
    let mut conn = h.conn();

    let bot = pin(&mut conn, &a, "claude", json!({}));
    let sid = bot["session"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let first = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &sid, "generation": first, "request_id": next_id("s"), "text": "stall"}));
    wait_until(|| conn.session(&sid)["activity"] == "working");
    conn.ok(json!({"op": "input", "session": &sid, "generation": first, "request_id": next_id("w"), "text": "and this too"}));
    lose_program(&mut conn, &sid);
    let back = wait_upto(Duration::from_secs(15), || {
        let s = conn.session(&sid);
        (s["state"] == "running" && s["generation"].as_i64() > Some(first)).then_some(s)
    });
    assert_eq!(back["bot"], bot["bot"]);
    wait_upto(Duration::from_secs(15), || lines(&h.log, &sid).iter().any(|l| l.contains("echo: and this too")).then_some(()));

    // lost again at once: the wait for the second try is 2.5 seconds here, then it comes back
    lose_program(&mut conn, &sid);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(conn.session(&sid)["state"], "disconnected", "a second loss within the wait is not made good at once");
    wait_upto(Duration::from_secs(15), || {
        let s = conn.session(&sid);
        (s["state"] == "running" && s["generation"].as_i64() > back["generation"].as_i64()).then_some(())
    });
}

#[test]
fn a_restart_of_the_host_brings_a_bot_back_and_leaves_alone_what_the_person_closed() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta", "gamma"]);
    let (a, b, c) = (fs.remove(0), fs.remove(0), fs.remove(0));

    let (bot_a_id, bot_a_sid, bot_b_sid, ordinary);
    {
        let h = bot_host(&folder, 2500);
        let mut conn = h.conn();
        let ba = pin(&mut conn, &a, "claude", json!({}));
        let bb = pin(&mut conn, &b, "claude", json!({}));
        bot_a_id = ba["bot"].as_str().unwrap().to_string();
        bot_a_sid = ba["session"].as_str().unwrap().to_string();
        bot_b_sid = bb["session"].as_str().unwrap().to_string();
        ordinary = conn.ok(json!({"op": "session.create", "kind": "claude", "cwd": &c}))["session"].as_str().unwrap().to_string();
        say(&mut conn, &h.log, &bot_a_sid, "hello a");
        say(&mut conn, &h.log, &bot_b_sid, "hello b");
        say(&mut conn, &h.log, &ordinary, "hello c");
        for sid in [&bot_b_sid, &ordinary] {
            let generation = conn.session(sid)["generation"].as_i64().unwrap();
            conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
        }
        let paused: Vec<bool> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["paused"].as_bool().unwrap()).collect();
        assert_eq!(paused, [false, true]);
        wait_upto(Duration::from_secs(10), || {
            [&bot_a_sid, &bot_b_sid, &ordinary]
                .iter()
                .all(|s| registered(&folder, s.as_str()).and_then(|r| r["provider_session"].as_str().map(|v| !v.is_empty())).unwrap_or(false))
                .then_some(())
        });
    }

    let h = bot_host(&folder, 2500);
    let mut conn = h.conn();
    wait_upto(Duration::from_secs(15), || (conn.session(&bot_a_sid)["state"] == "running").then_some(()));
    assert_eq!(conn.session(&bot_a_sid)["bot"], bot_a_id);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(conn.session(&bot_b_sid)["state"], "disconnected");
    assert_eq!(conn.session(&ordinary)["state"], "disconnected");
}

#[test]
fn a_bot_the_person_brought_back_is_kept_alive_again_and_a_deleted_one_is_gone() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let h = bot_host(&folder, 2500);
    let mut conn = h.conn();

    let keep = pin(&mut conn, &a, "claude", json!({}));
    let made = pin(&mut conn, &b, "claude", json!({}));
    let sid = made["session"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    let paused: Vec<bool> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["paused"].as_bool().unwrap()).collect();
    assert_eq!(paused, [false, true]);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(conn.session(&sid)["state"], "disconnected", "closed by the person: the host leaves it");

    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    let back = conn.ok(json!({"op": "session.resume", "session": &sid, "generation": g}));
    let paused: Vec<bool> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["paused"].as_bool().unwrap()).collect();
    assert_eq!(paused, [false, false]);
    lose_program(&mut conn, &sid);
    wait_upto(Duration::from_secs(15), || {
        let s = conn.session(&sid);
        (s["state"] == "running" && s["generation"].as_i64() > back["generation"].as_i64()).then_some(())
    });

    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.purge", "session": &sid, "generation": g}));
    let bots: Vec<Value> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().map(|x| x["bot"].clone()).collect();
    assert_eq!(bots, [keep["bot"].clone()]);
}

#[test]
fn a_folder_that_is_gone_leaves_the_bot_and_its_address_and_says_so_and_the_host_does_not_resume_it() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let a_canon = canonical(&a);
    let h = bot_host(&folder, 3000);
    let mut conn = h.conn();

    let made = pin(&mut conn, &a, "claude", json!({}));
    let sid = made["session"].as_str().unwrap().to_string();
    say(&mut conn, &h.log, &sid, "hello");
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    wait_upto(Duration::from_secs(15), || (conn.session(&sid)["state"] == "disconnected").then_some(())); // (its program may still be ending)
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.resume", "session": &sid, "generation": g}));

    let moved = folder.join("moved");
    std::fs::rename(&a, &moved).unwrap();
    lose_program(&mut conn, &sid);
    wait_upto(Duration::from_secs(15), || (conn.session(&sid)["state"] == "disconnected").then_some(()));
    let seen = conn.session(&sid);
    assert!(seen["bot"] == made["bot"] && seen["bot_dir_missing"] == true, "{seen}");
    let listed = bot_list(&mut conn)["bots"][0].clone();
    assert!(listed["bot"] == made["bot"] && listed["dir"] == a_canon && listed["dir_missing"] == true && listed["paused"] == false, "{listed}");
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(conn.session(&sid)["state"], "disconnected", "its program would run in nothing: the host does not try");

    std::fs::rename(&moved, &a).unwrap();
    let back = wait_upto(Duration::from_secs(5), || {
        let s = conn.session(&sid);
        (s["state"] == "running").then_some(s)
    });
    assert!(back.get("bot_dir_missing").is_none() && back["bot"] == made["bot"], "{back}");
}

#[test]
fn the_guard_closes_an_ordinary_red_session_and_leaves_a_pinned_bot_alone() {
    let folder = Folder::new();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let setting = folder.join("memory.json");
    std::fs::write(&setting, r#"{"warn_mb": 40, "limit_mb": 60, "auto_close": true}"#).unwrap();
    std::fs::set_permissions(&setting, std::fs::Permissions::from_mode(0o600)).unwrap();

    let h = host(
        &folder,
        Start::default()
            .args(flows::three_programs(&folder, "yes"))
            .env("LICO_GUARD_TYPING_QUIET_MS", "1000")
            .env("LICO_MEMORY_EVERY_MS", "250"),
    );
    let mut conn = h.conn();
    let bot = pin(&mut conn, &a, "claude", json!({}));
    let bot_sid = bot["session"].as_str().unwrap().to_string();
    let ordinary = conn.ok(json!({"op": "session.create", "kind": "claude", "cwd": &b}))["session"].as_str().unwrap().to_string();
    let before_bot = conn.session(&bot_sid)["generation"].as_i64().unwrap();
    let before_ord = conn.session(&ordinary)["generation"].as_i64().unwrap();
    for (sid, g) in [(&bot_sid, before_bot), (&ordinary, before_ord)] {
        conn.ok(json!({"op": "input", "session": sid, "generation": g, "request_id": format!("hold-{}", &sid[sid.len() - 4..]), "text": "hold:70:0:0"}));
    }
    wait_upto(Duration::from_secs(60), || (conn.session(&ordinary)["generation"].as_i64() > Some(before_ord)).then_some(()));
    for _ in 0..8 {
        let seen = conn.session(&bot_sid);
        assert!(seen["state"] == "running" && seen["generation"].as_i64() == Some(before_bot) && seen.get("closed_by").is_none(), "{seen}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
fn the_command_line_pins_lists_and_unpins() {
    let folder = Folder::new();
    let a = folders(&folder, &["alpha"]).remove(0);
    let h = flows::host_of_three(&folder, "yes");

    let made = h.cli(&["bot", "pin", a.to_str().unwrap(), "--program", "claude"]);
    let reply = assert_cli_json(&made, 0);
    let addr = reply["address"].as_str().unwrap().to_string();
    assert!(valid_address(&addr) && reply["dir"] == canonical(&a), "{reply}");

    let listed = assert_cli_json(&h.cli(&["bot", "list"]), 0);
    let addrs: Vec<&str> = listed["bots"].as_array().unwrap().iter().map(|x| x["address"].as_str().unwrap()).collect();
    assert_eq!(addrs, [addr.as_str()]);

    assert_eq!(h.cli(&["bot", "pin", a.to_str().unwrap(), "--program", "codex"]).status.code(), Some(2));
    assert_eq!(h.cli(&["bot", "pin", a.to_str().unwrap()]).status.code(), Some(1), "a pin without the program is a usage error");
    assert_eq!(h.cli(&["bot", "unpin", &addr]).status.code(), Some(0));
    let empty = assert_cli_json(&h.cli(&["bot", "list"]), 0);
    assert_eq!(empty["bots"], json!([]));
}
