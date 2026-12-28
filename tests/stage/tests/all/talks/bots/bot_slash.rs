//! M25-P28c-3: the listener of slash commands, the host's part (`bot.refresh`, `lico bot refresh`, spacing, nested Bots, closed Bots, busy-Bot patience & drop).

use super::common::{assert_cli_json, bot_list, bot_refresh, folders, new_of, next_id, pin};
use lico_stage::{flows, host, lines, protocol, received, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

const BY_HAND: &str = ">> The person asked you to bring your note up to date now (lico bot refresh)";

fn is_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2] == b':' && b[3].is_ascii_digit() && b[4].is_ascii_digit()
}

fn is_head(line: &str) -> bool {
    line.strip_prefix(">> [from lico | ").and_then(|r| r.strip_suffix(" | note update]")).is_some_and(is_hhmm)
}

fn is_echo_head(line: &str) -> bool {
    line.strip_prefix("echo: [from lico | ").and_then(|r| r.strip_suffix(" | note update]")).is_some_and(is_hhmm)
}

fn slash_host(folder: &Folder, spacing_ms: u64, patience_ms: u64) -> Host {
    host(
        folder,
        Start::default()
            .args(flows::three_programs(folder, "yes"))
            .env("LICO_BOT_ASK_SPACING_MS", spacing_ms.to_string())
            .env("LICO_BOT_ASK_PATIENCE_MS", patience_ms.to_string()),
    )
}

fn says(conn: &mut Conn, log: &Path, sid: &str, text: &str, more: Value) {
    let mark = match text {
        "/compact" => Some("[compacted] "),
        "/clear" => Some("[session started] "),
        _ => None,
    };
    let count = |log: &Path| {
        let all = lines(log, sid);
        match mark {
            Some(m) => all.iter().filter(|l| l.starts_with(m)).count(),
            None => all.iter().filter(|l| l.as_str() == format!("echo: {text}")).count(),
        }
    };
    let before = count(log);
    let g = conn.session(sid)["generation"].as_i64().unwrap();
    let mut req = json!({"op": "input", "session": sid, "generation": g, "request_id": next_id("slash"), "text": text});
    for (k, v) in more.as_object().into_iter().flatten() {
        req[k] = v.clone();
    }
    let reply = conn.ok(req);
    assert_eq!(reply["duplicate"], false, "{reply}");
    wait_upto(Duration::from_secs(20), || (count(log) > before).then_some(()));
}

fn asks(log: &Path, sid: &str) -> Vec<String> {
    let found = lines(log, sid);
    found
        .iter()
        .enumerate()
        .filter(|&(at, line)| is_head(line) && at > 0 && found[at - 1] == "[host notice]" && at + 1 < found.len())
        .map(|(at, _)| found[at + 1].clone())
        .collect()
}

fn dropped(h: &Host) -> Vec<String> {
    h.errors().lines().filter(|l| l.contains("note update dropped")).map(str::to_string).collect()
}

fn make_png(w: u32, h: u32) -> Vec<u8> {
    let mut enc = lico_png::PngEncoder::new(Vec::new(), w, h).unwrap();
    let row = vec![0x42u8; (w as usize) * 3];
    for _ in 0..h {
        enc.push_row(&row).unwrap();
    }
    enc.finish().unwrap()
}

