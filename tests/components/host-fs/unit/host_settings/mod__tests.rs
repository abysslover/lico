use super::*;

#[test]
fn workspace_fields_round_trip_clear_cleanly_and_drop_missing_or_state_dirs_on_readback() {
    let root = std::env::temp_dir().join(format!("lico-settings-unit-{}", lico_util::random::random_hex(6)));
    let state = root.join("state");
    let handoff = state.join("handoff");
    let work = root.join("project");
    std::fs::create_dir_all(&handoff).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let work_canon = lico_os::real_path(&work).unwrap().to_string_lossy().into_owned();

    let rep = update_settings(
        &handoff,
        Patch { last_cwd: Some(&work_canon), last_view: Some("files"), last_session: Some("s01234567"), ..Default::default() },
    )
    .unwrap();
    assert_eq!(rep["settings"]["last_cwd"], json!(work_canon));
    assert_eq!(rep["settings"]["last_view"], json!("files"));
    assert_eq!(rep["settings"]["last_session"], json!("s01234567"));

    // Clearing session and deleting the directory omits both cleanly on readback.
    let _ = update_settings(&handoff, Patch { last_session: Some(""), ..Default::default() }).unwrap();
    std::fs::remove_dir_all(&work).unwrap();
    let st = status_json(&handoff);
    assert!(st.get("last_cwd").is_none() && st.get("last_session").is_none());
    assert_eq!(st["last_view"], json!("files"));

    // A directory inside the state folder is never surfaced as last_cwd even if written directly.
    let inside = lico_os::real_path(&handoff).unwrap().to_string_lossy().into_owned();
    let _ = update_settings(&handoff, Patch { last_cwd: Some(&inside), ..Default::default() }).unwrap();
    assert!(status_json(&handoff).get("last_cwd").is_none());

    assert_eq!(update_settings(&handoff, Patch { last_view: Some("bogus"), ..Default::default() }), Err("bad_request"));
    assert_eq!(update_settings(&handoff, Patch { last_session: Some("bad/id"), ..Default::default() }), Err("bad_request"));

    // Directory navigation history and bookmarks round-trip and drop state-folder entries.
    let hist = vec![
        json!({"cwd": "", "global": true, "page": 0}),
        json!({"cwd": inside, "global": false, "page": 0}),
        json!({"cwd": "/var/tmp", "global": false, "page": 2}),
    ];
    let bms = vec![json!({"cwd": "/var/tmp", "global": false, "page": 2, "label": "tmp (p.3)"})];
    let nav_rep = update_settings(
        &handoff,
        Patch { dir_history: Some(&hist), dir_history_idx: Some(2), dir_bookmarks: Some(&bms), ..Default::default() },
    )
    .unwrap();
    assert_eq!(nav_rep["settings"]["dir_history"].as_array().unwrap().len(), 2);
    assert_eq!(nav_rep["settings"]["dir_history_idx"], json!(1));
    assert_eq!(nav_rep["settings"]["dir_bookmarks"][0]["label"], json!("tmp (p.3)"));

    let bad_bm = vec![json!({"cwd": "/var/tmp", "global": false, "page": 0, "label": "   "})];
    assert_eq!(update_settings(&handoff, Patch { dir_bookmarks: Some(&bad_bm), ..Default::default() }), Err("bad_request"));

    let _ = std::fs::remove_dir_all(&root);
}
