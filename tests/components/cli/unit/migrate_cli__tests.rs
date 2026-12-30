use super::*;

#[test]
fn session_move_parses_paths_modes_and_rejects_bad_flags() {
    let cwd = Path::new("/work");
    let a = parse_session_move(&["s1234567", "next"], cwd).unwrap();
    assert_eq!(a, SessionMoveArgs { session_ref: "s1234567".into(), dir: "/work/next".into(), mode: None });
    assert_eq!(
        session_move_request(&a, "s1234567", 3),
        json!({"op": "session.move", "session": "s1234567", "generation": 3, "dir": "/work/next"})
    );
    let b = parse_session_move(&["MyChat", "/abs/dir", "--mode", "in-place"], cwd).unwrap();
    assert_eq!(b.mode, Some("in_place"));
    assert_eq!(
        session_move_request(&b, "s9999999", 2),
        json!({"op": "session.move", "session": "s9999999", "generation": 2, "dir": "/abs/dir", "mode": "in_place"})
    );
    assert_eq!(parse_session_move(&["s1", "/b", "--mode", "renew"], cwd).unwrap().mode, Some("renew"));
    assert!(parse_session_move(&["s1"], cwd).is_err());
    assert!(parse_session_move(&["s1", "/b", "--mode", "bad"], cwd).is_err());
    assert!(parse_session_move(&["s1", "/b", "--force"], cwd).is_err());
}

#[test]
fn project_migrate_parses_folder_or_project_id_and_all_flags() {
    let cwd = Path::new("/work");
    assert_eq!(
        project_migrate_request(&["old", "new"], cwd).unwrap(),
        json!({"op": "project.migrate", "from": "/work/old", "dir": "/work/new"})
    );
    assert_eq!(
        project_migrate_request(&["0123456789ab", "/new/proj", "--mode", "in-place", "--sessions", "open", "--no-archive", "--dry-run"], cwd).unwrap(),
        json!({
            "op": "project.migrate",
            "project": "0123456789ab",
            "dir": "/new/proj",
            "mode": "in_place",
            "sessions": "open",
            "archive": false,
            "dry_run": true
        })
    );
    assert_eq!(
        project_migrate_request(&["/old", "/new", "--wait-archive"], cwd).unwrap(),
        json!({"op": "project.migrate", "from": "/old", "dir": "/new", "wait_archive": true})
    );
    assert!(project_migrate_request(&["/old", "/new", "--no-archive", "--wait-archive"], cwd).is_err());
    assert!(project_migrate_request(&["/old"], cwd).is_err());
    assert!(project_migrate_request(&["/old", "/new", "--sessions", "bad"], cwd).is_err());
}
