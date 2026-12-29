//! A Chats card shows the state of its chat as a picture at the right end of its line: a disc when open (green, orange from warning, red from limit), a ring when its tab is closed,
//! none when not open; hover boxes show what was said last and memory/context details; right-click archives (read-only) and restores.

use lico_stage::{accounts, centre, claude_args, lines, new_session, protocol, seeds, wait_for, wait_until, wait_upto, Conn, Desk, Window};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::talks::common::{path, place};

const OLD: &str = "c1111111-aaaa-4bbb-8ccc-000000000001";
const SAID: &str = "the reply that was given long ago";

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn rect4(v: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| v[i].as_f64().unwrap_or_else(|| panic!("bad rect: {v}")))
}

fn begin(conn: &mut Conn, sid: &str, generation: i64, text: &str, rid: &str) {
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": rid, "text": text}));
}

fn shot(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M22_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(name));
    }
}

fn local_day_label(spoken: u64, now: u64) -> String {
    let mut s_tm: libc::tm = unsafe { std::mem::zeroed() };
    let mut n_tm: libc::tm = unsafe { std::mem::zeroed() };
    let (s_t, n_t) = (spoken as libc::time_t, now as libc::time_t);
    unsafe {
        assert!(!libc::localtime_r(&s_t, &mut s_tm).is_null());
        assert!(!libc::localtime_r(&n_t, &mut n_tm).is_null());
    }
    if s_tm.tm_year == n_tm.tm_year {
        format!("{:02}-{:02}", s_tm.tm_mon + 1, s_tm.tm_mday)
    } else {
        format!("{}-{:02}", s_tm.tm_year + 1900, s_tm.tm_mon + 1)
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn has_open_mib_high(hint: &str) -> bool {
    let Some((_, rest)) = hint.split_once("open, ") else { return false };
    let Some((num, _)) = rest.split_once(" MiB, memory high") else { return false };
    is_digits(num)
}

fn is_memory_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Memory ") else { return false };
    let Some((mb, rest)) = rest.split_once(" MiB, ") else { return false };
    let Some(procs) = rest.strip_suffix(" processes") else { return false };
    is_digits(mb) && is_digits(procs)
}

fn has_largest_over_60(line: &str) -> bool {
    let Some((_, rest)) = line.split_once("Largest process ") else { return false };
    let Some((mb, _)) = rest.split_once(" MiB, over your limit of 60 MiB") else { return false };
    is_digits(mb)
}

struct Made {
    heavy: String,
    shut: String,
}

fn run(mib: u64, check: impl FnOnce(&Window, &mut Conn, &Made)) {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj-card");
    let logs = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), logs.clone().into()]);
    desk.set("LANG", "C.UTF-8").set("LICO_MEMORY_EVERY_MS", "500");
    desk.host(0, &args);

    let mut conn = desk.conn();
    let work = accounts::account(&mut conn, "claude", "ClaudeWork");
    let (heavy, heavy_gen) = new_session(&mut conn, "claude", json!({"account": work, "mode": "auto", "cwd": proj, "name": "Heavy"}));
    let (shut, shut_gen) = new_session(&mut conn, "claude", json!({"account": work, "mode": "auto", "cwd": proj, "name": "Shut"}));
    begin(&mut conn, &shut, shut_gen, "initial turn", "r-init");
    wait_until(|| lines(&logs, &shut).iter().any(|l| l.contains("[turn completed]")));
    conn.ok(json!({"op": "session.close", "session": shut, "generation": shut_gen}));
    wait_until(|| conn.session(&shut)["state"] == "disconnected");

    std::fs::create_dir_all(desk.state()).unwrap();
    let setting = desk.state().join("memory.json");
    std::fs::write(&setting, r#"{"warn_mb": 40, "limit_mb": 60}"#).unwrap();
    std::fs::set_permissions(&setting, std::fs::Permissions::from_mode(0o600)).unwrap();

    let w = desk.open();
    w.send("load");
    w.until(|u| u["sidebar"]["shown"] == true);
    if mib > 0 {
        begin(&mut conn, &heavy, heavy_gen, &format!("hold:{mib}:0:0"), "r-hold");
        wait_upto(Duration::from_secs(30), || {
            let m = conn.session(&heavy)["memory"].clone();
            (m["max_rss_kb"].as_u64().unwrap_or(0) >= mib * 1024).then_some(m)
        });
    }
    let tab_rect = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&tab_rect));
    check(&w, &mut conn, &Made { heavy, shut });
}

