//! Control-plane parity across Unix socket, CLI, and loopback HTTP (`/v1`, REST routes): capabilities inventory, accounts, sessions, history, search, events,
//! rejection of socket-only ops & malformed queries over HTTP, and call rooms.

use lico_stage::{echoes, host, http, protocol, repo, wait_until, Folder, Start};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn start_http_host(folder: &Folder, sessions: u32, history: u32, retain: u32) -> (lico_stage::Host, u16, String) {
    let token_file = folder.join("http.token");
    let start = Start { sessions, history, retain, ..Start::default() }
        .arg("--text")
        .args(["--http-port", "auto", "--http-token-file"])
        .arg(&token_file);
    let run = host(folder, start);
    let port = run.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    (run, port, token)
}

fn without_id(v: &Value) -> Value {
    let mut m = v.as_object().unwrap().clone();
    m.remove("id");
    Value::Object(m)
}

#[test]
fn capabilities_matches_across_socket_cli_and_http() {
    let folder = Folder::new();
    let (run, port, token) = start_http_host(&folder, 1, 5, 50);
    let mut conn = run.conn();

    let sock_cap = conn.ok(json!({"op": "capabilities", "id": "cap-sock"}));
    assert_eq!(protocol::reply("capabilities", &sock_cap), [""; 0]);
    assert_eq!(sock_cap["id"], "cap-sock");
    assert_eq!(sock_cap["protocol"], 1);
    let manifest = std::fs::read_to_string(repo().join("src/host/lico/Cargo.toml")).unwrap();
    assert_eq!(sock_cap["version"], lico_xtask::toml::parse(&manifest).unwrap()["package"]["version"]);

    let ops: Vec<&str> = sock_cap["ops"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for required in ["capabilities", "account.rename", "session.mode", "call.list", "call.get", "call.start", "call.say", "call.hangup", "call.close"] {
        assert!(ops.contains(&required), "missing op {required} in {ops:?}");
    }

    let expected_socket_only = [
        "host.renew", "subscribe", "unsubscribe", "view.attach", "clipboard.write", "clipboard.done", "picture.slot", "files.place", "preview.open", "folder.write",
        "account.keys", "account.keys.set", "account.keys.entries", "account.keys.verify", "address.open", "session.focus", "transfer.broadcast",
        "fleet.pause", "fleet.renew", "fleet.continue_stopped", "fleet.status", "fleet.cancel",
        "terminal.open", "terminal.list", "terminal.close", "terminal.input", "terminal.resize", "terminal.watch", "terminal.text",
        "project.show", "project.move", "project.migrate", "session.move",
        "board.show", "board.cards", "board.card.get", "board.card.put", "board.card.withdraw", "board.note.get", "board.note.put", "board.search", "board.check", "board.aside", "board.purge",
        "decision.list", "decision.get", "decision.answer", "decision.change", "decision.auto", "reports.read", "quota.refresh", "quota.reset",
        "sandbox.profiles", "sandbox.list", "sandbox.new", "sandbox.put", "sandbox.run", "sandbox.inspect", "sandbox.pull", "sandbox.clean", "sandbox.tui_cmd",
        "provider.install", "provider.install.status", "provider.install.cancel",
    ];
    assert_eq!(sock_cap["socket_only_ops"], json!(&expected_socket_only[..]));

    let mcp_tools: BTreeSet<&str> = sock_cap["mcp_tools"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let expected_tools = BTreeSet::from([
        "sessions", "send", "broadcast", "fleet", "create", "history", "read_handoff", "rename", "capture", "clipboard_read", "clipboard_write", "computer", "pane", "llm_endpoints", "decision",
    ]);
    assert_eq!(mcp_tools, expected_tools);

    let routes: Vec<&str> = sock_cap["http_routes"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for route in [
        "POST /v1", "GET /v1/capabilities", "GET /v1/accounts", "POST /v1/accounts", "GET /v1/sessions/<id>/history", "GET /v1/search",
        "GET /v1/calls", "POST /v1/calls", "GET /v1/calls/<id>", "POST /v1/calls/<id>/say", "POST /v1/calls/<id>/hangup", "POST /v1/calls/<id>/close",
    ] {
        assert!(routes.contains(&route), "missing route {route} in {routes:?}");
    }

    assert_eq!(sock_cap["limits"]["max_request"].as_u64(), Some(protocol::MAX_REQUEST as u64));
    assert_eq!(sock_cap["limits"]["max_input_text"].as_u64(), Some(protocol::MAX_INPUT_TEXT as u64));
    assert_eq!(sock_cap["limits"]["retain"], 50);
    assert_eq!(sock_cap["limits"]["font_px_min"], 12);
    assert_eq!(sock_cap["limits"]["font_px_max"], 20);

    let cli_run = run.cli(&["capabilities"]);
    assert!(cli_run.status.success(), "{cli_run:?}");
    let cli_cap: Value = serde_json::from_slice(&cli_run.stdout).unwrap();
    assert_eq!(protocol::reply("capabilities", &cli_cap), [""; 0]);

    let (st_get, get_cap) = http::api(port, &token, "GET", "/v1/capabilities", None);
    assert_eq!(st_get, 200);
    assert_eq!(protocol::reply("capabilities", &get_cap), [""; 0]);

    let (st_post, post_cap) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "capabilities", "id": "cap-http"})));
    assert_eq!(st_post, 200);
    assert_eq!(protocol::reply("capabilities", &post_cap), [""; 0]);
    assert_eq!(post_cap["id"], "cap-http");

    let base = without_id(&sock_cap);
    assert_eq!(cli_cap, base);
    assert_eq!(get_cap, base);
    assert_eq!(without_id(&post_cap), base);
}

