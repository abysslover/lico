//! Calls between sessions: the person names an agent with `@` and that agent gets the words with what was said before them; the answer comes back by itself; both are read in a tab of their own,
//! in which the person speaks and hangs up; and the agents call each other by name.

use lico_stage::accounts::account;
use lico_stage::http::{self, ToolDoor};
use lico_stage::{centre, claude_args, host, lines, new_session, texts_of, wait_until, Conn, Desk, Folder, Programs, Start, Window};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::talks::common::{answer, asked, input, mode, said, tells, text, waiting};

/// A window beside a host with Claude and Codex, a session of each, and what they are called.
struct Two {
    desk: Desk,
    conn: Conn,
    log: PathBuf,
    claude: (String, i64),
    codex: (String, i64),
    /// The account of the one of Claude.
    work: String,
}

#[track_caller]
fn two(names: [Option<&str>; 2], more: &[OsString]) -> Two {
    let desk = Desk::new();
    let programs = Programs::new().with(&desk.folder, "claude", &[]).with(&desk.folder, "codex", &["--lico-mcp"]).args(&desk.folder);
    let log = desk.state().join("log");
    let kept: [OsString; 3] = ["--text".into(), "--log-dir".into(), log.clone().into()];
    desk.host(0, &[&programs[..], &kept, more].concat());
    let mut conn = desk.conn();
    let mut made = ["claude", "codex"].into_iter().zip(names).map(|(kind, name)| {
        let of = account(&mut conn, kind, "Work");
        let mut fields = json!({"account": of, "mode": "auto"});
        if let Some(name) = name {
            fields["name"] = name.into();
        }
        (new_session(&mut conn, kind, fields), of)
    });
    let ((claude, work), (codex, _)) = (made.next().unwrap(), made.next().unwrap());
    drop(made);
    Two { desk, conn, log, claude, codex, work }
}

impl Two {
    /// The person writes to the session of Claude over the socket.
    #[track_caller]
    fn claude_hears(&mut self, id: &str, words: &str) -> Value {
        self.conn.ok(input(&self.claude.0, self.claude.1, id, words))
    }

    /// How many lines of the record of Claude begin with or hold `part`.
    fn with(&self, part: &str) -> usize {
        lines(&self.log, &self.claude.0).iter().filter(|line| line.contains(part)).count()
    }

    #[track_caller]
    fn window(&self) -> Window {
        let window = self.desk.open();
        window.until(|u| u["tabs"]["items"].as_array().unwrap().len() == 2);
        window
    }
}

/// Clicks the tab of a session and into its box.
#[track_caller]
fn writes_in(window: &Window, session: &str) {
    window.click(window.tab_body(session));
    let u = window.until(|u| u["selected"] == session && u["editor"]["rect"][2].as_f64() > u["editor"]["rect"][0].as_f64());
    window.click(centre(&u["editor"]["rect"]));
}

fn shown(u: &Value) -> Vec<&str> {
    u["shown_lines"].as_array().unwrap().iter().map(text).collect()
}

/// The first line on the screen that `fits` and is drawn: where it is, and its middle.
fn drawn_line(u: &Value, fits: impl Fn(&str) -> bool) -> Option<(usize, f64)> {
    let at = shown(u).iter().position(|line| fits(line))?;
    let band = u["layout"]["lines"].get(at)?;
    Some((at, (band[0].as_f64()? + band[1].as_f64()?) / 2.0))
}

/// Which tabs of calls are in front.
fn in_front(u: &Value) -> Vec<bool> {
    u["tabs"]["call_items"].as_array().unwrap().iter().map(|tab| tab["selected"] == true).collect()
}

fn left(u: &Value) -> f64 {
    u["layout"]["list_w"].as_f64().unwrap()
}

/// The person completes a name in the box: `@Pri` and Tab.
#[track_caller]
fn completes_a_name(window: &Window) {
    window.type_text("@Pri");
    let popup = window.until(|u| u["mention_popup"]["shown"] == true && u["mention_popup"]["items"].as_array().unwrap().iter().any(|item| item["insert_token"] == "@Pri-Avatar"));
    assert!(!popup["mention_popup"]["rect"].is_null());
    window.key("Tab");
    window.until(|u| u["input"] == "@Pri-Avatar " && u["mention_popup"]["shown"] == false);
    window.keys(&["BackSpace"; "@Pri-Avatar ".len()]);
    window.until(|u| u["input"] == "");
}