fn card_of(w: &Window, sid: &str, memory: Option<&str>) -> Value {
    wait_upto(Duration::from_secs(40), || {
        let s = w.ui()["sidebar"].clone();
        if s["chats_loading"] != false {
            return None;
        }
        let card = s["chats_entries"].as_array()?.iter().find(|e| e["open_session"] == sid)?.clone();
        memory.is_none_or(|m| card["memory"] == m).then_some(card)
    })
}

fn shown_card(w: &Window, session: &str) -> Value {
    wait_for(|| {
        w.ui()["sidebar"]["chats_entries"]
            .as_array()?
            .iter()
            .find(|c| c["provider_session"] == session || c["open_session"] == session)
            .cloned()
    })
}

fn pick_line(w: &Window, session: &str, line: &str) {
    let rect = shown_card(w, session)["rect"].clone();
    w.clicks(centre(&rect), 3, 1);
    let items = wait_for(|| {
        let m = w.ui()["chatmenu"].clone();
        let arr = m["items"].as_array()?;
        (m["open"] == true && !arr.is_empty() && arr[0]["rect"].is_array()).then(|| arr.clone())
    });
    let item = items.iter().find(|i| i["label"].as_str().is_some_and(|l| l.starts_with(line))).unwrap_or_else(|| panic!("no item {line:?} in {items:?}"));
    w.click(centre(&item["rect"]));
}