#[test]
fn a_command_in_a_folder_of_a_bot_asks_it_for_its_note_once_in_the_spacing_and_the_input_is_left_as_it_was() {
    let folder = Folder::new();
    let h = slash_host(&folder, 3000, 2000);
    let mut conn = h.conn();
    let mut fs = folders(&folder, &["alpha", "beta"]);
    let (a, b) = (fs.remove(0), fs.remove(0));
    let sub = a.join("sub");
    std::fs::create_dir(&sub).unwrap();
    let made = pin(&mut conn, &a, "claude", json!({}));
    let bot = made["session"].as_str().unwrap().to_string();
    let addr = made["address"].as_str().unwrap().to_string();
    let inside = new_of(&mut conn, "claude", json!({"cwd": &sub}));
    let outside = new_of(&mut conn, "claude", json!({"cwd": &b}));

    for text in ["hello there", "please run /compact now", "/etc/hosts", " /compact", "/Compact", "//compact", "/", "/compact.", "/a:b", "/컴팩트"] {
        says(&mut conn, &h.log, &inside, text, json!({}));
    }
    says(&mut conn, &h.log, &outside, "/compact", json!({}));
    says(&mut conn, &h.log, &bot, "/compact", json!({}));

    let slot = conn.ok(json!({"op": "picture.slot"}));
    let png = make_png(8, 8);
    OpenOptions::new().write(true).open(slot["path"].as_str().unwrap()).unwrap().write_all(&png).unwrap();
    says(&mut conn, &h.log, &inside, "/clear", json!({"attachment": &slot["name"]}));
    assert!(lines(&h.log, &inside).iter().any(|l| l.starts_with(">> [picture ") && l.ends_with("] /clear")));

    let first_at = Instant::now();
    let first = bot_refresh(&mut conn, &addr);
    assert!(first["asked"] == true && first["wait"] == 0 && first["bot"] == made["bot"] && first["address"] == addr, "{first}");
    let got = wait_upto(Duration::from_secs(20), || {
        let a = asks(&h.log, &bot);
        (!a.is_empty()).then_some(a)
    });
    assert!(got.len() == 1 && got[0].starts_with(BY_HAND), "{got:?}");

    let again = bot_refresh(&mut conn, &addr);
    assert!(again["asked"] == false && (1..=3).contains(&again["wait"].as_u64().unwrap_or(0)) && again["bot"] == made["bot"], "{again}");
    let said = assert_cli_json(&h.cli(&["bot", "refresh", &addr]), 0);
    assert!(said["asked"] == false && (1..=3).contains(&said["wait"].as_u64().unwrap_or(0)), "{said}");

    if let Some(rem) = Duration::from_millis(3200).checked_sub(first_at.elapsed()) {
        std::thread::sleep(rem);
    }
    says(&mut conn, &h.log, &inside, "/compact now", json!({}));
    let got = wait_upto(Duration::from_secs(20), || {
        let a = asks(&h.log, &bot);
        (a.len() == 2).then_some(a)
    });
    let expected_head = format!(">> The person ran /compact in session {inside} (claude, folder {}).", sub.display());
    for needed in [expected_head.as_str(), "action memory", "action remember", "do nothing else"] {
        assert!(got[1].contains(needed), "{needed} not in {}", got[1]);
    }
    assert!(lines(&h.log, &bot).iter().any(|l| is_echo_head(l)));

    says(&mut conn, &h.log, &inside, "/clear", json!({}));
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(asks(&h.log, &bot).len(), 2);
    let late = bot_refresh(&mut conn, &addr);
    assert!(late["asked"] == false && (1..=3).contains(&late["wait"].as_u64().unwrap_or(0)), "{late}");
    assert!(dropped(&h).is_empty());
}

#[test]
fn every_bot_whose_folder_holds_the_session_is_asked_and_a_bot_the_person_closed_or_a_bad_address_is_told() {
    let folder = Folder::new();
    let h = slash_host(&folder, 60_000, 5000);
    let mut conn = h.conn();
    let mut fs = folders(&folder, &["alpha", "gamma", "delta"]);
    let (a, c, d) = (fs.remove(0), fs.remove(0), fs.remove(0));
    let sub = a.join("sub");
    let deep = sub.join("deep");
    std::fs::create_dir_all(&deep).unwrap();
    let outer = pin(&mut conn, &a, "claude", json!({}));
    let inner = pin(&mut conn, &sub, "claude", json!({}));
    let apart = pin(&mut conn, &c, "claude", json!({}));
    let closed = pin(&mut conn, &d, "claude", json!({}));
    let in_deep = new_of(&mut conn, "claude", json!({"cwd": &deep}));

    let s_outer = outer["session"].as_str().unwrap();
    let s_inner = inner["session"].as_str().unwrap();
    let s_apart = apart["session"].as_str().unwrap();
    let s_closed = closed["session"].as_str().unwrap();

    says(&mut conn, &h.log, &in_deep, "/compact now", json!({}));
    let (ao, ai) = wait_upto(Duration::from_secs(20), || {
        let (o, i) = (asks(&h.log, s_outer), asks(&h.log, s_inner));
        (!o.is_empty() && !i.is_empty()).then_some((o, i))
    });
    let expected = format!(">> The person ran /compact in session {in_deep} (claude, folder {}).", deep.display());
    for found in [&ao, &ai] {
        assert!(found.len() == 1 && found[0].contains(&expected), "{found:?}");
    }
    assert_eq!(bot_refresh(&mut conn, outer["address"].as_str().unwrap())["asked"], false);
    assert_eq!(bot_refresh(&mut conn, inner["address"].as_str().unwrap())["asked"], false);

    says(&mut conn, &h.log, s_apart, "/compact", json!({}));
    assert_eq!(bot_refresh(&mut conn, apart["address"].as_str().unwrap())["asked"], true);
    wait_upto(Duration::from_secs(20), || (asks(&h.log, s_apart).len() == 1).then_some(()));
    assert!(asks(&h.log, s_apart)[0].starts_with(BY_HAND));

    says(&mut conn, &h.log, s_closed, "hello", json!({}));
    let g = conn.session(s_closed)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": s_closed, "generation": g}));
    let paused: Vec<bool> = bot_list(&mut conn)["bots"].as_array().unwrap().iter().filter(|x| x["bot"] == closed["bot"]).map(|x| x["paused"].as_bool().unwrap()).collect();
    assert_eq!(paused, [true]);
    assert_eq!(bot_refresh(&mut conn, closed["address"].as_str().unwrap())["error"], "session_disconnected");
    let in_d = new_of(&mut conn, "claude", json!({"cwd": &d}));
    says(&mut conn, &h.log, &in_d, "/compact", json!({}));

    assert_eq!(bot_refresh(&mut conn, "lico://bot/000000000000")["error"], "unknown_bot");
    for bad in ["nonsense", "lico://bot/ABCDEF123456", "lico://bot/00000000000", "lico://bot/000000000000/memory/x", ""] {
        assert_eq!(conn.refused(json!({"op": "bot.refresh", "bot": bad})), "bad_request", "{bad}");
    }
    for req in [json!({"op": "bot.refresh"}), json!({"op": "bot.refresh", "bot": 5}), json!({"op": "bot.refresh", "bot": "lico://bot/000000000000", "more": 1})] {
        assert!(!protocol::request(&req).is_empty(), "{req}");
    }
    assert_eq!(conn.refused(json!({"op": "bot.refresh"})), "bad_request");

    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!([asks(&h.log, s_outer).len(), asks(&h.log, s_inner).len(), asks(&h.log, s_apart).len(), asks(&h.log, s_closed).len()], [1, 1, 1, 0]);
    assert!(dropped(&h).is_empty());
}

