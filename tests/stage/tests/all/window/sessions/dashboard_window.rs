//! Dashboard & solo decision cards in the window: listing cards for a project, cursor/word-editing notes, answering with one Send, changing answer with revision tracking,
//! live updates from outside, long-card scrolling (wheel, track click, Page Down), and auto-popup solo questions with Later deferral and toolbar badge.

use lico_stage::http::ToolDoor;
use lico_stage::{centre, flows, new_session, wait_for, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const OPTIONS: &str = r#"[{"id":"A","text":"ship it","pro":"fast","con":"unreviewed"},{"id":"B","text":"wait","pro":"safe","con":"slow"}]"#;

fn shot(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        w.shot().png(&dir.join(name));
    }
}

fn dashboard(w: &Window) -> Value {
    w.ui()["panel"]["dashboard"].take()
}

fn asked(state: &Path, sid: &str, title: &str, body: &str, options: &str, recommend: &str, request_id: &str) -> i64 {
    let args = json!({"action": "ask", "title": title, "body": body, "options": options, "recommend": recommend, "request_id": request_id});
    let res = ToolDoor::of(state, sid).tool("decision", args);
    assert_ne!(res["isError"], true, "{res}");
    serde_json::from_str::<Value>(res["content"][0]["text"].as_str().unwrap()).unwrap()["card"].as_i64().unwrap()
}

fn start_project_desk() -> (Desk, PathBuf, Window, Conn) {
    let desk = Desk::new();
    let work = flows::project(desk.folder.path(), "repo");
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    desk.last_in(&work, json!({}));
    let w = desk.open();
    let conn = desk.conn();
    (desk, work, w, conn)
}

fn a_project(desk: &Desk, work: &Path, w: &Window, conn: &mut Conn) -> String {
    let (sid, _) = new_session(conn, "claude", json!({"cwd": work}));
    wait_until(|| desk.state().join(format!("tools/{sid}.mcp.json")).exists());
    asked(&desk.state(), &sid, "Ship the build?", "tests are green", OPTIONS, "A. it is small", "r1");
    asked(&desk.state(), &sid, "Rename the module?", "", OPTIONS, "B. nobody asked for it", "r2");
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let u = w.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| !t.is_empty()));
    let tab_sid = u["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    w.click(w.tab_body(&tab_sid));
    sid
}

fn open_dashboard(w: &Window) -> Value {
    w.click(w.tool_button("dashboard"));
    wait_for(|| {
        let p = w.ui()["panel"].clone();
        (p["title"].as_str().is_some_and(|t| t.starts_with("Dashboard")) && p["dashboard"].is_object()).then_some(p)
    })
}

fn click_line(w: &Window, needle: &str) {
    let u = w.ui();
    let body = u["panel"]["body"].as_array().unwrap();
    let idx = body.iter().position(|l| l.as_str().is_some_and(|s| s.contains(needle))).unwrap_or_else(|| panic!("no line {needle:?} in {body:?}"));
    let hit = u["layout"]["lines"].as_array().unwrap().iter().find(|l| l[2].as_u64() == Some(idx as u64)).unwrap_or_else(|| panic!("no hit line {idx}"));
    let x = u["layout"]["list_w"].as_f64().unwrap() + 200.0;
    let y = (hit[0].as_f64().unwrap() + hit[1].as_f64().unwrap()) / 2.0;
    w.click((x, y));
}

fn press(w: &Window, needle: &str) {
    let u = w.ui();
    let body = u["panel"]["body"].as_array().unwrap();
    let idx = body.iter().position(|l| l.as_str().is_some_and(|s| s.contains(needle))).unwrap_or_else(|| panic!("no over_chat line {needle:?} in {body:?}"));
    let rect = u["panel"]["over_chat"].as_array().unwrap().iter().find(|p| p["line"].as_u64() == Some(idx as u64)).unwrap()["rect"].clone();
    w.click(centre(&rect));
}

