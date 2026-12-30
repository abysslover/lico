//! The marks of a session in the window: memory (M19-P01), which is information, and context (M31-P07v), which asks. A simulator session holds a known amount in its agent, or says how many
//! tokens its conversation holds; over the person's limit of 300,000 the square is red and a question comes over the conversation. Pictures go to `LICO_M19_SCREENS` when it is set.

use lico_stage::{centre, claude_args, new_session, received, wait_for, wait_until, wait_upto, Conn, Desk, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn screens_dir() -> Option<PathBuf> {
    std::env::var_os("LICO_M19_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn shot(w: &Window, name: &str) {
    if let Some(dir) = screens_dir() {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(name));
    }
}

fn settle_for_shot() {
    if screens_dir().is_some() {
        std::thread::sleep(Duration::from_millis(1200));
    }
}

fn begin(conn: &mut Conn, sid: &str, generation: i64, text: &str, rid: &str) {
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": rid, "text": text}));
}

#[derive(Default)]
struct Opts<'a> {
    auto_close: bool,
    stall_s: Option<u64>,
    env_extra: &'a [(&'a str, &'a str)],
    own_settings: Option<Value>,
    goes_on: bool,
}

fn run(mib: u64, opts: Opts<'_>, check: impl FnOnce(&Window, &mut Conn, &str, Option<Value>, &Path)) {
    let desk = Desk::new();
    let args = claude_args(&desk.folder);
    let recv = received(&desk.folder, "claude");
    if let Some(own) = opts.own_settings {
        let home = desk.folder.join("claude-home");
        std::fs::create_dir(&home).unwrap();
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(home.join("settings.json"), own.to_string()).unwrap();
        desk.set("CLAUDE_CONFIG_DIR", home);
    }
    desk.set("LICO_MEMORY_EVERY_MS", "500");
    for (k, v) in opts.env_extra {
        desk.set(k, v);
    }
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"name": "heavy"}));
    if !opts.goes_on {
        conn.ok(json!({"op": "settings.set", "goes_on": false}));
    }
    std::fs::create_dir_all(desk.state()).unwrap();
    let setting = desk.state().join("memory.json");
    let mut cfg = String::from(r#"{"warn_mb": 40, "limit_mb": 60"#);
    if opts.auto_close {
        cfg.push_str(r#", "auto_close": true"#);
    }
    if let Some(stall) = opts.stall_s {
        cfg.push_str(&format!(r#", "stall_s": {stall}"#));
    }
    cfg.push('}');
    std::fs::write(&setting, cfg).unwrap();
    std::fs::set_permissions(&setting, std::fs::Permissions::from_mode(0o600)).unwrap();

    let w = desk.open();
    if mib == 0 {
        check(&w, &mut conn, &sid, None, &recv);
        return;
    }
    begin(&mut conn, &sid, generation, &format!("hold:{mib}:0:0"), "t");
    let figure = if opts.auto_close {
        json!({"started_generation": generation})
    } else {
        wait_upto(Duration::from_secs(30), || {
            let m = conn.session(&sid)["memory"].clone();
            (m["max_rss_kb"].as_u64().unwrap_or(0) >= mib * 1024).then_some(m)
        })
    };
    check(&w, &mut conn, &sid, Some(figure), &recv);
}

fn tab_rect(w: &Window, sid: &str) -> Value {
    w.tab(sid)["rect"].clone()
}

fn screen_rows(w: &Window) -> Vec<String> {
    w.ui()["screen"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

fn window_sees(w: &Window, mb: u64) {
    wait_upto(Duration::from_secs(30), || {
        let total = w.ui()["memory"]["total"].as_str().unwrap_or("").to_string();
        let rest = total.split_once("sessions ")?.1;
        let num = rest.split('M').next()?.split('.').next()?.parse::<u64>().ok()?;
        (num >= mb).then_some(())
    });
}

fn line_of(w: &Window, words: &str) -> (f64, f64) {
    let body = w.ui()["panel"]["body"].clone();
    let at = body.as_array().unwrap().iter().position(|t| t.as_str().is_some_and(|s| s.contains(words))).unwrap_or_else(|| panic!("no line {words:?} in {body}"));
    let rect = wait_for(|| {
        w.ui()["panel"]["over_chat"].as_array()?.iter().find(|line| line["line"] == at).map(|line| line["rect"].clone())
    });
    centre(&rect)
}

fn fill(conn: &mut Conn, sid: &str, tokens: u64, rid: &str) {
    let generation = conn.session(sid)["generation"].as_i64().unwrap();
    begin(conn, sid, generation, &format!("tokens:{tokens}:10:0:1050000"), rid);
    wait_until(|| conn.session(sid)["context"]["used"].as_u64() == Some(tokens));
}

fn asked(w: &Window) -> Value {
    wait_upto(Duration::from_secs(30), || {
        let p = w.ui()["panel"].clone();
        (p.is_object() && p["title"] == "Reset session").then_some(p)
    })
}

fn card_of(w: &Window, sid: &str, level: &str) -> Value {
    wait_upto(Duration::from_secs(30), || {
        w.ui()["sidebar"]["chats_entries"].as_array()?.iter().find(|c| c["open_session"] == sid && c["context"] == level).cloned()
    })
}

fn card_after_chats(w: &Window, sid: &str) -> Value {
    let chats = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&chats));
    card_of(w, sid, "red")
}

#[test]
fn much_memory_colours_the_round_mark_and_asks_nothing_and_a_close_by_the_guard_is_its_own() {
    run(70, Opts { stall_s: Some(3), ..Opts::default() }, |w, conn, sid, figure, _| {
        let figure = figure.unwrap();
        assert!(figure["max_rss_kb"].as_u64().unwrap_or(0) >= 60 * 1024, "{figure}");
        let status = conn.call(json!({"op": "status"}));
        assert_eq!(status["memory_limits"], json!({"warn_mb": 40, "limit_mb": 60, "stall_s": 3}), "the host sends the owner's limits, and the stall time, in every status reply");
        assert_eq!(status["context_limits"], json!({"warn": 240_000, "limit": 300_000}));
        window_sees(w, 60);
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        std::thread::sleep(Duration::from_millis(800));
        assert!(w.ui()["panel"].is_null(), "a red memory mark asks nothing");
        settle_for_shot();
        shot(w, "1_red_memory_asks_nothing.png");
        let generation = conn.session(sid)["generation"].as_i64().unwrap();
        let reply = conn.ok(json!({"op": "session.close", "session": sid, "generation": generation, "by": "guard"}));
        assert_eq!(conn.session(sid)["closed_by"], "guard", "{reply}");
        let reply = conn.ok(json!({"op": "session.resume", "session": sid, "generation": &reply["generation"]}));
        assert!(conn.session(sid).get("closed_by").is_none(), "{reply}");
    });
}

#[test]
fn a_conversation_over_the_persons_limit_has_a_red_square_and_asks_what_to_do_once() {
    run(0, Opts::default(), |w, conn, sid, _, _| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        let chats = w.ui()["sidebar"]["chats_tab_rect"].clone();
        w.click(centre(&chats));
        fill(conn, sid, 250_000, "f1");
        let square = card_of(w, sid, "orange");
        assert_eq!(square["memory"], "ok", "{square}");
        assert!(square["context_rect"][2].as_f64().unwrap() <= square["glyph_rect"][0].as_f64().unwrap(), "{square}");
        assert!(square["title_rect"][2].as_f64().unwrap() <= square["context_rect"][0].as_f64().unwrap(), "{square}");
        assert!(w.ui()["panel"].is_null(), "near the limit asks nothing");
        fill(conn, sid, 301_000, "f2");
        let text = asked(w).to_string();
        assert!(text.contains("This conversation holds 301k tokens; your limit is 300k."), "{text}");
        for line in ["C  Compact", "E  Exit and Continue   (recommended)", "X  Exit", "N  Not now"] {
            assert!(text.contains(line), "{text}");
        }
        assert!(screen_rows(w).iter().any(|r| r.contains("token usage reported")), "the conversation stays in sight behind the question");
        wait_upto(Duration::from_secs(30), || {
            let t = w.ui()["telemetry"].clone();
            (t["context_text"] == "Ctx:29% (301k/1.05M)" && t["context_level"] == "critical").then_some(())
        });
        settle_for_shot();
        shot(w, "2_context_question.png");
        w.key("n");
        wait_upto(Duration::from_secs(30), || w.ui()["panel"].is_null().then_some(()));
        let card = card_of(w, sid, "red");
        std::thread::sleep(Duration::from_millis(1200));
        assert!(w.ui()["panel"].is_null(), "once each time it goes over");
        settle_for_shot();
        shot(w, "3_red_square.png");
        w.click(centre(&card["context_rect"]));
        asked(w);
        w.key("c");
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.starts_with("[compacted]")).then_some(()));
        let after = conn.session(sid);
        assert!(after["context"]["used"] == 9_000 && after["generation"] == 1, "nothing was ended: {after}");
        card_of(w, sid, "ok");
    });
}