#[test]
fn loopback_http_parity_for_accounts_sessions_history_search_and_post_v1() {
    let folder = Folder::new();
    let (run, port, token) = start_http_host(&folder, 1, 6, 30);
    let sid = run.sessions[0].clone();
    let mut conn = run.conn();

    let (status, created) = http::api(port, &token, "POST", "/v1/accounts", Some(json!({"provider": "claude", "label": "Ops Initial"})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("account.create", &created), [""; 0]);
    let aid = created["account"].as_str().unwrap().to_string();

    let (status, renamed) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "account.rename", "account": aid, "label": "Ops Primary"})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("account.rename", &renamed), [""; 0]);
    assert_eq!(renamed["label"], "Ops Primary");

    let (status, listed) = http::api(port, &token, "GET", "/v1/accounts", None);
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("account.list", &listed), [""; 0]);
    assert!(listed["accounts"].as_array().unwrap().iter().any(|a| a["account"] == aid && a["label"] == "Ops Primary"));

    let (status, settings_upd) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "settings.set", "group_by": "workspace", "font_px": 16})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("settings.set", &settings_upd), [""; 0]);
    assert_eq!(settings_upd["settings"]["group_by"], "workspace");
    assert_eq!(settings_upd["settings"]["font_px"], 16);

    let (status, s_ren) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "session.rename", "session": sid, "name": "parity session"})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("session.rename", &s_ren), [""; 0]);

    let (status, s_place) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "session.place", "session": sid})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("session.place", &s_place), [""; 0]);
    assert_eq!(s_place, conn.ok(json!({"op": "session.place", "session": sid})));

    let (status, inp) = http::api(
        port,
        &token,
        "POST",
        "/v1",
        Some(json!({"op": "input", "session": sid, "generation": 1, "request_id": "v1-in-1", "text": "needle phrase 42"})),
    );
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("input", &inp), [""; 0]);
    wait_until(|| echoes(&run.log, &sid).iter().any(|e| e == "needle phrase 42"));

    let (status, hist_get) = http::api(port, &token, "GET", &format!("/v1/sessions/{sid}/history?before=9999&limit=20"), None);
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("history", &hist_get), [""; 0]);
    let (status, hist_post) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "history", "session": sid, "before": 9999, "limit": 20})));
    assert_eq!(status, 200);
    assert_eq!(hist_post, hist_get);
    assert_eq!(hist_get, conn.ok(json!({"op": "history", "session": sid, "before": 9999, "limit": 20})));

    let (status, search_get) = http::api(port, &token, "GET", &format!("/v1/search?q=needle+phrase+42&session={sid}&limit=10"), None);
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("session.search", &search_get), [""; 0]);
    assert!(!search_get["matches"].as_array().unwrap().is_empty());
    let (status, search_post) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "session.search", "query": "needle phrase 42", "session": sid, "limit": 10})));
    assert_eq!(status, 200);
    assert_eq!(search_post, search_get);

    let (status, ev_ok) = http::api(port, &token, "GET", &format!("/v1/sessions/{sid}/events?after=-1"), None);
    assert!(status == 200 && ev_ok["gap"] == false && !ev_ok["events"].as_array().unwrap().is_empty(), "{ev_ok}");
    let (status, ev_gap) = http::api(port, &token, "GET", &format!("/v1/sessions/{sid}/events?after=999999"), None);
    assert!(status == 200 && ev_gap["gap"] == true && ev_gap.get("snapshot").is_some(), "{ev_gap}");
}

