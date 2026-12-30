//! Stage test for `reports.read` and `lico report`: socket-only enforcement (HTTP `/v1` rejected), automatic-vs-manual reset on `automatic -> attended`, `automatic_since` filtering,
//! `자세히 보기` drill-down `items`, `said.sqlite` indexed conversation report, and protocol reply validation.

use lico_stage::{host, http, protocol, Folder, Start};
use serde_json::{json, Value};

fn seed_said_sqlite(state_dir: &std::path::Path, proj_dir: &std::path::Path, now: i64) {
    use std::os::unix::fs::PermissionsExt;
    let said_dir = state_dir.join("said");
    std::fs::create_dir_all(&said_dir).unwrap();
    let _ = std::fs::set_permissions(&said_dir, std::fs::Permissions::from_mode(0o700));
    let db_path = said_dir.join("said.sqlite");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let _ = std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o600));
    conn.execute_batch(
        "PRAGMA user_version = 1;
         CREATE TABLE IF NOT EXISTS talk (id INTEGER PRIMARY KEY AUTOINCREMENT, handle TEXT NOT NULL, aside INTEGER NOT NULL DEFAULT 0, next INTEGER NOT NULL, note TEXT NOT NULL,
             sub INTEGER NOT NULL DEFAULT 0, parent TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', folder TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL DEFAULT 0, gone INTEGER NOT NULL DEFAULT 0, begun INTEGER NOT NULL DEFAULT 0,
             UNIQUE (handle, aside));
         CREATE TABLE IF NOT EXISTS line (id INTEGER PRIMARY KEY AUTOINCREMENT, talk INTEGER NOT NULL, saying INTEGER NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL, person INTEGER NOT NULL, agents INTEGER NOT NULL, proof INTEGER NOT NULL, text TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS line_of_talk ON line (talk, saying);
         CREATE TABLE IF NOT EXISTS unit (id INTEGER PRIMARY KEY AUTOINCREMENT, first INTEGER NOT NULL, last INTEGER NOT NULL, bytes INTEGER NOT NULL, file TEXT NOT NULL, spans TEXT NOT NULL, folded INTEGER NOT NULL, stale INTEGER NOT NULL DEFAULT 0, gone INTEGER NOT NULL DEFAULT 0);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO talk (handle, aside, next, note, sub, parent, title, folder, at, gone, begun) VALUES (?1, 0, 5, ?2, 0, '', ?3, ?4, ?5, 0, 0)",
        rusqlite::params!["agy:stage-conv-1", format!("11 -p 1 10 {now}"), "Stage Indexed Talk", proj_dir.to_string_lossy().as_ref(), now],
    )
    .unwrap();
}

#[test]
fn reports_read_is_socket_only_tracks_auto_reset_and_matches_protocol() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let proj_dir = folder.join("project_a");
    std::fs::create_dir_all(&proj_dir).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    seed_said_sqlite(folder.path(), &proj_dir, now);

    let start = Start { sessions: 0, ..Start::default() }
        .arg("--text")
        .args(["--http-port", "auto", "--http-token-file"])
        .arg(&token_file);
    let run = host(&folder, start);
    let port = run.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let mut conn = run.conn();

    // 1. Socket-only enforcement: HTTP POST /v1 rejects `reports.read`.
    let (status_code, err_json) = http::api(port, &token, "POST", "/v1", Some(json!({"op": "reports.read"})));
    assert!(status_code == 400 && err_json["error"] == "bad_request", "reports.read must be refused over HTTP /v1: {status_code} {err_json}");

    // 2. Create 2 cards on project_a and answer 1 manually over the socket.
    let dir_s = proj_dir.to_string_lossy().into_owned();
    let c1 = conn.ok(json!({
        "op": "board.card.put", "dir": dir_s, "title": "Manual Pick", "body": "details",
        "options": ["A", "B"], "asker": "s1"
    }))["card"].as_i64().unwrap();
    conn.ok(json!({"op": "decision.answer", "dir": dir_s, "card": c1, "option": "B", "note": "safe", "via": "window"}));

    // 3. Attended mode: auto_on == false, auto_since == null, auto_since_count == 0, manual == 1.
    let rep = conn.ok(json!({"op": "reports.read", "period": "day", "limit": 20}));
    assert_eq!(protocol::reply("reports.read", &rep), [""; 0]);
    assert_eq!(rep["decisions"]["auto_on"], json!(false));
    assert_eq!(rep["decisions"]["auto_since"], Value::Null);
    assert_eq!(rep["decisions"]["auto_since_count"], json!(0));
    assert_eq!(rep["decisions"]["total"], json!({"manual": 1, "automatic": 0}));
    assert_eq!(rep["decisions"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(rep["decisions"]["items"][0]["title"], json!("Manual Pick"));
    assert_eq!(rep["conversations"]["ready"], json!(true));
    assert_eq!(rep["conversations"]["counts"]["day"], json!(1));
    assert_eq!(rep["conversations"]["items"][0]["title"], json!("Stage Indexed Talk"));

    // 4. Turn automatic ON -> decision.auto & status["automatic"] have on=true, matching since!=null, decided_since=0.
    let on_rep = conn.ok(json!({"op": "decision.auto", "on": true}));
    assert_eq!(on_rep["on"], json!(true));
    assert!(on_rep["since"].is_i64());
    assert_eq!(on_rep["decided_since"], json!(0));
    let st_on = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st_on), [""; 0]);
    assert_eq!(st_on["automatic"]["on"], json!(true));
    assert_eq!(st_on["automatic"]["since"], on_rep["since"]);
    assert_eq!(st_on["automatic"]["decided_since"], json!(0));

    // Turn automatic OFF -> attended: since=null, decided_since=0.
    let off_rep = conn.ok(json!({"op": "decision.auto", "on": false}));
    assert_eq!((off_rep["on"].clone(), off_rep["since"].clone(), off_rep["decided_since"].clone()), (json!(false), Value::Null, json!(0)));
    let st_off = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st_off), [""; 0]);
    assert_eq!(st_off["automatic"]["on"], json!(false));
    assert_eq!(st_off["automatic"]["since"], Value::Null);
    assert_eq!(st_off["automatic"]["decided_since"], json!(0));

    // 5. CLI `lico report --period day --json` matches protocol schema.
    let cli = run.cli(&["report", "--period", "day", "--json"]);
    assert!(cli.status.success(), "{cli:?}");
    let cli_rep: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(protocol::reply("reports.read", &cli_rep), [""; 0]);
    assert_eq!(cli_rep["decisions"]["total"], json!({"manual": 1, "automatic": 0}));
}