#[test]
fn a_compaction_asked_for_during_a_turn_is_said_to_wait_and_nothing_is_asked_again_until_it_is_done() {
    run(0, Opts::default(), |w, conn, sid, _, recv| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        fill(conn, sid, 301_000, "f1");
        asked(w);
        w.key("n");
        let generation = conn.session(sid)["generation"].as_i64().unwrap();
        begin(conn, sid, generation, "stall", "t1");
        wait_until(|| conn.session(sid)["activity"] == "working");
        let rect = card_after_chats(w, sid)["context_rect"].clone();
        w.click(centre(&rect));
        asked(w);
        w.key("c");
        wait_until(|| conn.session(sid)["compaction"] == "waits");
        wait_upto(Duration::from_secs(30), || {
            w.ui()["telemetry"]["status_text"].as_str().is_some_and(|s| s.contains("compacts after this turn")).then_some(())
        });
        std::thread::sleep(Duration::from_millis(2200));
        assert!(w.ui()["panel"].is_null(), "it was asked for: nothing is asked again while it waits");
        let rect = card_after_chats(w, sid)["context_rect"].clone();
        w.click(centre(&rect));
        let text = asked(w).to_string();
        assert!(text.contains("It is compacted when this turn ends: you asked for it.") && !text.contains("C  Compact"), "{text}");
        w.key("n");
        std::fs::write(format!("{}.end", recv.display()), b"").unwrap();
        wait_upto(Duration::from_secs(30), || {
            let s = conn.session(sid);
            (s["context"]["used"] == 9_000 && s.get("compaction").is_none()).then_some(())
        });
        assert_eq!(conn.session(sid)["generation"].as_i64(), Some(generation));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(w.ui()["panel"].is_null());
    });
}

