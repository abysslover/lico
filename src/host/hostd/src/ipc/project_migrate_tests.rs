//! Unit tests for `project.migrate`: request validation, dry-run preview, full migration, collision refusal, and idempotency.

use super::*;
use crate::handoff::Scratch;
use crate::session::{Session, State};
use serde_json::json;

#[test]
fn valid_requires_dir_and_from_or_project_and_rejects_bad_fields() {
    let ok = |v: Value| valid(v.as_object().unwrap());
    assert!(ok(json!({"op": "project.migrate", "from": "/work/a", "dir": "/work/b"})));
    assert!(ok(json!({"op": "project.migrate", "project": "0123456789ab", "dir": "/work/b"})));
    assert!(ok(json!({
        "op": "project.migrate",
        "from": "/work/a",
        "project": "0123456789ab",
        "dir": "/work/b",
        "mode": "renew",
        "sessions": "open",
        "archive": false,
        "wait_archive": false,
        "dry_run": true
    })));
    for bad in [
        json!({"op": "project.migrate", "dir": "/work/b"}),
        json!({"op": "project.migrate", "from": "/work/a"}),
        json!({"op": "project.migrate", "project": "short", "dir": "/work/b"}),
        json!({"op": "project.migrate", "from": "/work/a", "dir": "/work/b", "mode": "bad"}),
        json!({"op": "project.migrate", "from": "/work/a", "dir": "/work/b", "sessions": "some"}),
        json!({"op": "project.migrate", "from": "/work/a", "dir": "/work/b", "dry_run": "yes"}),
        json!({"op": "project.migrate", "from": "/work/a", "dir": "/work/b", "extra": 1}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn dry_run_and_full_migration_move_board_handoffs_sessions_settings_and_are_idempotent() {
    let scratch = Scratch::new("project_migrate_unit");
    let shared = crate::test_shared::shared(&scratch.0);
    let state = state_dir(&shared).unwrap();

    let old_dir = scratch.0.join("old_proj");
    let new_dir = scratch.0.join("new_proj");
    std::fs::create_dir_all(old_dir.join(".git")).unwrap();
    std::fs::create_dir_all(new_dir.join(".git")).unwrap();
    let canon_old = lico_os::real_path(&old_dir).unwrap().to_string_lossy().to_string();
    let canon_new = lico_os::real_path(&new_dir).unwrap().to_string_lossy().to_string();

    // Seed project + handoff + inbox + settings + recent_folders + disconnected session + worktree session
    let proj = project::for_folder(state, &old_dir).unwrap();
    let hdir = old_dir.join(".lico/doc/handoffs/202612/20261230/00001_demo");
    std::fs::create_dir_all(&hdir).unwrap();
    let hfile = hdir.join("record.md");
    std::fs::write(&hfile, b"handoff payload").unwrap();
    let inbox = shared.cfg.handoff_dir.join("s3333333333333333");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::write(inbox.join("given"), format!("{}\n", lico_os::real_path(&hfile).unwrap().display())).unwrap();

    let mut s1 = Session::new("s3333333333333333".into(), false, &shared.cfg.log_dir, 200, 20);
    s1.provider = "codex";
    s1.state = State::Disconnected;
    s1.settings.cwd = Some(canon_old.clone());
    let mut s_wt = Session::new("s4444444444444444".into(), false, &shared.cfg.log_dir, 200, 20);
    s_wt.provider = "claude";
    s_wt.state = State::Disconnected;
    s_wt.settings.cwd = Some(format!("{canon_old}/.worktree"));
    s_wt.settings.worktree_repo = Some(canon_old.clone());
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s1)));
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s_wt)));

    crate::admin::apply_settings(&shared, crate::host_settings::Patch { last_cwd: Some(&canon_old), ..Default::default() }).unwrap();

    // Dry run sees 1 handoff, 1 session, 1 skipped worktree, board_moved = true, writes nothing
    let dry = run(&shared, json!({"op": "project.migrate", "from": canon_old, "dir": canon_new, "dry_run": true, "archive": false}).as_object().unwrap()).unwrap();
    assert_eq!(dry["dry_run"], json!(true));
    assert_eq!(dry["ready"], json!(true));
    assert_eq!(dry["board_moved"], json!(true));
    assert_eq!(dry["project"], json!(proj.id));
    assert_eq!(dry["handoffs"]["copied"], json!(1));
    assert_eq!(dry["handoffs"]["entries_rewritten"], json!(1));
    assert_eq!(dry["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(dry["skipped"].as_array().unwrap().len(), 1);
    assert!(!new_dir.join(".lico/doc/handoffs").exists());

    // Execute full migration
    let moved = run(&shared, json!({"op": "project.migrate", "from": canon_old, "dir": canon_new, "archive": false}).as_object().unwrap()).unwrap();
    assert_eq!(moved["dry_run"], json!(false));
    assert_eq!(moved["board_moved"], json!(true));
    assert_eq!(moved["project"], json!(proj.id));
    assert_eq!(moved["project_dir"], json!(canon_new));
    assert_eq!(moved["handoffs"]["copied"], json!(1));
    assert_eq!(moved["handoffs"]["inboxes_updated"], json!(1));
    assert_eq!(moved["handoffs"]["entries_rewritten"], json!(1));
    assert_eq!(moved["sessions"].as_array().unwrap()[0]["how"], json!("retargeted"));
    assert_eq!(moved["settings_updated"], json!(true));
    assert_eq!(moved["archive"], json!("skipped"));

    // Verify board, handoff file, inbox rewrite, session cwd, settings, and recent_folders
    let after_proj = project::get(state, &proj.id).unwrap();
    assert_eq!(after_proj.dir, canon_new);
    assert_eq!(after_proj.former, vec![canon_old.clone()]);
    assert!(new_dir.join(".lico/doc/handoffs/202612/20261230/00001_demo/record.md").exists());
    let given_after = std::fs::read_to_string(inbox.join("given")).unwrap();
    assert!(given_after.contains(&canon_new) && !given_after.contains(&canon_old), "{given_after}");
    assert_eq!(crate::host_settings::status_json(&shared.cfg.handoff_dir)["last_cwd"], json!(canon_new));
    assert_eq!(crate::folders::stored(&shared).0.first().map(String::as_str), Some(canon_new.as_str()));

    // Idempotent second run
    let again = run(&shared, json!({"op": "project.migrate", "from": canon_old, "dir": canon_new, "archive": false}).as_object().unwrap()).unwrap();
    assert_eq!(again["board_moved"], json!(false));
    assert_eq!(again["handoffs"]["copied"], json!(0));
    assert_eq!(again["handoffs"]["skipped"], json!(1));
    assert_eq!(again["sessions"].as_array().unwrap().len(), 0);
}

#[test]
fn project_collision_refuses_before_any_writes() {
    let scratch = Scratch::new("project_migrate_collision");
    let shared = crate::test_shared::shared(&scratch.0);
    let state = state_dir(&shared).unwrap();
    let dir_a = scratch.0.join("a");
    let dir_b = scratch.0.join("b");
    std::fs::create_dir_all(dir_a.join(".git")).unwrap();
    std::fs::create_dir_all(dir_b.join(".git")).unwrap();
    let _pa = project::for_folder(state, &dir_a).unwrap();
    let _pb = project::for_folder(state, &dir_b).unwrap();
    let err = run(&shared, json!({"op": "project.migrate", "from": dir_a.to_string_lossy(), "dir": dir_b.to_string_lossy(), "archive": false}).as_object().unwrap()).unwrap_err();
    assert_eq!(err, "project_exists");
}

#[test]
fn sessions_none_updates_last_cwd_and_bookmarks_without_rewriting_live_dir_history() {
    let scratch = Scratch::new("project_migrate_sessions_none");
    let proj_root = Scratch::new("project_migrate_sessions_none_proj");
    let shared = crate::test_shared::shared(&scratch.0);
    let old_dir = proj_root.0.join("old_proj");
    let new_dir = proj_root.0.join("new_proj");
    std::fs::create_dir_all(old_dir.join(".git")).unwrap();
    std::fs::create_dir_all(new_dir.join(".git")).unwrap();
    let canon_old = lico_os::real_path(&old_dir).unwrap().to_string_lossy().to_string();
    let canon_new = lico_os::real_path(&new_dir).unwrap().to_string_lossy().to_string();

    let hist = vec![
        json!({"cwd": canon_old, "global": false, "page": 0}),
        json!({"cwd": canon_old, "global": false, "page": 0}),
        json!({"cwd": "/work/r", "global": false, "page": 0, "ssh_host": "remote-box"}),
    ];
    let bms = vec![json!({"cwd": canon_old, "global": false, "page": 0, "label": "old"})];
    crate::admin::apply_settings(
        &shared,
        crate::host_settings::Patch {
            last_cwd: Some(&canon_old),
            dir_history: Some(&hist),
            dir_history_idx: Some(1),
            dir_bookmarks: Some(&bms),
            ..Default::default()
        },
    )
    .unwrap();

    let moved = run(
        &shared,
        json!({"op": "project.migrate", "from": canon_old, "dir": canon_new, "sessions": "none", "archive": false}).as_object().unwrap(),
    )
    .unwrap();
    assert_eq!(moved["settings_updated"], json!(true));
    let after = crate::host_settings::status_json(&shared.cfg.handoff_dir);
    assert_eq!(after["last_cwd"], json!(canon_new));
    assert_eq!(after["dir_bookmarks"][0]["cwd"], json!(canon_new));
    assert_eq!(after["dir_history"].as_array().unwrap().len(), 3, "live dir_history must not be rewritten when sessions=none");
    assert_eq!(after["dir_history"][0]["cwd"], json!(canon_old));
    assert_eq!(after["dir_history_idx"], json!(1));
}