fn click_tab(w: &Window, tab: &str) {
    let mut pressed = Instant::now() - Duration::from_secs(5);
    wait_until(|| {
        let p = w.ui()["panel"].clone();
        let body = p["body"].as_array().unwrap();
        let sub_line = body.iter().filter_map(Value::as_str).find(|s| s.contains("Unanswered")).unwrap_or("");
        let tabs: Vec<&Value> = p["dashboard"]["tabs"].as_array().unwrap().iter().collect();
        let drawn_now = !tabs.is_empty() && tabs.iter().all(|t| sub_line.contains(t["name"].as_str().unwrap_or("")) == t["rect"].is_array());
        let target = tabs.iter().find(|t| t["id"] == tab).unwrap();
        if target["active"] != true && drawn_now && pressed.elapsed() > Duration::from_secs(1) {
            w.click(centre(&target["rect"]));
            pressed = Instant::now();
        }
        target["active"] == true
    });
}

fn titles(w: &Window) -> Vec<String> {
    dashboard(w)["cards"].as_array().unwrap().iter().filter_map(|c| c["title"].as_str().map(str::to_string)).collect()
}

fn card_of(conn: &mut Conn, work: &Path, number: i64) -> Value {
    conn.ok(json!({"op": "decision.get", "dir": work, "card": number}))
}

#[test]
fn the_dashboard_lists_the_cards_of_the_folder_and_one_send_answers_a_card_and_a_change_keeps_the_revision() {
    let (desk, work, w, mut conn) = start_project_desk();
    let _sid = a_project(&desk, &work, &w, &mut conn);

    let opened = open_dashboard(&w);
    assert_eq!(opened["title"], format!("Dashboard  {}", work.file_name().unwrap().to_str().unwrap()));
    let shown = wait_for(|| {
        let d = dashboard(&w);
        (d["open"] == 2).then_some(d)
    });
    assert!(shown["waiting"] == 0 && shown["answered"] == 0, "{shown}");
    let body = w.ui()["panel"]["body"].clone();
    assert_eq!(body[0], "[Decisions 2]   Usage   Search");
    assert!(body.as_array().unwrap().iter().any(|l| l.as_str() == Some("[Unanswered 2]   Decided")), "{body}");
    assert!(!body.as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Esc"))));
    shot(&w, "dashboard_1_cards.png");

    let d = dashboard(&w);
    assert!(d["tab"] == "unanswered" && d["pictured"] == true, "{d}");
    let tab_summary: Vec<(&str, u64, bool)> = d["tabs"].as_array().unwrap().iter().map(|t| (t["id"].as_str().unwrap(), t["count"].as_u64().unwrap(), t["active"].as_bool().unwrap())).collect();
    assert_eq!(tab_summary, [("unanswered", 2, true), ("recorded", 0, false), ("decided", 0, false), ("all", 2, false), ("automatic", 0, false)]);

    let first = shown["cards"].as_array().unwrap().iter().find(|c| c["title"] == "Ship the build?").unwrap()["card"].as_i64().unwrap();
    click_line(&w, "Ship the build?");
    wait_until(|| dashboard(&w)["expanded"] == first);
    let body: Vec<String> = w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
    assert!(!body.iter().any(|l| l.contains("Rename the module?")), "card stands alone");
    assert!(body.iter().any(|l| l.contains("Recommended") && l.contains("( ) A")), "{body:?}");
    shot(&w, "dashboard_2_open_card.png");

    // cursor and word-jump editing in the note field
    w.type_text("가라");
    w.key("Left");
    w.type_text("나다");
    w.until(|u| u["panel"]["input"] == "가나다라");
    shot(&w, "dashboard_2b_note_edited_in_the_middle.png");
    w.keys(&["Home", "Delete", "Right", "Right", "Right", "BackSpace", "BackSpace", "BackSpace", "s", "o", "n", "Left", "o"]);
    w.until(|u| u["panel"]["input"] == "soon");
    w.type_text(" and well done");
    w.keys(&["ctrl+Left", "ctrl+Left"]);
    w.type_text("very ");
    w.key("ctrl+Right");
    w.type_text("!");
    w.until(|u| u["panel"]["input"] == "soo and very well! donen");
    let mut clear = vec!["End"];
    clear.extend(std::iter::repeat("BackSpace").take(24));
    clear.extend(["s", "o", "o", "n"]);
    w.keys(&clear);
    w.until(|u| u["panel"]["input"] == "soon");

    click_line(&w, "( ) A");
    wait_until(|| dashboard(&w)["chosen"] == "A");
    click_line(&w, "[ Send ]");
    let done = wait_for(|| {
        let c = card_of(&mut conn, &work, first);
        (c["state"] == "answered").then_some(c)
    });
    assert!(done["answer"]["option"] == "A" && done["answer"]["note"] == "soon", "{done}");
    wait_until(|| {
        let d = dashboard(&w);
        d["answered"] == 1 && d["open"] == 1
    });
    shot(&w, "dashboard_3_answered.png");
    assert!(w.ui()["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Answered: A. Delivered to"))));
    wait_until(|| titles(&w) == ["Rename the module?"]);

    click_tab(&w, "all");
    wait_until(|| {
        let mut t = titles(&w);
        t.sort();
        t == ["Rename the module?", "Ship the build?"]
    });
    let line = w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(Value::as_str).find(|l| l.contains("Ship the build?")).unwrap().to_string();
    assert!(line.contains("ship it"), "{line}");
    shot(&w, "dashboard_3b_all.png");

    click_line(&w, "Ship the build?");
    wait_until(|| dashboard(&w)["expanded"] == first);
    let body: Vec<String> = w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
    assert!(body.iter().any(|l| l.contains("(*) A") && l.to_lowercase().contains("your answer")) && body.iter().any(|l| l.contains("( ) B")) && body.iter().any(|l| l.trim() == "soon"), "{body:?}");
    shot(&w, "dashboard_3c_answer.png");

    click_line(&w, "[ Change answer ]");
    wait_until(|| dashboard(&w)["changing"] == true);
    click_line(&w, "( ) B");
    wait_until(|| dashboard(&w)["chosen"] == "B");
    shot(&w, "dashboard_3d_changing.png");
    click_line(&w, "[ Save change ]");
    let changed = wait_for(|| {
        let c = card_of(&mut conn, &work, first);
        (c["answer"]["option"] == "B").then_some(c)
    });
    assert!(changed["state"] == "answered" && changed["revision"] == 2, "{changed}");
    w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("Changed to B. The session is told in one line.")))));

    click_line(&w, "Ship the build?");
    w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("answer changed once")))));
    shot(&w, "dashboard_4_changed.png");
    w.key("Escape");
    wait_until(|| dashboard(&w)["expanded"].is_null());
    let close_rect = wait_for(|| {
        let r = dashboard(&w)["close"].clone();
        r.is_array().then_some(r)
    });
    w.click(centre(&close_rect));
    w.until(|u| u["panel"].is_null() && u["tabs"]["dashboard_tab"].is_null());
}