#[test]
fn a_program_that_compacts_by_itself_says_where_and_nothing_is_asked() {
    let own = Some(json!({"autoCompactEnabled": true, "autoCompactWindow": 300_000}));
    run(0, Opts { own_settings: own, ..Opts::default() }, |w, conn, sid, _, _| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        let chats = w.ui()["sidebar"]["chats_tab_rect"].clone();
        w.click(centre(&chats));
        fill(conn, sid, 230_000, "f1");
        wait_until(|| conn.session(sid)["context"]["compacts_at"] == 267_000);
        card_of(w, sid, "orange");
        wait_upto(Duration::from_secs(30), || {
            w.ui()["telemetry"]["context_text"].as_str().is_some_and(|s| s.contains("compacts itself at 267k")).then_some(())
        });
        fill(conn, sid, 301_000, "f2");
        card_of(w, sid, "red");
        std::thread::sleep(Duration::from_millis(1200));
        assert!(w.ui()["panel"].is_null(), "the program makes it shorter with its next turn: there is nothing to decide");
        settle_for_shot();
        shot(w, "6_compacts_itself.png");
    });
}

#[test]
fn exit_and_continue_goes_on_in_an_empty_context_and_exit_ends_the_session_and_keeps_the_conversation() {
    run(0, Opts::default(), |w, conn, sid, _, _| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        fill(conn, sid, 301_000, "f1");
        asked(w);
        let before = conn.session(sid);
        w.click(line_of(w, "The program starts again with an empty context"));
        wait_upto(Duration::from_secs(30), || w.ui()["panel"].is_null().then_some(()));
        let after = wait_upto(Duration::from_secs(30), || {
            let s = conn.session(sid);
            (s["state"] == "running"
                && s["generation"].as_i64() > before["generation"].as_i64()
                && s["contexts"]["number"].as_i64() > before["contexts"]["number"].as_i64())
            .then_some(s)
        });
        assert!(after["name"] == before["name"] && after["context"]["used"].as_u64().unwrap_or(0) != 301_000, "{after}");
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.starts_with("[new context]")).then_some(()));
        settle_for_shot();
        shot(w, "4_after_exit_and_continue.png");
        // (no turn was spent on the hand-over: it stands before the next words)
        begin(conn, sid, after["generation"].as_i64().unwrap(), "what is next", "n1");
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.starts_with("[end of the hand-over]")).then_some(()));
        wait_until(|| conn.session(sid)["activity"] == "idle");
        fill(conn, sid, 350_000, "f2");
        asked(w);
        w.key("x");
        wait_upto(Duration::from_secs(30), || (conn.session(sid)["state"] == "disconnected").then_some(()));
        wait_upto(Duration::from_secs(30), || {
            w.ui()["tabs"]["items"].as_array().is_some_and(|items| items.iter().all(|t| t["session"] != sid)).then_some(())
        });
    });
}