/// `lico call ...` against the host of the desk: what it printed.
#[track_caller]
fn call(desk: &Desk, args: &[&str]) -> Value {
    let done = desk.cli(&[&["call"], args].concat());
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    serde_json::from_slice(&done.stdout).unwrap()
}

#[test]
fn a_name_after_an_at_calls_that_agent_with_what_was_said_before_and_the_call_has_a_tab_to_read_speak_and_hang_up_in() {
    const ASKED: &str = "앞선 검수 문맥을 확인하고 준비 상태를 답장해줘.";
    let key = Folder::new();
    let token_file = key.join("http.token");
    let door: [OsString; 4] = ["--http-port".into(), "auto".into(), "--http-token-file".into(), token_file.clone().into()];
    let mut w = two([Some("Pri-Lico"), Some("Pri-Avatar")], &door);
    let (lico, avatar) = (w.claude.0.clone(), w.codex.0.clone());
    w.claude_hears("ctx-1", "결정3:SLM-EMR 승인 및 BCN:8 한번만 실행 설정을 기억해줘.");
    texts_of(&w.log, &lico, "[turn completed]");
    let window = w.window();
    writes_in(&window, &lico);
    completes_a_name(&window);

    // the words go to the other agent at once: the person said them, so nobody is asked
    assert_eq!(w.claude_hears("mention-1", &format!("@Pri-Avatar {ASKED}"))["state"], "observed");
    let calls = w.conn.ok(json!({"op": "call.list"}))["calls"].take();
    assert_eq!(calls.as_array().unwrap().len(), 1, "{calls}");
    let id = text(&calls[0]["call_id"]).to_string();
    let short = &id[..7];
    wait_until(|| w.with("[peer reply from 'Pri-Avatar'") > 0 && w.with("[turn completed]") >= 2);
    assert!(waiting(&mut w.conn, &lico).is_empty());
    assert_eq!(window.ui().get("approval_bar"), Some(&Value::Null));
    for part in ["OWNER-AUTHORIZED", &format!("({short})"), "결정3:SLM-EMR", ASKED] {
        assert!(said(&w.log, &avatar, part), "{part}: {:?}", lines(&w.log, &avatar));
    }
    let kept = w.desk.state().join("registry/calls.json");
    assert_eq!(mode(&kept), 0o600);
    let kept: Value = serde_json::from_slice(&std::fs::read(&kept).unwrap()).unwrap();
    assert!(kept["calls"].as_array().unwrap().iter().any(|call| call["call_id"] == *id && call["owner_authorized"] == true), "{kept}");

    // the line of the call opens its tab
    let named = format!("call {short}");
    let begins = |line: &str| line.starts_with(">> [peer reply from 'Pri-Avatar'");
    let (x, y) = window.when(|u| drawn_line(u, |line| line.contains(&named)).filter(|_| shown(u).iter().any(|line| begins(line))).map(|(_, y)| (left(u) + 80.0, y)));
    window.click((x, y));
    let in_the_room = |u: &Value| u["calls"]["active_call"] == *id && !u["calls"]["detail"].is_null();
    let of_the_call = |list: &Value| list.as_array().unwrap().iter().any(|tab| tab["call_id"] == *id && tab["selected"] == true);
    let headed = |u: &Value| shown(u).iter().any(|line| line.contains("Relay Room"));
    let room = window.until(|u| in_the_room(u) && of_the_call(&u["calls"]["tabs"]) && u["calls"]["detail"]["entry_count"].as_i64() >= Some(2) && headed(u));
    let tabs = room["tabs"]["call_items"].as_array().unwrap();
    assert!(tabs.len() == 1 && tabs[0]["call_id"] == *id && text(&tabs[0]["label"]).split_whitespace().eq(["Relay"]), "{tabs:?}");
    assert!(!room["calls"]["hangup_rect"].is_null());

    // what the mouse marks there is copied; the column of the calls is at the left
    let middle = |n: usize| (room["layout"]["lines"][n][0].as_f64().unwrap() + room["layout"]["lines"][n][1].as_f64().unwrap()) / 2.0;
    let last = room["layout"]["lines"].as_array().unwrap().len() - 1;
    let chat_l = room["editor"]["rect"][0].as_f64().unwrap();
    let top0 = room["layout"]["lines"][0][0].as_f64().unwrap() + 4.0;
    window.drag((chat_l + 4.0, top0), (chat_l + 320.0, middle(last.min(2))), 4);
    let marked = window.until(|u| u["selection"].as_str().is_some_and(|marked| marked.contains("Relay Room")));
    assert_eq!(marked["calls"]["active_call"], *id);
    wait_until(|| window.display.selection_text("CLIPBOARD").is_some_and(|copied| copied.contains("Relay Room")));

    // the person speaks in the call
    let before = marked["calls"]["detail"]["entry_count"].as_i64();
    window.click(centre(&marked["editor"]["rect"]));
    window.type_text("@Pri-Avatar second check from call room");
    window.until(|u| text(&u["input"]).contains("second check from call room"));
    window.key("Return");
    let spoken = window.until(|u| u["calls"]["detail"]["entry_count"].as_i64() > before && shown(u).iter().any(|line| line.contains("second check from call room")));
    assert_eq!(spoken["input"], "");

    the_mark_and_the_head_lead_to_the_call(&mut w, &window, &id, &spoken);

    let back = window.until(|u| in_the_room(u) && of_the_call(&u["tabs"]["call_items"]));
    window.click(centre(&back["calls"]["hangup_rect"]));
    window.until(|u| {
        let detail = &u["calls"]["detail"];
        detail["paused"] == true && detail["status"] == "paused" && u["tabs"]["call_items"].as_array().unwrap().iter().any(|tab| tab["call_id"] == *id && tab["status"] == "paused")
    });
    // the same calls on the command line and over HTTP
    let listed = call(&w.desk, &["list"]);
    assert!(listed["ok"] == 1 && listed["calls"][0]["call_id"] == *id, "{listed}");
    let one = call(&w.desk, &["show", short]);
    assert!(one["ok"] == 1 && one["call"]["call_id"] == *id, "{one}");
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let doors = http::listening(w.desk.host_pid().unwrap());
    let get = |path: &str| doors.iter().map(|port| http::api(*port, &token, "GET", path, None)).find(|(status, _)| *status == 200).unwrap_or_else(|| panic!("{path}: {doors:?}")).1;
    let listed = get("/v1/calls");
    assert!(listed["ok"] == 1 && listed["calls"][0]["call_id"] == *id, "{listed}");
    let one = get(&format!("/v1/calls/{id}"));
    assert!(one["ok"] == 1 && one["call"]["paused"] == true, "{one}");
    let closed = call(&w.desk, &["close", &id]);
    assert!(closed["ok"] == 1 && closed["closed"] == true, "{closed}");
    assert_eq!(call(&w.desk, &["list"])["calls"], json!([]), "a closed call is listed no more");
}