#[test]
fn the_dashboard_of_a_folder_without_cards_says_so_and_a_global_view_offers_no_dashboard() {
    let (_desk, work, w, mut conn) = start_project_desk();
    let (sid, _) = new_session(&mut conn, "claude", json!({"cwd": work}));
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| !t.is_empty()));
    w.click(w.tab_body(&sid));
    let opened = open_dashboard(&w);
    assert!(opened["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("No cards yet."))), "{opened}");
    shot(&w, "dashboard_5_empty.png");
    assert_eq!(dashboard(&w)["cards"], json!([]));
}

#[test]
fn the_tabs_are_boxes_inside_the_window_and_an_answer_made_elsewhere_reaches_the_open_screen_without_a_touch() {
    let (desk, work, w, mut conn) = start_project_desk();
    let _sid = a_project(&desk, &work, &w, &mut conn);
    open_dashboard(&w);
    let shown = wait_for(|| {
        let d = dashboard(&w);
        (d["open"] == 2 && d["watching"] == true).then_some(d)
    });
    let win_size = w.ui()["layout"]["window_size"].clone();
    let (ww, wh) = (win_size[0].as_f64().unwrap(), win_size[1].as_f64().unwrap());
    let shown_ids: Vec<&str> = shown["tabs"].as_array().unwrap().iter().filter(|t| t["rect"].is_array()).filter_map(|t| t["id"].as_str()).collect();
    assert_eq!(shown_ids, ["unanswered", "decided"]);
    let mut rects: Vec<[f64; 4]> = shown["tabs"].as_array().unwrap().iter().filter(|t| t["rect"].is_array()).map(|t| [0, 1, 2, 3].map(|i| t["rect"][i].as_f64().unwrap())).collect();
    rects.push([0, 1, 2, 3].map(|i| shown["close"][i].as_f64().unwrap()));
    assert!(!rects.is_empty());
    for pair in rects.windows(2) {
        assert!(pair[0][2] <= pair[1][0], "two tabs touch: {rects:?}");
    }
    assert!(rects.iter().all(|r| 0.0 <= r[0] && r[0] < r[2] && r[2] <= ww && 0.0 <= r[1] && r[1] < r[3] && r[3] <= wh), "{rects:?}");

    let first = shown["cards"].as_array().unwrap().iter().find(|c| c["title"] == "Ship the build?").unwrap()["card"].as_i64().unwrap();
    conn.ok(json!({"op": "decision.answer", "dir": work, "card": first, "option": "A", "via": "terminal"}));
    wait_until(|| {
        let d = dashboard(&w);
        d["open"] == 1 && d["answered"] == 1 && titles(&w) == ["Rename the module?"]
    });
    shot(&w, "dashboard_6_changed_elsewhere.png");

    click_tab(&w, "all");
    wait_until(|| {
        let mut t = titles(&w);
        t.sort();
        t == ["Rename the module?", "Ship the build?"]
    });
    let states: HashMap<String, u64> = dashboard(&w)["tabs"].as_array().unwrap().iter().map(|t| (t["id"].as_str().unwrap().to_string(), t["count"].as_u64().unwrap())).collect();
    assert!(states["unanswered"] == 1 && states["recorded"] + states["decided"] == 1 && states["all"] == 2, "{states:?}");
    click_tab(&w, "unanswered");
    wait_until(|| titles(&w) == ["Rename the module?"]);
}

#[test]
fn a_long_card_is_read_to_its_end_with_the_wheel_the_page_keys_and_the_bar_while_send_stays_in_sight() {
    let background: String = (1..=40).map(|n| format!("Point {n}: what was measured, and why it matters for the choice.")).collect::<Vec<_>>().join("\n");
    let long = "a sentence that goes on for a while and says one thing after another ".repeat(3);
    let opts: Value = ["A", "B", "C"].iter().map(|i| json!({"id": i, "text": format!("{i} is chosen"), "pro": format!("{long}PRO-END-{i}"), "con": format!("{long}CON-END-{i}")})).collect();
    let opts_str = opts.to_string();

    let read_through = |w: &Window, what: &str| {
        wait_until(|| dashboard(w)["scroll"]["track"].is_array());
        shot(w, &format!("{what}_1_top.png"));
        let mut seen = String::new();
        let mut look = |w: &Window| {
            let body: Vec<String> = w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
            assert!(body.iter().any(|l| l.contains("[ Send ]")), "{body:?}");
            seen.push_str(&body.join("\n"));
            seen.push('\n');
        };
        let list_w = w.ui()["layout"]["list_w"].as_f64().unwrap();
        for area in ["", "/choices"] {
            let of = |w: &Window, key: &str| dashboard(w).pointer(&format!("/scroll{area}/{key}")).cloned().unwrap();
            if !of(w, "track").is_array() {
                continue; // (its choices fit)
            }
            let r = [0, 1, 2, 3].map(|i| of(w, "track")[i].as_f64().unwrap());
            let middle = (r[0] / 2.0 + list_w / 2.0, (r[1] + r[3]) / 2.0);
            for _ in 0..60 {
                look(w);
                if of(w, "below") == 0 {
                    break;
                }
                w.clicks(middle, 5, 1);
            }
            assert_eq!(of(w, "below"), 0, "{what}{area}");
        }
        shot(w, &format!("{what}_2_end.png"));
        let mut expected: Vec<String> = (1..=40).map(|n| format!("Point {n}:")).collect();
        for side in ["PRO", "CON"] {
            for i in ["A", "B", "C"] {
                expected.push(format!("{side}-END-{i}"));
            }
        }
        let missing: Vec<&String> = expected.iter().filter(|word| !seen.contains(word.as_str())).collect();
        assert!(missing.is_empty(), "missing={missing:?}");
        let r = [0, 1, 2, 3].map(|i| dashboard(w)["scroll"]["track"][i].as_f64().unwrap());
        let x = (r[0] + r[2]) / 2.0;
        w.drag((x, r[3] - 4.0), (x, r[1] - 30.0), 6);
        wait_until(|| dashboard(w)["scroll"]["above"] == 0);
        w.key("Prior"); // (the choices first, then nothing is above any more)
        w.key("Next");
        wait_until(|| dashboard(w)["scroll"]["above"].as_u64().unwrap_or(0) > 0);
    };

    let (desk, work, w, mut conn) = start_project_desk();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": work}));
    wait_until(|| desk.state().join(format!("tools/{sid}.mcp.json")).exists());
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "t1", "text": "hello"}));
    w.until(|u| u["shown_lines"].as_array().is_some_and(|l| !l.is_empty()));

    asked(&desk.state(), &sid, "A long one", &background, &opts_str, "A. it is small", "long");
    w.until(|u| u["panel"]["dashboard"]["solo"] == true);
    read_through(&w, "long_card_over_chat");
    press(&w, "[ Later ]");
    w.until(|u| u["panel"].is_null());

    open_dashboard(&w);
    wait_until(|| titles(&w).iter().any(|t| t == "A long one"));
    click_line(&w, "A long one");
    wait_until(|| dashboard(&w)["expanded"].is_i64());
    read_through(&w, "long_card_dashboard");
}