#[test]
fn post_v1_rejects_socket_only_attachment_and_malformed_queries() {
    let folder = Folder::new();
    let (run, port, token) = start_http_host(&folder, 1, 2, 100_000);
    let sid = run.sessions[0].clone();

    let socket_only = [
        json!({"op": "subscribe", "session": sid, "after": -1}),
        json!({"op": "unsubscribe", "session": sid}),
        json!({"op": "view.attach", "session": sid, "kind": "cli"}),
        json!({"op": "clipboard.write", "kind": "text", "text": "secret"}),
        json!({"op": "clipboard.done", "req": "r1", "ok": true}),
        json!({"op": "picture.slot"}),
        json!({"op": "session.move", "session": sid, "generation": 1, "dir": "/tmp"}),
        json!({"op": "project.migrate", "from": "/tmp/a", "dir": "/tmp/b"}),
        json!({"op": "session.focus", "session": sid}),
        json!({"op": "transfer.broadcast", "text": "hello all"}),
        json!({"op": "fleet.pause"}),
        json!({"op": "fleet.renew"}),
        json!({"op": "fleet.continue_stopped"}),
        json!({"op": "fleet.status"}),
        json!({"op": "fleet.cancel"}),
        json!({"op": "reports.read"}),
        json!({"op": "quota.refresh", "provider": "codex"}),
        json!({"op": "quota.reset", "provider": "codex"}),
        json!({"op": "folder.write", "folder": "/tmp", "name": "a.md", "content": "hi"}),
        json!({"op": "input", "session": sid, "generation": 1, "request_id": "att-1", "text": "hi", "attachment": "paste0001.png"}),
    ];
    for payload in socket_only {
        let (status, body) = http::api(port, &token, "POST", "/v1", Some(payload.clone()));
        assert!(status == 400 && body["error"] == "bad_request", "{payload} -> {status} {body}");
    }

    let (status, body) = http::api(port, &token, "POST", "/v1", Some(json!({"v": 2, "op": "status"})));
    assert!(status == 400 && body["error"] == "version_unsupported", "{status} {body}");

    let (status, body) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "no.such.op"})));
    assert!(status == 404 && body["error"] == "unknown_op", "{status} {body}");

    let (status, _) = http::api(port, &token, "GET", "/v1", None);
    assert_eq!(status, 405);

    let bad_paths = [
        "/v1/search".to_string(),
        "/v1/search?q=%ZZ".to_string(),
        "/v1/search?q=ok&extra=1".to_string(),
        format!("/v1/sessions/{sid}/history"),
        format!("/v1/sessions/{sid}/history?before=-1"),
        format!("/v1/sessions/{sid}/history?before=10&limit=999"),
    ];
    for bad in bad_paths {
        let (status, body) = http::api(port, &token, "GET", &bad, None);
        assert!(status == 400 && body["error"] == "bad_request", "{bad} -> {status} {body}");
    }
}

#[test]
fn call_room_parity_across_socket_cli_and_http() {
    let folder = Folder::new();
    let (run, port, token) = start_http_host(&folder, 2, 2, 100_000);
    let (s1, s2) = (run.sessions[0].clone(), run.sessions[1].clone());
    let mut conn = run.conn();
    conn.ok(json!({"op": "session.rename", "session": s1, "name": "Pri-Lico"}));
    conn.ok(json!({"op": "session.rename", "session": s2, "name": "Pri-Avatar"}));

    let (status, started) = http::api(port, &token, "POST", "/v1/calls", Some(json!({"from": s1, "to": s2, "text": "초기 호출 테스트"})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("call.start", &started), [""; 0]);
    let cid = started["call"]["call_id"].as_str().unwrap().to_string();
    assert_eq!(started["call"]["title"], "Pri-Lico / Pri-Avatar");

    let cli_list = run.cli(&["call", "list"]);
    assert!(cli_list.status.success(), "{cli_list:?}");
    let listed: Value = serde_json::from_slice(&cli_list.stdout).unwrap();
    assert_eq!(protocol::reply("call.list", &listed), [""; 0]);
    let ids: Vec<&str> = listed["calls"].as_array().unwrap().iter().filter_map(|c| c["call_id"].as_str()).collect();
    assert_eq!(ids, [cid.as_str()]);

    let (status, said) = http::api(port, &token, "POST", &format!("/v1/calls/{cid}/say"), Some(json!({"text": "사람 중재 메시지"})));
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("call.say", &said), [""; 0]);

    let cli_show = run.cli(&["call", "show", &cid[..7]]);
    assert!(cli_show.status.success(), "{cli_show:?}");
    let shown: Value = serde_json::from_slice(&cli_show.stdout).unwrap();
    assert_eq!(protocol::reply("call.get", &shown), [""; 0]);
    assert!(shown["call"]["entries"].as_array().unwrap().len() >= 2);

    let cli_hang = run.cli(&["call", "hangup", &cid]);
    assert!(cli_hang.status.success(), "{cli_hang:?}");
    let hung: Value = serde_json::from_slice(&cli_hang.stdout).unwrap();
    assert_eq!(protocol::reply("call.hangup", &hung), [""; 0]);
    assert_eq!(hung["call"]["status"], "paused");

    let (status, closed) = http::api(port, &token, "POST", &format!("/v1/calls/{cid}/close"), None);
    assert_eq!(status, 200);
    assert_eq!(protocol::reply("call.close", &closed), [""; 0]);
    assert_eq!(closed["closed"], true);

    let (status, missing) = http::api(port, &token, "GET", "/v1/calls/c00000000", None);
    assert!(status == 404 && missing["error"] == "unknown_call", "{status} {missing}");
}
