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

#[test]
fn missing_folder_renew_fails_fast_without_handoff_or_generation_bump_and_move_renew_recovers() {
    use crate::kept::Settings;
    use crate::session::Origin;

    let scratch = Scratch::new("renew_missing_preflight");
    let shared = crate::test_shared::shared(&scratch.0);
    let gone = scratch.0.join("deleted_proj");
    let rescue = scratch.0.join("rescue_proj");
    std::fs::create_dir_all(&gone).unwrap();
    std::fs::create_dir_all(&rescue).unwrap();
    let canon_gone = lico_os::real_path(&gone).unwrap().to_string_lossy().to_string();
    let canon_rescue = lico_os::real_path(&rescue).unwrap().to_string_lossy().to_string();
    std::fs::remove_dir_all(&gone).unwrap();

    for (provider, sid) in [("codex", "s3333333333333301"), ("claude", "s3333333333333302")] {
        let mut s = Session::new(sid.into(), false, &shared.cfg.log_dir, 200, 20);
        s.provider = provider;
        s.state = State::Disconnected;
        s.generation = 4;
        s.codex_thread = Some(format!("conv-{provider}"));
        s.settings.cwd = Some(canon_gone.clone());
        s.record_input("r1", "hello from deleted folder", Origin::Person, 100);
        s.append(b"reply before folder vanished".to_vec());
        s.append(b"[turn completed]".to_vec());
        let found = Arc::new(Mutex::new(s));
        shared.sessions.write().unwrap().push(found.clone());

        // Same-program renew and cross-program renew both fail fast with `folder_missing`,
        // zero orphan handoff files written, and generation untouched at 4.
        let before_handoffs = std::fs::read_dir(&shared.cfg.handoff_dir).map(|d| d.count()).unwrap_or(0);
        assert_eq!(crate::ipc::renewed::run(&shared, sid, 4, None, Settings::default()).unwrap_err(), "folder_missing", "{provider} same-program");
        assert_eq!(crate::ipc::renewed::run(&shared, sid, 4, Some("codex"), Settings::default()).unwrap_err(), "folder_missing", "{provider} cross-program");
        assert_eq!(found.lock().unwrap().generation, 4, "{provider} generation must not bump");
        assert!(!found.lock().unwrap().renewing, "{provider} renewing flag cleared");
        let after_handoffs = std::fs::read_dir(&shared.cfg.handoff_dir).map(|d| d.count()).unwrap_or(0);
        assert_eq!(after_handoffs, before_handoffs, "{provider} must not write orphan handoff files");
    }

    // Rescuing the disconnected missing-folder codex session via `session.move` (`mode: "renew"`) works cleanly.
    let sid = "s3333333333333301";
    let (res, _) = crate::program_calls_tests::asked(|_| run(&shared, sid, 4, &canon_rescue, Some("renew")));
    let moved = res.expect("session.move renew should rescue deleted-folder session");
    assert_eq!(moved["how"], json!("renewed"));
    assert_eq!(moved["dir"], json!(canon_rescue));
    assert_eq!(moved["generation"], json!(5));
    let handoff_path = moved["path"].as_str().expect("handoff path");
    assert!(handoff_path.starts_with(&canon_rescue) && std::path::Path::new(handoff_path).is_file(), "{handoff_path}");
}