#[test]
fn a_question_of_an_agent_comes_up_by_itself_when_nothing_is_typed_and_is_answered_there_and_later_puts_it_off() {
    let (desk, work, w, mut conn) = start_project_desk();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": work}));
    wait_until(|| desk.state().join(format!("tools/{sid}.mcp.json")).exists());
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "t1", "text": "hello"}));
    w.until(|u| u["shown_lines"].as_array().is_some_and(|l| !l.is_empty()));

    let icon = || w.ui()["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "dashboard").unwrap().clone();
    let badge = || w.ui()["toolbar"]["questions"].clone();

    w.keys(&["d", "r", "a", "f", "t"]);
    let background = "The engine runs on two kinds of phones.\nBoth were measured last week.";
    asked(&desk.state(), &sid, "Which engine first?", background, OPTIONS, "A. it is small", "q1");
    asked(&desk.state(), &sid, "Which phone?", "", OPTIONS, "B. it is cheaper", "q2");
    wait_until(|| icon().to_string().contains("2 questions wait for you"));

    let (other, other_gen) = new_session(&mut conn, "claude", json!({"cwd": work.parent().unwrap(), "name": "elsewhere"}));
    conn.ok(json!({"op": "input", "session": other, "generation": other_gen, "request_id": "t2", "text": "another work"}));
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.iter().any(|x| x["session"] == other)));

    let b = wait_for(|| {
        let q = badge();
        (q["number"] == "2").then_some(q)
    });
    let pill = [0, 1, 2, 3].map(|i| b["rect"][i].as_f64().unwrap());
    let at = [0, 1, 2, 3].map(|i| icon()["rect"][i].as_f64().unwrap());
    assert!(at[0] < pill[0] && pill[0] < pill[2] && pill[2] <= at[2] + 4.0 && pill[1] < at[1] && at[1] < pill[3] && pill[3] < at[3], "pill={pill:?} at={at:?}");
    assert!(w.ui()["panel"].is_null(), "never comes up over words being typed");

    w.send(&format!("show {other}"));
    w.until(|u| u["selected"] == other);
    let first = wait_for(|| {
        let p = w.ui()["panel"].clone();
        (p["dashboard"]["solo"] == true).then_some(p)
    });
    let text: String = first["body"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    assert!(first["title"].as_str().unwrap_or("").starts_with("Question for you"), "{first}");
    for word in ["Which engine first?", "The engine runs on two kinds of phones.", "Both were measured last week.", "Recommended", "+ fast", "\u{2212} slow", "[ Later ]"] {
        assert!(text.contains(word), "missing {word:?} in {text}");
    }
    w.until(|u| u["shown_lines"].to_string().contains("another work"));
    shot(&w, "question_1.png");

    press(&w, "\u{2212} slow");
    wait_until(|| dashboard(&w)["chosen"] == "B");
    shot(&w, "question_3_chosen.png");
    press(&w, "+ fast");
    wait_until(|| dashboard(&w)["chosen"] == "A");
    press(&w, "[ Send ]");
    wait_until(|| card_of(&mut conn, &work, 1)["state"] == "answered");
    w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("Which phone?")))));
    assert_eq!(w.ui()["selected"], sid);
    w.until(|u| u["shown_lines"].to_string().contains("the person chose A"));

    press(&w, "[ Later ]");
    w.until(|u| u["panel"].is_null());
    wait_until(|| icon().to_string().contains("1 question waits for you") && badge()["number"] == "1");
    shot(&w, "question_2_later.png");
    std::thread::sleep(Duration::from_millis(2500));
    assert!(w.ui()["panel"].is_null());
    assert_eq!(card_of(&mut conn, &work, 2)["state"], "open");

    conn.ok(json!({"op": "decision.answer", "dir": work, "card": 2, "option": "A", "via": "terminal"}));
    wait_until(|| badge().is_null() && !icon()["label"].as_str().unwrap_or("").contains("wait"));
}

