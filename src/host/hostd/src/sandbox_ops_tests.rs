//! Tests of socket-only Sandbox Runner operations (`M29-P03`).

use super::{outside_state_dir, run_op, valid, NAMES};
use crate::handoff::Scratch;
use serde_json::{json, Map, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn req(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn ok(v: Value) -> bool {
    let r = req(v);
    valid(r["op"].as_str().unwrap(), &r)
}

#[test]
fn all_sandbox_ops_are_registered_and_socket_only() {
    assert_eq!(NAMES.len(), 9);
    for op in NAMES {
        assert!(crate::core::OPS.contains(&op), "{op} missing in core::OPS");
        assert!(crate::admin::SOCKET_ONLY_OPS.contains(&op), "{op} missing in SOCKET_ONLY_OPS");
    }
}

#[test]
fn strict_request_validation_rejects_unknown_fields_and_traversal() {
    assert!(ok(json!({"op": "sandbox.profiles"})));
    assert!(!ok(json!({"op": "sandbox.profiles", "extra": 1})));
    assert!(ok(json!({"op": "sandbox.list", "profile": "p1"})));
    assert!(!ok(json!({"op": "sandbox.list"})));
    assert!(ok(json!({"op": "sandbox.new", "profile": "p1", "job": "j1", "net": "off", "ssd": true})));
    assert!(!ok(json!({"op": "sandbox.new", "profile": "p1", "job": "../bad"})));
    assert!(ok(json!({"op": "sandbox.put", "profile": "p1", "job": "j1", "src": "/work/in.txt"})));
    assert!(!ok(json!({"op": "sandbox.put", "profile": "p1", "job": "j1", "src": "rel/in.txt"})));
    assert!(ok(json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "net": "allowlist", "timeout_secs": 30, "thinking": true, "prompt": "go"})));
    assert!(!ok(json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "timeout_secs": 181, "prompt": "go"})));
    assert!(ok(json!({"op": "sandbox.pull", "profile": "p1", "job": "j1", "dest": "/work/out", "file": "sub/a.txt", "force": true})));
    assert!(!ok(json!({"op": "sandbox.pull", "profile": "p1", "job": "j1", "dest": "/work/out", "file": "../secret"})));
    assert!(ok(json!({"op": "sandbox.tui_cmd", "profile": "p1", "job": "j1", "mode": "shell", "net": "web"})));
    assert!(!ok(json!({"op": "sandbox.tui_cmd", "profile": "p1", "job": "j1", "mode": "bash"})));
}

#[test]
fn outside_state_dir_blocks_direct_nested_and_symlinked_paths() {
    let scratch = Scratch::new("sbx_boundary");
    let state = scratch.0.join("state");
    let outside = scratch.0.join("outside");
    fs::create_dir_all(state.join("nested")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let state_file = state.join("accounts.json");
    fs::write(&state_file, "{}").unwrap();
    let outside_file = outside.join("ok.txt");
    fs::write(&outside_file, "ok").unwrap();
    let escape_link = outside.join("link_into_state");
    std::os::unix::fs::symlink(&state_file, &escape_link).unwrap();

    assert_eq!(outside_state_dir(&state, state.to_str().unwrap(), true).err(), Some("path_forbidden"));
    assert_eq!(outside_state_dir(&state, state_file.to_str().unwrap(), true).err(), Some("path_forbidden"));
    assert_eq!(outside_state_dir(&state, escape_link.to_str().unwrap(), true).err(), Some("path_forbidden"));
    assert_eq!(outside_state_dir(&state, state.join("new_dir/sub").to_str().unwrap(), false).err(), Some("path_forbidden"));
    assert_eq!(outside_state_dir(&state, outside.join("missing.txt").to_str().unwrap(), true).err(), Some("file_missing"));
    assert!(outside_state_dir(&state, outside_file.to_str().unwrap(), true).is_ok());
    assert!(outside_state_dir(&state, outside.join("new_pull_dir").to_str().unwrap(), false).is_ok());
}

#[test]
fn run_op_executes_valid_profile_and_enforces_state_dir_guard() {
    let scratch = Scratch::new("sbx_run_op");
    let state = scratch.0.join("state");
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let runner = scratch.0.join("runner.sh");
    fs::write(&runner, "#!/bin/sh\nprintf 'JOB_ID TIER NET OUTBOX PATH\\nj1 hdd off 0 /tmp/j1\\n'\n").unwrap();
    fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();
    let cfg = state.join("sandboxes.json");
    fs::write(&cfg, format!(r#"{{"profiles":[{{"id":"main","label":"Box","runner":"{}"}}]}}"#, runner.display())).unwrap();
    fs::set_permissions(&cfg, fs::Permissions::from_mode(0o600)).unwrap();

    let profs = run_op(&state, "sandbox.profiles", &req(json!({"op": "sandbox.profiles"}))).unwrap();
    assert_eq!(profs["profiles"][0]["id"], "main");
    let listed = run_op(&state, "sandbox.list", &req(json!({"op": "sandbox.list", "profile": "main"}))).unwrap();
    assert_eq!(listed["jobs"][0]["job_id"], "j1");
    let tui = run_op(&state, "sandbox.tui_cmd", &req(json!({"op": "sandbox.tui_cmd", "profile": "main", "job": "j1"}))).unwrap();
    assert!(tui["command"].as_str().unwrap().contains("'tui' 'j1'"));

    let bad = run_op(&state, "sandbox.put", &req(json!({"op": "sandbox.put", "profile": "main", "job": "j1", "src": cfg.to_str().unwrap()})));
    assert_eq!(bad.err(), Some("path_forbidden"));
}

#[test]
fn cli_sandbox_requests_match_sandbox_ops_validator() {
    let cwd = std::path::Path::new("/work/here");
    for args in [
        vec!["profiles"],
        vec!["list", "--profile", "p1"],
        vec!["new", "--profile", "p1", "--job", "j1", "--net", "off", "--ssd"],
        vec!["put", "--profile", "p1", "--job", "j1", "--src", "a.txt"],
        vec!["run", "--profile", "p1", "--job", "j1", "--timeout", "15", "--thinking", "solve it"],
        vec!["run", "--profile", "p1", "--job", "j1", "-"],
        vec!["inspect", "--profile", "p1", "--job", "j1"],
        vec!["pull", "--profile", "p1", "--job", "j1", "--dest", "out", "--file", "SUMMARY.md", "--force"],
        vec!["clean", "--profile", "p1", "--job", "j1", "--all"],
        vec!["tui-cmd", "--profile", "p1", "--job", "j1", "--mode", "shell", "--net", "allowlist"],
    ] {
        let got = lico_cli::sandbox_cli::request_with_stdin(&args, cwd, || "from-stdin".to_string()).unwrap();
        assert!(ok(got), "{args:?}");
    }
}
