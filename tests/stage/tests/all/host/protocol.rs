//! What the host answers keeps to `spec/protocol`, and what does not keep to it is refused.

use lico_stage::protocol::{self, MAX_REQUEST};
use lico_stage::{host, Conn, Ends, Folder, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

#[test]
fn unknown_fields_and_requests_that_are_too_large_are_refused() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 2, history: 100, retain: 50, ..Start::default() });
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&run.socket), mode(folder.path())), (0o600, 0o700));
    let mut conn = run.conn();
    let hello = conn.ok(json!({"op": "hello"}));
    assert_eq!(protocol::reply("hello", &hello), [""; 0]);
    assert_eq!((&hello["protocol"], &hello["max_request"], &hello["retain"]), (&json!(1), &json!(MAX_REQUEST), &json!(50)));
    let status = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &status), [""; 0]);
    let ids: Vec<&str> = status["sessions"].as_array().unwrap().iter().map(|s| s["session"].as_str().unwrap()).collect();
    // the ids say nothing and are random: unlike, long, and no index
    assert!(ids.len() == 2 && ids[0] != ids[1] && ids.iter().all(|id| id.len() >= 17), "{ids:?}");
    assert_eq!(conn.ok(json!({"op": "status", "id": "req-1"}))["id"], "req-1");
    let sid = ids[0];
    let expected = [
        (json!({"op": "status", "extra": 1}), "bad_request"),
        (json!({"op": "subscribe", "session": sid, "after": 0, "snapshot": "yes"}), "bad_request"),
        (json!({"op": "subscribe", "session": sid}), "bad_request"),
        (json!({"op": "snapshot"}), "bad_request"),
        (json!({"op": "subscribe", "session": sid, "after": true}), "bad_request"),
        (json!({"v": 2, "op": "status"}), "version_unsupported"),
        (json!({"op": "nope"}), "unknown_op"),
        (json!({"op": "snapshot", "session": "s0000000000000000"}), "unknown_session"),
        (json!({"op": "subscribe", "session": sid, "after": 0, "generation": 99}), "stale_generation"),
    ];
    for (request, code) in expected {
        let reply = conn.call(request.clone());
        assert_eq!(protocol::refusal(&reply), [""; 0], "{request} -> {reply}");
        assert_eq!(reply["error"], code, "{request}");
    }
    // what was refused did nothing
    assert!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().all(|s| s["subscribers"] == 0));
    let mut bad = run.conn();
    bad.sock.write_all(b"not json\n").unwrap();
    assert_eq!(bad.read()["error"], "bad_request");
    let mut big = run.conn();
    let _ = big.sock.write_all(&vec![b'x'; MAX_REQUEST + 4096]); // it may be cut off while it still sends
    let _ = big.sock.write_all(b"\n");
    match big.try_read() {
        Ok(said) => {
            assert_eq!(said["error"], "too_large");
            assert_eq!(big.try_read(), Err(Ends::Closed));
        }
        Err(why) => assert_eq!(why, Ends::Closed, "a request that is too large closes the connection"),
    }
}

fn records(conn: &mut Conn, count: usize) -> Vec<i64> {
    let mut got = Vec::new();
    while got.len() < count {
        let event = conn.read();
        assert_eq!(protocol::event(&event), [""; 0], "{event}");
        if event["ev"] == "rec" {
            got.push(event["seq"].as_i64().unwrap());
        }
    }
    got
}

#[track_caller]
fn one_after_another(seqs: &[i64], from: &Value) {
    let from = from.as_i64().unwrap();
    assert!(seqs.iter().copied().eq(from..from + seqs.len() as i64), "from {from}: {seqs:?}");
}

#[test]
fn a_cursor_leaves_no_gap_and_brings_nothing_twice() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, producing: 1, rate: 200, history: 300, retain: 50, ..Start::default() });
    let sid = &run.sessions[0];
    let mut conn = run.conn();
    let begun = conn.ok(json!({"op": "subscribe", "session": sid, "after": -1, "snapshot": true}));
    assert_eq!(protocol::reply("subscribe", &begun), [""; 0]);
    let after_the_snapshot = |reply: &Value| reply["from"].as_i64() == reply["snapshot"]["seq"].as_i64().map(|seq| seq + 1);
    assert!(begun["gap"] == true && after_the_snapshot(&begun), "{begun}");
    let seen = records(&mut conn, 60);
    one_after_another(&seen, &begun["from"]);
    let left = conn.ok(json!({"op": "unsubscribe", "session": sid})); // records that waited already may come before it
    assert_eq!(protocol::reply("unsubscribe", &left), [""; 0]);
    // attached again after the last one seen: it goes on right after it
    let mut again = run.conn();
    let cursor = seen[59];
    let reply = again.ok(json!({"op": "subscribe", "session": sid, "after": cursor}));
    assert!(reply["gap"] == false && reply["from"] == cursor + 1, "{reply}");
    one_after_another(&records(&mut again, 30), &reply["from"]);
    // a cursor older than what is kept, or from the future, is a gap with a snapshot
    std::thread::sleep(std::time::Duration::from_millis(500));
    for stale in [0, 1_000_000_000] {
        let gap = run.conn().ok(json!({"op": "subscribe", "session": sid, "after": stale}));
        assert!(gap["gap"] == true && after_the_snapshot(&gap), "{gap}");
    }
}