#[test]
fn the_switch_beside_the_call_tab_lets_the_questions_be_decided_while_nobody_is_there() {
    let (desk, work, w, mut conn) = start_project_desk();
    let auto = || w.ui()["tabs"]["automatic"].clone();
    let (sid, _) = new_session(&mut conn, "claude", json!({"cwd": work}));
    wait_until(|| desk.state().join(format!("tools/{sid}.mcp.json")).exists());
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    let off = wait_for(|| Some(auto()).filter(|a| a["shown"] == true && a["on"] == false && a["left"] == 0 && a["badge"].is_null()));
    shot(&w, "automatic_1_off.png");
    w.click(centre(&off["switch"]));
    wait_until(|| auto()["on"] == true && auto()["decided_since"] == 0 && auto()["badge"] == "0" && w.ui()["header"].to_string().contains("Automatic decisions are on"));
    shot(&w, "automatic_2_on.png");
    std::thread::sleep(Duration::from_millis(5_500)); // the time to turn it off again: a question asked in it comes up as always

    asked(&desk.state(), &sid, "Ship the build?", "tests are green", OPTIONS, "A. it is small", "r1");
    asked(&desk.state(), &sid, "Rename the module?", "", OPTIONS, "B. nobody asked for it", "r2");
    wait_until(|| auto()["left"] == 2 && auto()["decided_since"] == 2 && auto()["badge"] == "2");
    assert!(w.ui()["panel"].is_null() && w.ui()["toolbar"]["questions"].is_null(), "nothing comes up and nothing waits");
    shot(&w, "automatic_3_two_decided.png");
    w.click(centre(&auto()["switch"]));
    wait_until(|| auto()["on"] == false && auto()["decided_since"] == 0 && auto()["badge"].is_null() && w.ui()["header"].to_string().contains("2 were made without you"));
    assert_eq!(auto()["left"], 2, "off, they still wait to be looked at");

    // Re-enabling Automatic starts the toolbar badge fresh at "0" even while those 2 unreviewed cards stay in `left`.
    w.click(centre(&auto()["switch"]));
    wait_until(|| auto()["on"] == true && auto()["decided_since"] == 0 && auto()["badge"] == "0" && auto()["left"] == 2);
    w.click(centre(&auto()["switch"]));
    wait_until(|| auto()["on"] == false && auto()["decided_since"] == 0 && auto()["badge"].is_null() && w.ui()["header"].to_string().contains("Automatic decisions are off: questions wait for you."));
}