#[test]
fn exit_and_continue_of_claude_with_work_in_the_background_says_that_it_goes_on_and_the_list_of_the_work_stays() {
    run(0, Opts::default(), |w, conn, sid, _, _| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        let generation = conn.session(sid)["generation"].as_i64().unwrap();
        begin(conn, sid, generation, "bg:2", "b1");
        wait_until(|| conn.session(sid)["background"] == 2 && conn.session(sid)["activity"] == "idle");
        fill(conn, sid, 301_000, "f1");
        let text = asked(w).to_string();
        for part in ["E  Exit and Continue   (recommended)", "The program stays: only its conversation is emptied"] { assert!(text.contains(part), "{text}"); }
        settle_for_shot();
        shot(w, "7_the_program_stays.png");
        w.key("e");
        wait_upto(Duration::from_secs(30), || w.ui()["panel"].is_null().then_some(()));
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.starts_with("[new context]")).then_some(()));
        let after = conn.session(sid);
        assert_eq!(json!([after["generation"], after["background"], after["activity"]]), json!([generation, 2, "idle"]), "{after}");
        let shown = w.until(|u| u["telemetry"]["status_text"].as_str().is_some_and(|s| s.contains("BG: 2")));
        assert!(!shown["telemetry"]["status_text"].as_str().unwrap().contains("not confirmed"));
        settle_for_shot();
        shot(w, "8_after_it_stayed.png");
    });
}

#[test]
fn a_conversation_near_its_limit_goes_on_by_itself_in_the_open_window_and_nothing_is_asked() {
    run(0, Opts { goes_on: true, ..Opts::default() }, |w, conn, sid, _, _| {
        w.click(centre(&tab_rect(w, sid)));
        w.until(|u| u["selected"] == sid);
        let before = conn.session(sid)["generation"].as_i64().unwrap();
        fill(conn, sid, 230_000, "f1");
        begin(conn, sid, before, "tokens:301000:10:0:1050000", "f2");
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.starts_with("[new context]")).then_some(()));
        assert!(w.ui()["panel"].is_null() && screen_rows(w).iter().any(|r| r.contains("token usage reported")), "the conversation stands as it was");
        assert!(conn.session(sid)["generation"].as_i64() == Some(before + 1) && w.ui()["selected"] == sid);
        settle_for_shot();
        shot(w, "7_went_on_by_itself.png");
        w.type_text("what is next");
        w.key("Return");
        wait_upto(Duration::from_secs(30), || screen_rows(w).iter().any(|r| r.trim() == "what is next").then_some(()));
        wait_upto(Duration::from_secs(30), || (conn.session(sid)["activity"] == "idle").then_some(()));
        assert!(w.ui()["panel"].is_null() && conn.session(sid)["state"] == "running");
    });
}

#[test]
fn with_the_owners_switch_on_an_idle_red_session_is_closed_and_resumed_by_the_guard_and_nothing_else_is_touched() {
    let opts = Opts { auto_close: true, env_extra: &[("LICO_GUARD_TYPING_QUIET_MS", "1000")], ..Opts::default() };
    run(70, opts, |w, conn, sid, figure, _| {
        let first = figure.unwrap()["started_generation"].as_i64().unwrap();
        let after = wait_upto(Duration::from_secs(20), || {
            let s = conn.session(sid);
            (s["state"] == "running" && s["generation"].as_i64() > Some(first) && s["memory"]["max_rss_kb"].as_u64().is_some_and(|kb| kb < 40 * 1024)).then_some(s)
        });
        assert!(after.get("closed_by").is_none(), "resumed: nobody closed it now");
        settle_for_shot();
        shot(w, "5_auto_closed_and_resumed.png");
    });
}