#[test]
fn more_connections_and_sessions_than_the_host_takes_are_told_that_it_is_busy_and_the_others_are_served() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, history: 1, ..Start::default() }.args(["--max-connections", "12", "--max-sessions", "3"]));
    let mut first = run.conn();
    first.ok(json!({"op": "hello"}));
    let made: Vec<Value> = (0..6).map(|_| first.call(json!({"op": "session.create", "kind": "synthetic", "history": 1, "rate": 0}))["error"].clone()).collect();
    assert_eq!(json!(made), json!([null, null, "busy", "busy", "busy", "busy"]));
    assert_eq!(first.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len(), 3);
    let mut more: Vec<Conn> = (0..14).map(|_| run.conn()).collect();
    for conn in &mut more[11..] {
        assert_eq!(conn.read()["error"], "busy"); // the first and eleven more are the twelve
    }
    first.ok(json!({"op": "hello"}));
    more[10].ok(json!({"op": "hello"}));
}

/// The names of models are one rule in two places: the protocol, here, and the host (`settings_record_tests.rs` of `lico-host-fs`). Both read the same table.
#[test]
fn a_model_is_named_as_the_shared_table_says() {
    let table: Value = serde_json::from_str(include_str!("../../../../fixtures/model_names.json")).unwrap();
    let names = |kind: &str| -> Vec<(String, String)> {
        let text = |e: &Value| e["text"].as_str().map(str::to_string).unwrap_or_else(|| e["unit"].as_str().unwrap().repeat(e["times"].as_u64().unwrap() as usize));
        table[kind].as_array().unwrap().iter().map(|e| (text(e), e["why"].as_str().unwrap().to_string())).collect()
    };
    let refused = |name: &str| !protocol::request(&json!({"op": "session.create", "kind": "claude", "model": name})).is_empty();
    let (valid, invalid) = (names("valid"), names("invalid"));
    assert!(valid.len() >= 8 && invalid.len() >= 20);
    assert_eq!(valid.iter().filter(|(name, _)| refused(name)).collect::<Vec<_>>(), [&(String::new(), String::new()); 0]);
    assert_eq!(invalid.iter().filter(|(name, _)| !refused(name)).collect::<Vec<_>>(), [&(String::new(), String::new()); 0]);
    // both sides of the limit are in the table
    assert!([60, 61].iter().all(|length| valid.iter().chain(&invalid).any(|(name, _)| name.len() == *length)));
}

/// The checker itself: each kind of fault is seen, and named where it is.
#[test]
fn a_message_that_does_not_keep_to_the_protocol_is_seen() {
    let right = json!({"op": "session.create", "kind": "claude", "cwd": "/tmp", "name": "one", "model": "opus"});
    assert_eq!(protocol::request(&right), [""; 0]);
    let with = |name: &str, value: Value| {
        let mut message = right.clone();
        message[name] = value;
        protocol::request(&message)
    };
    for (name, value, says) in [
        ("kind", json!("other"), "none of"),
        ("cwd", json!(7), "expected"),
        ("cwd", json!("/a\nb"), "control characters"),
        ("cwd", json!("/a\u{202e}b"), "not seen"),
        ("name", json!("x".repeat(61)), "longer than 60"),
        ("name", json!(" \u{2800} "), "shows nothing"),
        ("model", json!("-x"), "a letter or digit first"),
        ("effort", json!("High"), "small letters"),
        ("nothing", json!(1), "unknown field"),
        ("id", json!("x".repeat(65)), "$.id"),
        ("v", json!(2), "$.v"),
    ] {
        let faults = with(name, value.clone());
        assert!(faults.len() == 1 && faults[0].contains(name) && faults[0].contains(says), "{name} {value}: {faults:?}");
    }
    let faults = |message: Value| protocol::request(&message).join("; ");
    assert!(faults(json!({"op": "session.create"})).contains("$.kind: missing"));
    assert!(faults(json!({"op": "settings.set"})).contains("at least one"));
    assert!(faults(json!({"op": "transfer.send", "kind": "conversation"})).contains("$.from: missing"));
    assert_eq!(protocol::request(&json!({"op": "transfer.broadcast", "text": "hello", "folder_prefix": "/work", "include_disconnected": true})), [""; 0]);
    assert!(faults(json!({"op": "transfer.broadcast"})).contains("$.text: missing"));
    assert!(faults(json!({"op": "transfer.broadcast", "text": "hello", "from": "s1"})).contains("$.from: unknown field"));
    assert_eq!(protocol::request(&json!({"op": "fleet.pause", "folder_prefix": "/work", "reason": "sync"})), [""; 0]);
    assert_eq!(protocol::request(&json!({"op": "fleet.renew", "batch_size": 2, "gap_ms": 1000})), [""; 0]);
    assert_eq!(protocol::request(&json!({"op": "fleet.continue_stopped", "to": "auto", "from": "claude", "batch_size": 1})), [""; 0]);
    assert_eq!(protocol::request(&json!({"op": "fleet.status"})), [""; 0]);
    assert_eq!(protocol::request(&json!({"op": "fleet.cancel"})), [""; 0]);
    assert!(faults(json!({"op": "fleet.renew", "batch_size": 9})).contains("$.batch_size"));
    assert!(faults(json!({"op": "session.chats", "cwd": "/tmp", "global": true})).contains("mutually exclusive"));
    assert!(protocol::refusal(&json!({"v": 1, "ok": 0, "error": "no_such_word"}))[0].starts_with("$.error"));
    assert!(protocol::event(&json!({"v": 1, "ev": "other"}))[0].contains("unknown event"));
    assert!(protocol::reply("hello", &json!({"v": 1, "ok": 0})).iter().any(|fault| fault.starts_with("$.ok")));
    // inside a list and a shape several operations share
    let task = json!({"what": "wait", "kind": "nothing", "since": -1});
    let status = json!({"v": 1, "ok": 1, "sessions": [{"background_tasks": [task]}]});
    let said = protocol::reply("status", &status).join("; ");
    assert!(said.contains("$.sessions[0].background_tasks[0].kind: ") && said.contains("$.sessions[0].background_tasks[0].since: -1 is below 0"), "{said}");
}