#[test]
fn the_person_keeps_or_changes_each_automatic_decision_afterwards() {
    let (desk, work, w, mut conn) = start_project_desk();
    let auto = || w.ui()["tabs"]["automatic"].clone();
    let says = |words: &str| w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains(words)))));
    std::fs::write(desk.state().join("automatic_decisions"), "1").unwrap(); // on since long ago
    a_project(&desk, &work, &w, &mut conn);
    wait_until(|| auto()["on"] == true && auto()["left"] == 2);

    w.click(centre(&auto()["picture"]));
    let d = wait_for(|| Some(dashboard(&w)).filter(|d| d["tab"] == "automatic" && d["cards"].as_array().is_some_and(|c| c.len() == 2)));
    assert!(d["cards"].as_array().unwrap().iter().all(|c| c["automatic"] == true), "{d}");
    says("Automatic: ship it");
    shot(&w, "automatic_4_tab.png");
    click_line(&w, "Ship the build?");
    says("decided automatically");
    says("[ Keep it ]");
    shot(&w, "automatic_5_card.png");
    click_line(&w, "[ Keep it ]");
    says("Kept: A.");
    wait_until(|| titles(&w) == ["Rename the module?"]);

    click_line(&w, "Rename the module?");
    says("[ Change answer ]");
    click_line(&w, "[ Change answer ]");
    says("Recommended, decided automatically");
    click_line(&w, "( ) A");
    wait_until(|| dashboard(&w)["chosen"] == "A");
    click_line(&w, "[ Save change ]");
    says("You have looked at every automatic decision.");
    wait_until(|| auto()["left"] == 0);
    let cards = [1, 2].map(|n| card_of(&mut conn, &work, n));
    for (card, option) in cards.iter().zip(["A", "A"]) {
        assert!(card["answer"]["by"] == "window" && card["answer"]["option"] == option && card["earlier"][0]["by"] == "auto", "{card}");
    }
    click_tab(&w, "decided");
    click_line(&w, "Rename the module?");
    says("first decided automatically");
    shot(&w, "automatic_6_put_right.png");
}

