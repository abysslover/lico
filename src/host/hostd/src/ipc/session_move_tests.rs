//! Unit tests for `session.move`: request validation, movability guards, retargeting, in-place restart, and rollback.

use super::*;
use crate::handoff::Scratch;
use crate::session::{Session, State};
use serde_json::json;

#[test]
fn valid_accepts_required_fields_and_optional_mode_and_refuses_bad_shapes() {
    let ok = |v: Value| valid(v.as_object().unwrap());
    assert!(ok(json!({"op": "session.move", "session": "s1", "generation": 1, "dir": "/work/b"})));
    for mode in ["auto", "in_place", "renew"] {
        assert!(ok(json!({"op": "session.move", "session": "s1", "generation": 2, "dir": "/work/b", "mode": mode})), "{mode}");
    }
    for bad in [
        json!({"op": "session.move", "session": "s1", "dir": "/work/b"}),
        json!({"op": "session.move", "generation": 1, "dir": "/work/b"}),
        json!({"op": "session.move", "session": "s1", "generation": 1}),
        json!({"op": "session.move", "session": "s1", "generation": 0, "dir": "/work/b"}),
        json!({"op": "session.move", "session": "s1", "generation": 1, "dir": "/work/b", "mode": "force"}),
        json!({"op": "session.move", "session": "s1", "generation": 1, "dir": "/work/b", "extra": 1}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn check_movable_enforces_state_busy_worktree_and_archived_guards() {
    let scratch = Scratch::new("session_move_guards");
    let shared = crate::test_shared::shared(&scratch.0);
    let mut s = Session::new("s1111111111111111".into(), false, &shared.cfg.log_dir, 200, 20);
    s.provider = "claude";
    s.state = State::Running;
    s.settings.cwd = Some("/work/a".into());
    assert_eq!(check_movable(&shared, &s, "/work/a"), Ok(false));
    assert_eq!(check_movable(&shared, &s, "/work/b"), Ok(true));

    s.busy = true;
    assert_eq!(check_movable(&shared, &s, "/work/b"), Err("busy"));
    s.busy = false;
    s.renewing = true;
    assert_eq!(check_movable(&shared, &s, "/work/b"), Err("busy"));
    s.renewing = false;

    s.settings.worktree_repo = Some("/work/a".into());
    assert_eq!(check_movable(&shared, &s, "/work/b"), Err("option_unavailable"));
    s.settings.worktree_repo = None;

    s.provider = "synthetic";
    assert_eq!(check_movable(&shared, &s, "/work/b"), Err("option_unavailable"));
    s.provider = "local";
    assert_eq!(check_movable(&shared, &s, "/work/b"), Ok(true));

    s.state = State::Exited;
    assert_eq!(check_movable(&shared, &s, "/work/b"), Err("session_exited"));
}

#[test]
fn bring_back_restarts_disconnected_provider_without_reconnection_note() {
    for provider in ["claude", "codex"] {
        let dir = std::env::temp_dir().join(format!("lico_bring_{provider}_{}", lico_util::random::random_hex(6)));
        let shared = crate::test_shared::shared(&dir);
        let mut s = Session::new("s5a5a5a5a".into(), false, &shared.cfg.log_dir, 500, 20);
        s.provider = provider;
        s.state = State::Disconnected;
        let found = Arc::new(Mutex::new(s));
        shared.sessions.write().unwrap().push(found.clone());
        let (result, said) = crate::program_calls_tests::asked(|_| bring_back(&shared, &found));
        assert_eq!(result, Ok(()), "{provider}");
        assert_eq!(said, [format!("{provider} restart")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn disconnected_session_retargets_without_spawning_and_running_moves_in_place() {
    let scratch = Scratch::new("session_move_run");
    let shared = crate::test_shared::shared(&scratch.0);
    let dir_a = scratch.0.join("proj_a");
    let dir_b = scratch.0.join("proj_b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let canon_a = lico_os::real_path(&dir_a).unwrap().to_string_lossy().to_string();
    let canon_b = lico_os::real_path(&dir_b).unwrap().to_string_lossy().to_string();

    let mut s = Session::new("s2222222222222222".into(), false, &shared.cfg.log_dir, 200, 20);
    s.provider = "codex";
    s.state = State::Disconnected;
    s.settings.cwd = Some(canon_a.clone());
    let found = Arc::new(Mutex::new(s));
    shared.sessions.write().unwrap().push(found.clone());

    let rep = run(&shared, "s2222222222222222", 1, &canon_b, None).unwrap();
    assert_eq!(rep["how"], json!("retargeted"));
    assert_eq!(rep["from"], json!(canon_a));
    assert_eq!(rep["dir"], json!(canon_b));
    assert_eq!(found.lock().unwrap().settings.cwd.as_deref(), Some(canon_b.as_str()));

    let again = run(&shared, "s2222222222222222", 1, &canon_b, None).unwrap();
    assert_eq!(again["how"], json!("already"));

    // Running session moves in place via restart_after_change
    found.lock().unwrap().state = State::Running;
    let (res, said) = crate::program_calls_tests::asked(|_| run(&shared, "s2222222222222222", 1, &canon_a, Some("in_place")));
    let moved = res.unwrap();
    assert_eq!(moved["how"], json!("in_place"));
    assert_eq!(moved["generation"], json!(2));
    assert_eq!(moved["dir"], json!(canon_a));
    assert!(said.iter().any(|l| l == "codex restart"), "{said:?}");
}