#[test]
fn an_open_chat_is_a_green_disc_a_closed_one_a_ring_and_the_card_has_a_picture_a_time_and_no_word_of_state() {
    run(0, |w, conn, made| {
        let card = card_of(w, &made.heavy, Some("ok"));
        assert_eq!((card["state"].as_str(), card["icon"].as_str(), card["memory"].as_str()), (Some("open"), Some("claude"), Some("ok")), "{card}");
        let age = card["age"].as_str().unwrap_or("");
        assert!(matches!(age, "now" | "0m" | "1m" | "2m" | "3m" | "4m") && card["age_class"] == "fresh", "{card}");
        let gone = card_of(w, &made.shut, None);
        assert!(gone["state"] == "closed" && gone.get("memory") == Some(&Value::Null), "{gone}");

        let (r, ic, ti, tm, gl) = (rect4(&card["rect"]), rect4(&card["icon_rect"]), rect4(&card["title_rect"]), rect4(&card["time_rect"]), rect4(&card["glyph_rect"]));
        assert!(ic[2] <= ti[0] && ti[2] <= gl[0] && gl[2] <= tm[0] && ti[1] == tm[1] && (r[3] - r[1]) < 1.5 * (ti[3] - ti[1]), "{card}");
        for p in [ic, ti, tm, gl] {
            assert!(r[0] <= p[0] && p[2] <= r[2] && r[1] <= p[1] && p[3] <= r[3], "{card}");
        }

        let text = format!("{} {}", card["title_shown"].as_str().unwrap_or(""), age);
        for forbidden in ["[open]", "[closed]", "[ended]", "[elsewhere]", "written"] {
            assert!(!text.contains(forbidden), "{text}");
        }
        assert!(!text.starts_with("C/") && !text.starts_with("X/") && !text.contains(" C/") && !text.contains(" X/"), "{text}");
        shot(w, "1_green_disc_and_ring.png");

        for (language, you) in [("en", "You: "), ("ko", "나: ")] {
            conn.ok(json!({"op": "settings.set", "language": language}));
            let tab_rect = w.ui()["sidebar"]["chats_tab_rect"].clone();
            w.point(centre(&tab_rect));
            let shut_title = card_of(w, &made.shut, None)["title_rect"].clone();
            w.point(centre(&shut_title));
            let wanted = format!("{you}initial turn");
            let tip = wait_for(|| {
                let t = w.ui()["tip"].clone();
                let ls = t["lines"].as_array()?;
                ls.iter().any(|l| l.as_str() == Some(wanted.as_str())).then_some(t)
            });
            let tip_lines: Vec<&str> = tip["lines"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
            assert!(tip_lines.iter().any(|l| l.starts_with("Claude: ")) && tip["rect"][0].as_f64().unwrap() >= r[2], "{tip}");
            shot(w, &format!("1_said_last_{language}.png"));
        }
    });
}

#[test]
fn the_disc_turns_orange_from_the_warning_level_and_the_hint_row_says_how_much_it_holds() {
    // lico-stand-in baseline is ~4 MiB; holding 45 MiB lands safely between warn_mb (40) and limit_mb (60).
    run(45, |w, _conn, made| {
        let card = card_of(w, &made.heavy, Some("orange"));
        assert_eq!((card["state"].as_str(), card["memory"].as_str()), (Some("open"), Some("orange")), "{card}");
        w.point(centre(&card["rect"]));
        let hint = wait_for(|| {
            let h = w.ui()["hint"].as_str()?.to_string();
            h.contains("memory high").then_some(h)
        });
        assert!(has_open_mib_high(&hint) && hint.contains("proj-card"), "{hint}");
        shot(w, "2_orange_disc.png");
    });
}

#[test]
fn the_disc_turns_red_from_the_limit_and_the_card_follows_the_tab_list_not_a_second_reading() {
    // Holding 70 MiB lands safely over limit_mb (60), matching window/sessions/memory_guard.rs.
    run(70, |w, conn, made| {
        let card = card_of(w, &made.heavy, Some("red"));
        assert_eq!((card["state"].as_str(), card["memory"].as_str()), (Some("open"), Some("red")), "{card}");
        let tab = wait_for(|| w.ui()["tabs"]["items"].as_array()?.iter().find(|t| t["session"] == made.heavy).cloned());
        assert!(tab.is_object(), "the tab of the same session is in the tab list");
        w.point(centre(&card["rect"]));
        let hint = wait_for(|| {
            let h = w.ui()["hint"].as_str()?.to_string();
            h.contains("over the limit").then_some(h)
        });
        assert!(hint.contains("memory over the limit"), "{hint}");
        shot(w, "3_red_disc.png");

        let card_right = card["rect"][2].as_f64().unwrap();
        for part in ["glyph_rect", "context_rect"] {
            // the square is drawn once the program said how much it holds; the disc always is
            if rect4(&card[part])[2] == 0.0 {
                assert_eq!(part, "context_rect", "{card}");
                continue;
            }
            w.point(centre(&card[part]));
            let tip = wait_for(|| {
                let t = w.ui()["tip"].clone();
                t["rect"].is_array().then_some(t)
            });
            let ls: Vec<&str> = tip["lines"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
            assert!(ls.len() >= 2 && is_memory_line(ls[0]) && has_largest_over_60(ls[1]) && ls.last().unwrap().starts_with("Context "), "{tip}");
            assert!(tip["rect"][0].as_f64().unwrap() >= card_right, "{tip} vs {}", card["rect"]);
            shot(w, &format!("4_box_{part}.png"));
        }

        w.point(w.tool_button("words"));
        let tip = wait_for(|| {
            let t = w.ui()["tip"].clone();
            (t["lines"].as_array()?.first().and_then(Value::as_str) == Some("Search words")).then_some(t)
        });
        assert_eq!(tip["lines"][1], "Find what was said in any conversation", "{tip}");
        shot(w, "5_box_of_an_icon.png");

        conn.ok(json!({"op": "settings.set", "language": "ko"}));
        w.point(centre(&card["glyph_rect"]));
        let tip = wait_for(|| {
            let t = w.ui()["tip"].clone();
            t["lines"].as_array()?.first()?.as_str()?.contains("메모리").then_some(t)
        });
        assert!(tip["lines"].as_array().unwrap().last().unwrap().as_str().unwrap_or("").contains("컨텍스트"), "{tip}");
        shot(w, "6_box_in_korean.png");
    });
}

#[test]
fn a_chat_is_put_away_from_its_card_opened_only_to_be_read_and_taken_out_again() {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj");
    let logs = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), logs.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "claude", "Work");
    let now = now_secs();
    let spoken = now - 3 * 86_400;
    let home = desk.state().join("accounts").join(&acc).join("claude");
    let record_path = seeds::claude(&home, "p", OLD, path(&proj), "An old question", SAID, spoken);
    let (here, gen) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "here", "cwd": proj}));
    begin(&mut conn, &here, gen, "a word", "q1");
    wait_until(|| conn.session(&here)["activity"] == "idle" && lines(&logs, &here).iter().any(|l| l.contains("[turn completed]")));

    let w = desk.open();
    w.send("load");
    let chats_tab = wait_for(|| {
        let r = w.ui()["sidebar"]["chats_tab_rect"].clone();
        r.is_array().then_some(r)
    });
    w.click(centre(&chats_tab));
    assert_eq!(shown_card(&w, OLD)["age"], "3d");
    assert_eq!(shown_card(&w, OLD)["archived"], false);

    // a conversation of no tab: put away, and a click shows what was said and starts nothing
    pick_line(&w, OLD, "Archive (read only)");
    let card = wait_for(|| {
        let c = shown_card(&w, OLD);
        (c["archived"] == true).then_some(c)
    });
    let day = local_day_label(spoken, now);
    assert_eq!(card["age"], day, "{card}");
    {
        let mut f = std::fs::OpenOptions::new().append(true).open(&record_path).unwrap();
        writeln!(f, r#"{{"type":"cost-state","totalCostUSD":1}}"#).unwrap();
    }
    let listed_old = conn.ok(json!({"op": "session.chats", "all": true}))["items"].as_array().unwrap().iter().find(|i| i["provider_session"] == OLD).unwrap().clone();
    assert_eq!(listed_old["updated_at"].as_u64(), Some(spoken), "{listed_old}");
    shot(&w, "archived_card.png");

    w.click(centre(&card["rect"]));
    let u = w.until(|x| x["screen"].as_array().is_some_and(|rows| rows.iter().any(|r| r.as_str().is_some_and(|s| s.contains(SAID)))));
    let sid = u["selected"].as_str().unwrap().to_string();
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["archived"] == true, "{entry}");
    w.until(|x| x["header"].as_str().is_some_and(|h| h.contains("읽기 전용 (보관됨)")));
    shot(&w, "archived_open.png");

    w.keys(&["h", "i", "Return"]);
    assert_eq!(w.ui()["editor"]["text"], "");
    assert_eq!(conn.session(&sid)["state"], "disconnected");
    let s_gen = entry["generation"].as_i64().unwrap();
    assert_eq!(conn.refused(json!({"op": "input", "session": sid, "generation": s_gen, "request_id": "r1", "text": "hi"})), "session_disconnected");
    assert_eq!(conn.refused(json!({"op": "session.resume", "session": sid, "generation": s_gen})), "archived");
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude", "mode": "auto", "cwd": proj, "resume_id": OLD, "account": entry["account"]})), "archived");
    assert_eq!(shown_card(&w, OLD)["age"], day, "looking at it does not make it new");

    // a conversation whose program runs: the line says that it ends, and its tab goes
    pick_line(&w, &here, "Archive (ends its program)");
    wait_until(|| {
        let s = conn.session(&here);
        s["archived"] == true && s["state"] == "disconnected"
    });
    let here_arch = wait_for(|| {
        let c = shown_card(&w, &here);
        (c["archived"] == true).then_some(c)
    });
    w.click(centre(&here_arch["rect"]));
    w.until(|x| x["selected"] == here);
    assert_eq!(conn.session(&here)["state"], "disconnected", "a click by mistake starts nothing");

    // taken out: a click goes on with it as before
    pick_line(&w, &here, "Take out");
    wait_until(|| shown_card(&w, &here)["archived"] == false);
    w.click(centre(&shown_card(&w, &here)["rect"]));
    wait_until(|| conn.session(&here)["state"] == "running");
    assert!(conn.session(&here).get("archived").is_none());

    let listed = conn.ok(json!({"op": "session.chats", "all": true, "query": "archived"}));
    let archived_ids: Vec<&str> = listed["items"].as_array().unwrap().iter().filter_map(|i| i["provider_session"].as_str()).collect();
    assert_eq!(archived_ids, [OLD], "{listed}");

    let said = conn.ok(json!({"op": "session.archive", "provider": "claude", "provider_session": OLD, "archived": true}));
    assert_eq!(protocol::reply("session.archive", &said), [""; 0], "{said}");
    let bad = conn.call(json!({"op": "session.archive", "provider": "claude", "provider_session": "../x", "archived": true}));
    assert_eq!(bad["ok"], 0, "{bad}");
}