/// The tab of each of the two sessions carries a mark, and the reader of the call has one line of it: both lead to the call. The tab of the call is seen beside every session and in front only
/// when it is asked for.
#[track_caller]
fn the_mark_and_the_head_lead_to_the_call(w: &mut Two, window: &Window, id: &str, u: &Value) {
    let (lico, avatar) = (w.claude.0.clone(), w.codex.0.clone());
    let side = &u["sidebar"];
    assert_eq!(side["tab_labels"], json!(["Directories", "Chats"]));
    assert!(side["calls_tab_rect"].is_null() && side.get("call_entries").is_none() && side.get("call_peer_starters").is_none(), "{side}");
    let tab = |session: &str| u["tabs"]["items"].as_array().unwrap().iter().find(|tab| tab["session"] == session).unwrap().clone();
    assert!(tab(&lico)["room"] == id && tab(&avatar)["room"] == id);
    assert!(text(&tab(&lico)["label"]).contains('⇄') && !tab(&lico)["mark_rect"].is_null(), "{}", tab(&lico));
    let only_seen = |u: &Value, session: &str| u["selected"] == session && u["calls"]["active_call"].is_null() && in_front(u) == [false];
    window.click(window.tab_body(&lico));
    window.until(|u| only_seen(u, &lico));

    window.click(window.tab_body(&avatar));
    window.until(|u| u["selected"] == *avatar && !shown(u).is_empty() && !u["layout"]["lines"].as_array().unwrap().is_empty());
    let head = |line: &str| line.starts_with(">> [lico call ");
    let (u, at, y) = window.when(|u| match drawn_line(u, head) {
        Some((at, y)) => Some((u.clone(), at, y)),
        None => {
            // the stand-in says all it was told again, so the line is above what is shown
            window.clicks((left(u) + 200.0, u["layout"]["chat_top"].as_f64().unwrap() + 150.0), 4, 1);
            None
        }
    });
    let next = shown(&u)[at + 1];
    assert!(!next.starts_with(">> ") || next.starts_with(">> ["), "what was said is read in the tab: {next}");
    window.click((left(&u) + 80.0, y));
    window.until(|u| u["calls"]["active_call"] == id && u["selection"].as_str().is_some_and(|marked| marked.contains("앞선 검수 문맥을 확인하고")));

    let (alone, _) = new_session(&mut w.conn, "claude", json!({"account": w.work, "mode": "auto", "name": "Alone"}));
    window.until(|u| u["tabs"]["items"].as_array().unwrap().iter().any(|tab| tab["session"] == *alone));
    for session in [&alone, &avatar, &lico] {
        window.click(window.tab_body(session));
        window.until(|u| only_seen(u, session));
    }
    window.click(centre(&window.tab(&lico)["mark_rect"]));
}