/// The owner's words of 2026-12-29 (`M33-P50`): the background was so long that the choices stood under it and had to be scrolled to. Now they are there on the first page, and a card is answered without a turn of the wheel.
#[test]
fn a_card_with_a_long_background_is_answered_on_its_first_page() {
    let (desk, work, w, mut conn) = start_project_desk();
    let (sid, _) = new_session(&mut conn, "claude", json!({"cwd": work}));
    wait_until(|| desk.state().join(format!("tools/{sid}.mcp.json")).exists());
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    let background: String = (1..=80).map(|n| format!("Point {n}: what was measured, and why it matters for the choice.")).collect::<Vec<_>>().join("\n");
    let opts = json!([{"id": "A", "text": "ARM64 first", "pro": "It runs on the machine that is here.", "con": "Two weeks more."}, {"id": "B", "text": "Metal first", "pro": "It is ready.", "con": "Slower at the end."}, {"id": "C", "text": "Both", "pro": "Nothing is put off.", "con": "Twice the work."}]);
    asked(&desk.state(), &sid, "Which one first?", &background, &opts.to_string(), "A. it is measured", "first");
    w.until(|u| u["panel"]["dashboard"]["solo"] == true);
    let body = |w: &Window| -> Vec<String> { w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect() };
    let whole = |w: &Window| {
        let lines = body(w);
        ["ARM64 first", "Metal first", "Both", "Twice the work.", "Other (your own words)", "[ Send ]"].iter().all(|word| lines.iter().any(|l| l.contains(word)))
    };
    wait_until(|| dashboard(&w)["scroll"]["below"].as_u64() > Some(20));
    assert!(whole(&w) && dashboard(&w)["scroll"]["choices"]["track"].is_null(), "{:?}", body(&w));
    shot(&w, "first_page_over_chat.png");
    press(&w, "[ Later ]");
    w.until(|u| u["panel"].is_null());

    open_dashboard(&w);
    wait_until(|| titles(&w).iter().any(|t| t == "Which one first?"));
    click_line(&w, "Which one first?");
    wait_until(|| dashboard(&w)["scroll"]["below"].as_u64() > Some(20));
    assert!(whole(&w), "{:?}", body(&w));
    shot(&w, "first_page_dashboard.png");
    click_line(&w, "Metal first");
    wait_until(|| dashboard(&w)["chosen"] == "B");
    assert_eq!(dashboard(&w)["scroll"]["above"], 0, "nothing had to be scrolled");
    click_line(&w, "[ Send ]");
    w.until(|u| u["panel"].is_null()); // (it was the last open card: the window goes to the conversation that asked)

    // answered, it has the form it was asked in: every option on the first page, the answer marked (the owner's words of 2026-12-29, `M33-P55`)
    open_dashboard(&w);
    click_tab(&w, "decided");
    wait_until(|| titles(&w).iter().any(|t| t == "Which one first?"));
    click_line(&w, "Which one first?");
    wait_until(|| dashboard(&w)["scroll"]["below"].as_u64() > Some(20));
    let marks = |w: &Window| body(w).iter().filter_map(|l| l.trim_start().get(..5).filter(|m| m.starts_with('(')).map(str::to_string)).collect::<Vec<_>>();
    assert_eq!(marks(&w), ["( ) A", "(*) B", "( ) C", "( ) O"], "{:?}", body(&w));
    assert!(body(&w).iter().any(|l| l.contains("[ Change answer ]")));
    shot(&w, "first_page_answered.png");
    click_line(&w, "ARM64 first");
    wait_until(|| dashboard(&w)["changing"] == true && dashboard(&w)["chosen"] == "A");
    assert!(body(&w).iter().any(|l| l.contains("[ Save change ]")) && marks(&w)[0] == "(*) A", "{:?}", body(&w));
    shot(&w, "first_page_changing.png");
}