#[test]
fn a_busy_chat_refuses_archive_without_force_confirms_in_gui_and_stops_cleanly_with_force() {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj-busy-archive");
    let logs = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), logs.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "claude", "Work");

    // 1. Direct IPC: busy session refuses without force, stops cleanly with force: true.
    let (api_sid, api_gen) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "api-busy", "cwd": proj}));
    begin(&mut conn, &api_sid, api_gen, "hello", "r-init-1");
    wait_until(|| conn.session(&api_sid)["activity"] == "idle" && lines(&logs, &api_sid).iter().any(|l| l.contains("[turn completed]")));
    let api_conv = conn.ok(json!({"op": "session.chats", "all": true}))["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["open_session"] == api_sid)
        .unwrap()["provider_session"]
        .as_str()
        .unwrap()
        .to_string();
    let api_pid = conn.agent_pid(&api_sid);

    begin(&mut conn, &api_sid, api_gen, "slow:200", "r-slow-1");
    wait_until(|| conn.session(&api_sid)["activity"] == "working");

    let req_no_force = json!({"op": "session.archive", "provider": "claude", "provider_session": api_conv, "archived": true});
    assert_eq!(protocol::request(&req_no_force), [""; 0]);
    assert_eq!(conn.refused(req_no_force), "busy");
    assert_eq!(conn.session(&api_sid)["state"], "running");
    assert_eq!(conn.session(&api_sid)["activity"], "working");

    let req_force = json!({"op": "session.archive", "provider": "claude", "provider_session": api_conv, "archived": true, "force": true});
    assert_eq!(protocol::request(&req_force), [""; 0]);
    let reply = conn.ok(req_force);
    assert_eq!(protocol::reply("session.archive", &reply), [""; 0], "{reply}");
    wait_until(|| !std::path::Path::new(&format!("/proc/{api_pid}")).exists());
    wait_until(|| {
        let s = conn.session(&api_sid);
        s["state"] == "disconnected" && s["archived"] == true && s["tab_closed"] == true
    });

    // 2. GUI flow: right-click on busy card shows stop warning, opens confirmation modal, N cancels, Y force-archives.
    let (gui_sid, gui_gen) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "gui-busy", "cwd": proj}));
    begin(&mut conn, &gui_sid, gui_gen, "hello", "r-init-2");
    wait_until(|| conn.session(&gui_sid)["activity"] == "idle" && lines(&logs, &gui_sid).iter().any(|l| l.contains("[turn completed]")));
    let gui_pid = conn.agent_pid(&gui_sid);

    begin(&mut conn, &gui_sid, gui_gen, "slow:200", "r-slow-2");
    wait_until(|| conn.session(&gui_sid)["activity"] == "working");

    let w = desk.open();
    w.send("load");
    let chats_tab = wait_for(|| {
        let r = w.ui()["sidebar"]["chats_tab_rect"].clone();
        r.is_array().then_some(r)
    });
    w.click(centre(&chats_tab));
    wait_for(|| {
        let c = shown_card(&w, &gui_sid);
        (c["archived"] == false).then_some(c)
    });
    // Wait until window status has observed the working activity.
    w.until(|u| {
        u["rows"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["session"] == gui_sid && r["activity"] == "working"))
    });

    // First attempt: open modal, press N to cancel.
    pick_line(&w, &gui_sid, "Archive (stops current work)");
    let modal = w.until(|u| u["panel"]["open"] == true && u["panel"]["title"] == "Archive session");
    let body = modal["panel"]["body"].as_array().unwrap();
    assert!(body.iter().any(|l| l.as_str().is_some_and(|s| s.contains("Stop the work of \"gui-busy\" and archive it?"))), "{modal}");
    w.keys(&["n"]);
    w.until(|u| u["panel"].is_null());
    assert_eq!(conn.session(&gui_sid)["state"], "running");
    assert_eq!(conn.session(&gui_sid)["activity"], "working");

    // Second attempt: open modal, press Y to stop and archive.
    pick_line(&w, &gui_sid, "Archive (stops current work)");
    w.until(|u| u["panel"]["open"] == true && u["panel"]["title"] == "Archive session");
    w.keys(&["y"]);
    w.until(|u| u["panel"].is_null());
    wait_until(|| !std::path::Path::new(&format!("/proc/{gui_pid}")).exists());
    wait_until(|| {
        let s = conn.session(&gui_sid);
        s["state"] == "disconnected" && s["archived"] == true && s["tab_closed"] == true
    });
    wait_for(|| {
        let c = shown_card(&w, &gui_sid);
        (c["archived"] == true).then_some(c)
    });
}
