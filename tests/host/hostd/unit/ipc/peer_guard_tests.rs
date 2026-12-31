use super::*;
use crate::handoff::Scratch;
use crate::session::Session;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

#[test]
fn parse_stat_ids_handles_spaces_and_nested_parens_in_comm() {
    let line = "4200 (claude (sub) worker) S 1000 1000 1000 0 -1 4194304";
    assert_eq!(parse_stat_ids(line), Some((1000, 1000, 1000)));
    assert_eq!(parse_stat_ids("broken line"), None);
}

#[test]
fn is_agent_descendant_detects_direct_nested_and_reparented_pgrp_and_bounds_hops() {
    let tree: HashMap<u32, (u32, u32, u32)> = HashMap::from([
        (500, (100, 500, 500)),  // running agent provider
        (501, (500, 500, 500)),  // bash child
        (502, (501, 500, 500)),  // grandchild running python/cli
        (503, (1, 500, 500)),    // reparented to init, still in agent's pgrp/sid
        (700, (100, 700, 700)),  // unrelated gui process
        (701, (700, 700, 700)),  // child of gui
        (800, (800, 800, 800)),  // self-cycle safety
    ]);
    let lookup = |p: u32| tree.get(&p).copied();
    assert!(is_agent_descendant(500, &[500], lookup));
    assert!(is_agent_descendant(501, &[500], lookup));
    assert!(is_agent_descendant(502, &[500], lookup));
    assert!(is_agent_descendant(503, &[500], lookup));
    assert!(!is_agent_descendant(700, &[500], lookup));
    assert!(!is_agent_descendant(701, &[500], lookup));
    assert!(!is_agent_descendant(800, &[500], lookup));
    assert!(!is_agent_descendant(502, &[], lookup));

    // Exceeding MAX_HOPS stops cleanly without infinite looping
    assert!(!is_agent_descendant(2000, &[1000], |p| Some((p - 1, p, p))));
}

#[test]
fn socket_connection_blocks_host_renew_and_session_focus_from_agent_session_peer() {
    let scratch = Scratch::new("peer_guard_socket");
    let shared = crate::test_shared::shared(&scratch.0);
    let mut sess = Session::new("s1111111111111111".into(), false, &shared.cfg.log_dir, 200, 20);
    sess.provider = "agy";
    sess.state = State::Running;
    sess.agent_pid = std::process::id();
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(sess)));

    let (server, mut client) = UnixStream::pair().unwrap();
    assert_eq!(peer_pid(&server), Some(std::process::id()));
    assert!(from_agent_session(&shared, peer_pid(&server)));
    assert_eq!(agent_session_id(&shared, peer_pid(&server)).as_deref(), Some("s1111111111111111"));

    let shared_bg = Arc::clone(&shared);
    let handle = std::thread::spawn(move || crate::ipc::connection(server, shared_bg));

    let mut reader = BufReader::new(client.try_clone().unwrap());
    let mut send = |req: Value| -> Value {
        writeln!(client, "{req}").unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };

    let focus_rep = send(json!({"op": "session.focus", "session": "s1111111111111111", "id": "f1"}));
    assert_eq!(focus_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "f1"}));

    let renew_rep = send(json!({"op": "host.renew", "build": "old", "exe": "/bin/true", "to": "new", "id": "r1"}));
    assert_eq!(renew_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "r1"}));

    let preview_rep = send(json!({"op": "preview.open", "path": "/tmp/a.pdf", "id": "p1"}));
    assert_eq!(preview_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "p1"}));

    let refresh_rep = send(json!({"op": "quota.refresh", "provider": "codex", "id": "qr1"}));
    assert_eq!(refresh_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "qr1"}));

    let reset_rep = send(json!({"op": "quota.reset", "provider": "codex", "id": "qs1"}));
    assert_eq!(reset_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "qs1"}));

    let write_rep = send(json!({"op": "folder.write", "folder": "/tmp", "name": "a.md", "content": "x", "id": "fw1"}));
    assert_eq!(write_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "fw1"}));

    // Read-only operations like status still work from inside an agent session
    let status_rep = send(json!({"op": "status", "id": "s1"}));
    assert_eq!(status_rep["ok"], json!(1));

    drop(reader);
    drop(client);
    handle.join().unwrap();
}