#[test]
fn an_exchange_ends_with_call_done_or_when_the_person_hangs_up_and_no_agent_opens_it_again() {
    let folder = Folder::new();
    let run = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = run.conn();
    let [a, b] = ["Pri-Lico", "Pri-Avatar"].map(|name| {
        let (session, _) = new_session(&mut conn, "claude", json!({"name": name}));
        tells(&mut conn, &session, "hello");
        texts_of(&run.log, &session, "[turn completed]");
        session
    });
    let doors = [&a, &b].map(|session| ToolDoor::of(folder.path(), session));
    let hello = |door: &ToolDoor| {
        let (status, said) = door.rpc("initialize", Some(json!({"protocolVersion": "2025-11-25"})), Some(1), &[]);
        assert_eq!(status, 200, "{said}");
        said["result"]["instructions"].as_str().unwrap_or_default().to_string()
    };
    let told = hello(&doors[0]);
    assert!(["OWNER-AUTHORIZED", "[peer reply from ...]", "[call done]"].iter().all(|part| told.contains(part)), "{told}");
    hello(&doors[1]);

    let started = conn.ok(json!({"op": "call.start", "from": a, "to": b}))["call"].take();
    assert_eq!(started["owner_authorized"], true);
    let id = text(&started["call_id"]).to_string();
    let now = |conn: &mut Conn| conn.ok(json!({"op": "call.get", "call": id}))["call"].take();
    conn.ok(json!({"op": "call.say", "call": id, "to": b, "text": "한 번만 더 확인하고 [call done]으로 마무리해줘."}));
    wait_until(|| said(&run.log, &b, "[call done]") && now(&mut conn)["active"] == false);
    assert_eq!(now(&mut conn)["paused"], false);

    // one that never ends by itself goes on: the rounds are counted and not limited, and nobody is asked
    tells(&mut conn, &a, &format!("tool:send {}", json!({"to": b, "text": format!("AUTO_CHAIN_TO:{b}")})));
    let round = |n: u32| format!("call {} round {n}]", &id[..7]);
    wait_until(|| said(&run.log, &a, &round(7)));
    assert_eq!(conn.ok(json!({"op": "call.hangup", "call": id}))["call"]["status"], "paused");
    for n in 1..8 {
        assert!(said(&run.log, &a, &round(n)), "{n}: {:?}", lines(&run.log, &a));
    }
    assert!(waiting(&mut conn, &a).is_empty());

    let refused = doors[1].tool("send", json!({"to": a, "text": "once more"}));
    assert!(refused["isError"] == true && text(&refused["content"][0]["text"]).starts_with("call_paused: "), "{refused}");
    assert_eq!(now(&mut conn)["paused"], true);
    let said = conn.ok(json!({"op": "call.say", "call": id, "to": b, "text": "이제 다시 해도 돼."}));
    assert_eq!(said["call"]["paused"], false, "the person opens it again");
}

