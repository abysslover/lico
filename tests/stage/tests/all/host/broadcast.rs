//! End-to-end tests for user-approved active-session broadcast (`M33-P74`):
//! - Human external CLI (`lico session broadcast`) delivers immediately to active unarchived sessions,
//!   excludes archived sessions, respects `--folder-prefix`, reports disconnected sessions as `skipped`
//!   under `--include-disconnected`, and creates zero Call Rooms.
//! - Agent MCP `broadcast` ALWAYS queues a per-request human approval card (`tool: "broadcast"`) even when
//!   `agent_talk` is enabled, refuses `keep: true`, delivers exact body + structured summary on `allow`,
//!   and delivers nothing on `deny`.
//! - Loopback HTTP `POST /v1` refuses `transfer.broadcast` (`bad_request`).

use lico_stage::http::{self, ToolDoor};
use lico_stage::{host, lines, new_session, protocol, wait_until, Folder, Programs, Start};
use serde_json::{json, Value};

fn call_tool(door: &ToolDoor, name: &str, args: Value) -> (bool, Value) {
    let (status, body) = door.rpc("tools/call", Some(json!({"name": name, "arguments": args})), Some(1), &[]);
    assert_eq!(status, 200, "{status} {body}");
    let result = &body["result"];
    let is_err = result["isError"].as_bool().unwrap();
    let text = result["content"][0]["text"].as_str().unwrap();
    let parsed = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()));
    (is_err, parsed)
}