#[test]
fn an_ask_waits_for_a_busy_bot_and_is_dropped_when_it_is_not_idle_in_time_and_the_turn_is_given_back() {
    let folder = Folder::new();
    let h = slash_host(&folder, 60_000, 2200);
    let mut conn = h.conn();
    let mut fs = folders(&folder, &["papa", "quebec"]);
    let (p, q) = (fs.remove(0), fs.remove(0));
    let (short, held) = (pin(&mut conn, &p, "claude", json!({})), pin(&mut conn, &q, "claude", json!({})));
    let (in_p, in_q) = (new_of(&mut conn, "claude", json!({"cwd": &p})), new_of(&mut conn, "claude", json!({"cwd": &q})));
    let s_short = short["session"].as_str().unwrap();
    let s_held = held["session"].as_str().unwrap();

    for (sid, text) in [(s_short, "quiet:15"), (s_held, "stall")] {
        let g = conn.session(sid)["generation"].as_i64().unwrap();
        conn.ok(json!({"op": "input", "session": sid, "generation": g, "request_id": next_id("turn"), "text": text}));
    }
    wait_upto(Duration::from_secs(20), || (conn.session(s_held)["activity"] == "working").then_some(()));
    says(&mut conn, &h.log, &in_p, "/compact", json!({}));
    says(&mut conn, &h.log, &in_q, "/compact", json!({}));

    let got = wait_upto(Duration::from_secs(20), || {
        let a = asks(&h.log, s_short);
        (!a.is_empty()).then_some(a)
    });
    let found = lines(&h.log, s_short);
    assert!(got.len() == 1 && got[0].contains(&format!("The person ran /compact in session {in_p}")), "{got:?}");
    let done_pos = found.iter().position(|l| l == "[turn completed]").unwrap();
    let head_pos = found.iter().position(|l| is_head(l)).unwrap();
    assert!(done_pos < head_pos, "after the turn it was busy with");

    wait_upto(Duration::from_secs(20), || (dropped(&h).len() == 1).then_some(()));
    let expected_suffix = format!("bot={} cause=the program was not idle in time", held["bot"].as_str().unwrap());
    assert!(dropped(&h)[0].ends_with(&expected_suffix), "{:?}", dropped(&h));
    std::fs::write(format!("{}.end", received(&folder, "claude").display()), "").unwrap();
    wait_upto(Duration::from_secs(20), || (conn.session(s_held)["activity"] == "idle").then_some(()));
    std::thread::sleep(Duration::from_millis(1200));
    assert!(asks(&h.log, s_held).is_empty(), "a dropped ask is never sent later");

    assert_eq!(bot_refresh(&mut conn, held["address"].as_str().unwrap())["asked"], true);
    wait_upto(Duration::from_secs(20), || (asks(&h.log, s_held).len() == 1).then_some(()));
    assert!(asks(&h.log, s_held)[0].starts_with(BY_HAND));
    assert_eq!(bot_refresh(&mut conn, short["address"].as_str().unwrap())["asked"], false);
    assert_eq!(dropped(&h).len(), 1);
}
