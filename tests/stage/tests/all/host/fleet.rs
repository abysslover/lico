//! End-to-end stage tests for User-Approved Fleet Control (`M33-P75`):
//! - Human CLI `lico session pause-all` interrupts busy sessions without touching idle or archived ones.
//! - Human CLI `lico session renew-all --batch-size 1 --gap-ms 0 --wait` renews active unarchived sessions cleanly.
//! - Human CLI `lico session continue-stopped --to auto --gap-ms 0 --wait` detects auth/quota-stopped Claude
//!   sessions, picks `agy` automatically, and continues them with M33-P62 auto-resume.
//! - `lico fleet status | cancel` validate against protocol v1.
//! - Agent MCP `fleet` ALWAYS requires per-request human approval (`tool: "fleet"`, refuses `keep: true`),
//!   and loopback HTTP `POST /v1` refuses all `fleet.*` operations.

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
fn fleet_pause_renew_continue_stopped_and_mcp_approval_work_end_to_end() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let work = folder.folder("work");
    let start = Start::default()
        .args(Programs::new().with(&folder, "claude", &[]).with(&folder, "agy", &[]).args(&folder))
        .args(["--http-port", "auto", "--http-token-file"])
        .arg(&token_file);
    let run = host(&folder, start);
    let port = run.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let mut conn = run.conn();

    // 1) HTTP POST /v1 refuses all 5 fleet.* ops
    for op in ["fleet.pause", "fleet.renew", "fleet.continue_stopped", "fleet.status", "fleet.cancel"] {
        let (st, body) = http::api(port, &token, "POST", "/v1", Some(json!({"op": op})));
        assert!(st == 400 && body["error"] == "bad_request", "{op} -> {st} {body}");
    }

    // Create 3 Claude sessions: BusyOne, IdleOne, ArchivedOne
    let (busy_s, busy_gen) = new_session(&mut conn, "claude", json!({"name": "BusyOne", "cwd": &work}));
    let (idle_s, idle_gen) = new_session(&mut conn, "claude", json!({"name": "IdleOne", "cwd": &work}));
    let (arch_s, arch_gen) = new_session(&mut conn, "claude", json!({"name": "ArchOne", "cwd": &work}));

    for (sid, gen) in [(&busy_s, busy_gen), (&idle_s, idle_gen), (&arch_s, arch_gen)] {
        conn.ok(json!({"op": "input", "session": sid, "generation": gen, "request_id": format!("init-{sid}"), "text": "fix the build"}));
    }
    wait_until(|| {
        [&busy_s, &idle_s, &arch_s]
            .iter()
            .all(|sid| lines(&run.log, sid).iter().any(|l| l.contains("[turn completed]")) && conn.session(sid)["activity"] == "idle")
    });
    conn.ok(json!({"op": "session.archive", "session": &arch_s, "archived": true}));

    // 2) Start a long turn on BusyOne and run `lico session pause-all`
    conn.ok(json!({"op": "input", "session": &busy_s, "generation": busy_gen, "request_id": "slow-1", "text": "slow:900"}));
    wait_until(|| lines(&run.log, &busy_s).iter().any(|l| l.contains("tick 0")));
    let pause_out = run.cli(&["session", "pause-all", "--reason", "Stage 2"]);
    assert!(pause_out.status.success(), "{pause_out:?}");
    let pause_rep: Value = serde_json::from_slice(&pause_out.stdout).unwrap();
    assert_eq!(protocol::reply("fleet.pause", &pause_rep), [""; 0]);
    assert_eq!(pause_rep["status"], "paused");
    assert_eq!(pause_rep["total"], 2, "BusyOne + IdleOne (excludes ArchOne): {pause_rep}");
    assert_eq!(pause_rep["interrupted"], 1);
    assert_eq!(pause_rep["already_idle"], 1);
    wait_until(|| conn.session(&busy_s)["activity"] == "idle");

    // 3) Run `lico session renew-all --batch-size 1 --gap-ms 0 --wait`
    let renew_out = run.cli(&["session", "renew-all", "--batch-size", "1", "--gap-ms", "0", "--wait"]);
    assert!(renew_out.status.success(), "{renew_out:?}");
    let renew_st: Value = serde_json::from_slice(&renew_out.stdout).unwrap();
    assert_eq!(protocol::reply("fleet.status", &renew_st), [""; 0]);
    assert_eq!(renew_st["active"], false);
    assert_eq!(renew_st["job"]["phase"], "completed");
    assert_eq!(renew_st["job"]["total"], 2);
    assert_eq!(renew_st["job"]["succeeded"], 2, "{renew_st}");

    let status_out = run.cli(&["fleet", "status"]);
    assert!(status_out.status.success(), "{status_out:?}");
    assert_eq!(protocol::reply("fleet.status", &serde_json::from_slice(&status_out.stdout).unwrap()), [""; 0]);
    let cancel_out = run.cli(&["fleet", "cancel"]);
    assert!(cancel_out.status.success(), "{cancel_out:?}");
    let cancel_rep: Value = serde_json::from_slice(&cancel_out.stdout).unwrap();
    assert_eq!(protocol::reply("fleet.cancel", &cancel_rep), [""; 0]);
    assert_eq!(cancel_rep["cancelled"], false);

    // 4) Trigger auth failure on BusyOne -> `lico session continue-stopped --to auto --gap-ms 0 --wait` migrates it to agy!
    // First send one plain turn so the renewed session's deferred handoff opening is consumed before exact "authfail".
    wait_until(|| conn.session(&busy_s)["activity"] == "idle" && conn.session(&idle_s)["activity"] == "idle");
    let busy_gen2 = conn.session(&busy_s)["generation"].as_i64().unwrap();
    let done_before = lines(&run.log, &busy_s).iter().filter(|l| l.starts_with("[turn completed]")).count();
    conn.ok(json!({"op": "input", "session": &busy_s, "generation": busy_gen2, "request_id": "warmup-1", "text": "ping"}));
    wait_until(|| {
        lines(&run.log, &busy_s).iter().filter(|l| l.starts_with("[turn completed]")).count() > done_before
            && conn.session(&busy_s)["activity"] == "idle"
    });
    conn.ok(json!({"op": "input", "session": &busy_s, "generation": busy_gen2, "request_id": "auth-fail-1", "text": "authfail"}));
    wait_until(|| lines(&run.log, &busy_s).iter().any(|l| l.starts_with("[turn failed]")) && conn.session(&busy_s)["activity"] == "idle");

    let cont_out = run.cli(&["session", "continue-stopped", "--to", "auto", "--gap-ms", "0", "--wait"]);
    assert!(cont_out.status.success(), "{cont_out:?}");
    let cont_st: Value = serde_json::from_slice(&cont_out.stdout).unwrap();
    assert_eq!(protocol::reply("fleet.status", &cont_st), [""; 0]);
    assert_eq!(cont_st["job"]["phase"], "completed");
    assert_eq!(cont_st["job"]["target_provider"], "agy");
    assert_eq!(cont_st["job"]["total"], 1, "only stopped BusyOne selected: {cont_st}");
    assert_eq!(cont_st["job"]["succeeded"], 1, "{cont_st}");
    let new_agy = cont_st["job"]["results"][0]["new_session"].as_str().unwrap().to_string();
    assert_ne!(new_agy, busy_s);
    assert_eq!(conn.session(&new_agy)["provider"], "agy");
    wait_until(|| lines(&run.log, &new_agy).iter().any(|l| l.contains("did not finish its last turn")));

    // 5) Agent MCP fleet tool ALWAYS requires per-request approval even with agent_talk ON, and refuses keep: true
    conn.ok(json!({"op": "settings.set", "agent_talk": true}));
    let idle_gen2 = conn.session(&idle_s)["generation"].as_i64().unwrap();
    let door = ToolDoor::of(folder.path(), &idle_s);
    let (is_err, pending_rep) = call_tool(&door, "fleet", json!({"action": "pause", "reason": "agent test"}));
    assert!(!is_err && pending_rep["status"] == "pending", "{pending_rep}");
    let approval_id = pending_rep["approval_id"].as_i64().unwrap();

    let st = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st), [""; 0]);
    let row = st["sessions"].as_array().unwrap().iter().find(|s| s["session"] == idle_s).unwrap();
    assert_eq!(row["approvals"][0]["tool"], "fleet");

    assert_eq!(
        conn.refused(json!({"op": "approval.answer", "session": &idle_s, "generation": idle_gen2, "approval_id": approval_id, "answer": "allow", "keep": true})),
        "bad_request"
    );
    let allow_rep = conn.ok(json!({"op": "approval.answer", "session": &idle_s, "generation": idle_gen2, "approval_id": approval_id, "answer": "allow"}));
    assert_eq!(allow_rep["outcome"], "done");
    wait_until(|| lines(&run.log, &idle_s).iter().any(|l| l.contains("approved and done:") && l.contains("\"status\":\"paused\"")));

    // Denied MCP fleet request runs nothing and notifies caller
    let (is_err2, pending2) = call_tool(&door, "fleet", json!({"action": "renew", "batch_size": "2"}));
    assert!(!is_err2 && pending2["status"] == "pending", "{pending2}");
    let id2 = pending2["approval_id"].as_i64().unwrap();
    let deny_rep = conn.ok(json!({"op": "approval.answer", "session": &idle_s, "generation": idle_gen2, "approval_id": id2, "answer": "deny"}));
    assert_eq!(deny_rep["outcome"], "declined");
    wait_until(|| lines(&run.log, &idle_s).iter().any(|l| l.contains("declined: the person did not allow this")));
}