#[test]
fn a_session_is_renamed_with_a_word_in_its_box_and_by_its_agent_and_agents_reach_each_other_by_name() {
    let mut w = two([None, None], &[]);
    w.conn.ok(json!({"op": "settings.set", "agent_talk": false})); // so that a question of an agent is asked
    let (claude, codex) = (w.claude.0.clone(), w.codex.0.clone());
    w.claude_hears("init-c", "ready-c");
    w.conn.ok(input(&codex, w.codex.1, "init-x", "ready-x"));
    texts_of(&w.log, &claude, "[turn completed]");
    texts_of(&w.log, &codex, "[turn completed]");
    let name = |conn: &mut Conn, session: &str| conn.session(session)["name"].as_str().map(str::to_string);

    let window = w.window();
    writes_in(&window, &codex);
    let before = lines(&w.log, &codex).len();
    window.type_text("/rename Codex-L");
    window.key("Return");
    wait_until(|| name(&mut w.conn, &codex).as_deref() == Some("Codex-L"));
    assert!(!lines(&w.log, &codex)[before..].iter().any(|line| line.contains("echo: /rename")), "the agent never hears it");
    // without a name it opens the field for one
    writes_in(&window, &claude);
    window.type_text("/rename");
    window.key("Return");
    window.until(|u| u["panel"]["text_entry"] == true && u["panel"]["title"].as_str().is_some_and(|title| title.contains("Rename")));
    window.type_text("Temp-Claude");
    window.key("Return");
    window.until(|u| u["panel"].is_null() && name(&mut w.conn, &claude).as_deref() == Some("Temp-Claude"));
    window.click(centre(&window.ui()["editor"]["rect"]));
    window.type_text("/rename --clear");
    window.key("Return");
    wait_until(|| name(&mut w.conn, &claude).is_none());
    w.claude_hears("rn-ipc", "/rename Initial-Claude");
    assert_eq!(name(&mut w.conn, &claude).as_deref(), Some("Initial-Claude"));

    const REPLY: &str = "[peer reply from 'Codex-L'";
    w.claude_hears("connect", "@Codex-L 안녕");
    wait_until(|| w.with(REPLY) > 0);
    let id = text(&w.conn.ok(json!({"op": "call.list"}))["calls"][0]["call_id"]).to_string();
    w.claude_hears("mcp-rn", r#"tool:rename {"name":"Claude-L"}"#);
    wait_until(|| name(&mut w.conn, &claude).as_deref() == Some("Claude-L"));
    let title = w.conn.ok(json!({"op": "call.get", "call": id}))["call"]["title"].take();
    assert!(text(&title).contains("Claude-L") && text(&title).contains("Codex-L"), "{title}");

    // the at sign is written as \u0040, so that the host does not take the words for the person's own call
    w.claude_hears("send-at", r#"tool:send {"to":"\u0040Codex-L","text":"도구 이름 전송 확인 [call done]"}"#);
    wait_until(|| said(&w.log, &codex, "도구 이름 전송 확인") && w.with(REPLY) >= 2);
    assert_eq!(w.conn.ok(json!({"op": "call.get", "call": id}))["call"]["active"], false);
    w.claude_hears("hist-at", r#"tool:history {"session":"\u0040Codex-L"}"#);
    let question = asked(&mut w.conn, &claude);
    assert!(question.iter().any(|one| text(&one["prompt"]).contains("Codex-L")), "{question:?}");
    w.conn.ok(answer(&claude, w.claude.1, &question[0]["approval_id"], "allow"));

    // a line of the agent that begins with a name is a call too, and one in a block of code is none
    let before = w.with(REPLY);
    let words = r#"say:["코드 예시:\n```\n\u0040Codex-L 코드블록안은무시\n```\n\u0040Codex-L 직접 멘션으로 오늘 서울 날씨 알려줘!"]"#;
    assert!(!words.contains('@'));
    w.claude_hears("line-at", words);
    wait_until(|| w.with(REPLY) > before);
    assert!(said(&w.log, &codex, "직접 멘션으로 오늘 서울 날씨 알려줘!"), "{:?}", lines(&w.log, &codex));
    assert!(!said(&w.log, &codex, "코드블록안은무시"), "{:?}", lines(&w.log, &codex));
    let cards = lines(&w.log, &claude).iter().filter(|line| line.starts_with(">> [⇄ call ")).count();
    assert!(cards >= 2, "{:?}", lines(&w.log, &claude));
}