#[test]
fn human_cli_and_agent_mcp_broadcast_respect_approval_filters_and_socket_only_boundary() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let proj_a = folder.folder("proj_a");
    let proj_b = folder.folder("proj_b");
    let start = Start::default()
        .args(Programs::new().with(&folder, "claude", &[]).args(&folder))
        .args(["--http-port", "auto", "--http-token-file"])
        .arg(&token_file);
    let run = host(&folder, start);
    let port = run.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let mut conn = run.conn();

    // Create 4 Claude sessions: Sender, ActiveA, ArchivedA, DisconnectedA, plus ActiveB in another folder
    let (sender, sender_gen) = new_session(&mut conn, "claude", json!({"name": "Sender", "cwd": &proj_a}));
    let (active_a, _) = new_session(&mut conn, "claude", json!({"name": "ActiveA", "cwd": &proj_a}));
    let (archived_a, _) = new_session(&mut conn, "claude", json!({"name": "ArchivedA", "cwd": &proj_a}));
    let (disc_a, disc_gen) = new_session(&mut conn, "claude", json!({"name": "DiscA", "cwd": &proj_a}));
    let (active_b, _) = new_session(&mut conn, "claude", json!({"name": "ActiveB", "cwd": &proj_b}));

    // Wait for Claude stand-in to complete its opening turn before archiving / closing
    for (sid, gen) in [(&sender, sender_gen), (&archived_a, 1), (&disc_a, disc_gen)] {
        conn.ok(json!({"op": "input", "session": sid, "generation": gen, "request_id": format!("init-{sid}"), "text": "hi"}));
    }
    wait_until(|| {
        lines(&run.log, &archived_a).iter().any(|l| l.contains("[turn completed]"))
            && lines(&run.log, &sender).iter().any(|l| l.contains("[turn completed]"))
            && lines(&run.log, &disc_a).iter().any(|l| l.contains("[turn completed]"))
    });
    conn.ok(json!({"op": "session.archive", "session": &archived_a, "archived": true}));
    conn.ok(json!({"op": "session.close", "session": &disc_a, "generation": disc_gen}));
    wait_until(|| conn.session(&disc_a)["state"] == "disconnected");

    // 1) HTTP POST /v1 refuses transfer.broadcast as socket-only
    let (http_st, http_body) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "transfer.broadcast", "text": "nope"})));
    assert!(http_st == 400 && http_body["error"] == "bad_request", "{http_st} {http_body}");

    // 2) Human external CLI broadcast with --folder-prefix & --include-disconnected executes immediately
    let cli_out = run.cli(&[
        "session",
        "broadcast",
        "Human broadcast to proj_a",
        "--folder-prefix",
        proj_a.to_str().unwrap(),
        "--include-disconnected",
    ]);
    assert!(cli_out.status.success(), "{cli_out:?}");
    let cli_rep: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
    assert_eq!(protocol::reply("transfer.broadcast", &cli_rep), [""; 0]);
    assert_eq!(cli_rep["status"], "sent");
    assert_eq!(cli_rep["total"], 3, "Sender + ActiveA + DiscA (excludes ArchivedA and ActiveB): {cli_rep}");
    assert_eq!(cli_rep["sent"], 2);
    assert_eq!(cli_rep["skipped"], 1);
    assert_eq!(cli_rep["failed"], 0);
    wait_until(|| lines(&run.log, &active_a).iter().any(|l| l.contains("Human broadcast to proj_a")));
    assert!(!lines(&run.log, &archived_a).iter().any(|l| l.contains("Human broadcast to proj_a")));
    assert!(!lines(&run.log, &active_b).iter().any(|l| l.contains("Human broadcast to proj_a")));
    assert!(conn.ok(json!({"op": "call.list"}))["calls"].as_array().unwrap().is_empty(), "broadcast never opens Call Rooms");

    // 3) Agent MCP broadcast ALWAYS requires per-request approval even with agent_talk enabled
    conn.ok(json!({"op": "settings.set", "agent_talk": true}));
    let door = ToolDoor::of(folder.path(), &sender);
    let (is_err, pending_rep) = call_tool(&door, "broadcast", json!({"text": "Agent stage-2 notice"}));
    assert!(!is_err, "{pending_rep}");
    assert_eq!(pending_rep["status"], "pending");
    let approval_id = pending_rep["approval_id"].as_i64().unwrap();
    assert_eq!(pending_rep["target_count"], 2, "ActiveA and ActiveB (excludes Sender, ArchivedA, DiscA): {pending_rep}");

    let status = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &status), [""; 0]);
    let sender_row = status["sessions"].as_array().unwrap().iter().find(|s| s["session"] == sender).unwrap();
    let card = &sender_row["approvals"].as_array().unwrap()[0];
    assert_eq!(card["tool"], "broadcast");
    assert_eq!(card["approval_id"], approval_id);

    // keep: true ("Always allow") must be refused
    assert_eq!(
        conn.refused(json!({"op": "approval.answer", "session": &sender, "generation": sender_gen, "approval_id": approval_id, "answer": "allow", "keep": true})),
        "bad_request"
    );

    // Approve once -> delivers to ActiveA & ActiveB, notifies Sender with structured JSON summary
    let answered = conn.ok(json!({"op": "approval.answer", "session": &sender, "generation": sender_gen, "approval_id": approval_id, "answer": "allow"}));
    assert_eq!(answered["outcome"], "done");
    wait_until(|| {
        lines(&run.log, &active_a).iter().any(|l| l.contains("Agent stage-2 notice"))
            && lines(&run.log, &active_b).iter().any(|l| l.contains("Agent stage-2 notice"))
            && lines(&run.log, &sender).iter().any(|l| l.contains("approved and done:") && l.contains("\"sent\":2"))
    });
    assert!(!lines(&run.log, &archived_a).iter().any(|l| l.contains("Agent stage-2 notice")));
    assert!(conn.ok(json!({"op": "call.list"}))["calls"].as_array().unwrap().is_empty());

    // 4) Denied agent MCP broadcast delivers nothing and notifies Sender
    let (is_err2, pending2) = call_tool(&door, "broadcast", json!({"text": "Denied broadcast body"}));
    assert!(!is_err2 && pending2["status"] == "pending", "{pending2}");
    let id2 = pending2["approval_id"].as_i64().unwrap();
    let denied = conn.ok(json!({"op": "approval.answer", "session": &sender, "generation": sender_gen, "approval_id": id2, "answer": "deny"}));
    assert_eq!(denied["outcome"], "declined");
    wait_until(|| lines(&run.log, &sender).iter().any(|l| l.contains("declined: the person did not allow this broadcast")));
    assert!(!lines(&run.log, &active_a).iter().any(|l| l.contains("Denied broadcast body")));
}
