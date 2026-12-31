use crate::accounts::Accounts;
use crate::handoff::{mode_of, Scratch};

/// The new program was started with the mode of before the change: a mode that was chosen meanwhile would be shown and not be in force.
#[test]
fn the_mode_is_not_changed_while_the_program_of_the_session_is_changed() {
    use crate::test_shared::{world, ONE};
    let w = world(&[ONE]);
    for (renewing, going_on, code) in [(true, false, Some("busy")), (false, true, Some("busy")), (false, false, None)] {
        let generation = w.with(ONE, |s| { (s.provider, s.mode, s.renewing, s.going_on) = ("codex", "auto", renewing, going_on); s.generation as i64 });
        assert_eq!(super::session_mode(&w.shared, ONE, generation, "default").err(), code);
        w.with(ONE, |s| assert_eq!(s.mode, if code.is_some() { "auto" } else { "default" }));
    }
}

#[test]
fn renaming_an_account_preserves_id_provider_default_and_private_permissions() {
    let scratch = Scratch::new("account_rename");
    let dir = scratch.0.join("accounts");
    let mut accounts = Accounts::load(&dir).unwrap();
    let created = accounts.create("claude", "Initial").unwrap();
    let renamed = accounts.rename(&created.id, "Team Admin").unwrap();
    assert_eq!(renamed.id, created.id);
    assert_eq!(renamed.provider, "claude");
    assert_eq!(renamed.label, "Team Admin");
    assert_eq!(mode_of(&dir.join("accounts.json")), 0o600);

    let reloaded = Accounts::load(&dir).unwrap();
    assert_eq!(reloaded.get(&created.id).unwrap().label, "Team Admin");
    assert_eq!(reloaded.default_for("claude").unwrap().id, created.id);
    assert_eq!(accounts.rename("a000000", "Ghost").err(), Some("unknown_account"));
}

/// The folder a person was last in goes through the host's folder rules before it is written (M28-P10-S4: the function came here from the settings file, which is a leaf now).
#[test]
fn the_last_folder_of_a_setting_is_written_as_the_rules_of_the_folders_give_it_and_a_refused_one_writes_nothing() {
    let scratch = Scratch::new("admin_last_cwd");
    let shared = crate::test_shared::shared(&scratch.0);
    let settings = crate::host_settings::settings_path(&shared.cfg.handoff_dir);
    let last = || crate::host_settings::status_json(&shared.cfg.handoff_dir).get("last_cwd").cloned();
    let real = scratch.0.join("proj");
    std::fs::create_dir_all(real.join("sub")).unwrap();
    lico_os::unix::fs::symlink(&real, scratch.0.join("link")).unwrap();
    let canon = lico_os::real_path(&real).unwrap().to_string_lossy().into_owned();
    let by_link = format!("{}/link/sub/..", scratch.0.display());
    let patch = |cwd| crate::host_settings::Patch { last_cwd: Some(cwd), last_view: Some("files"), ..Default::default() };

    let rep = super::apply_settings(&shared, patch(&by_link)).unwrap();
    assert_eq!(rep["settings"]["last_cwd"], serde_json::json!(canon), "a link and dots are resolved before the folder is written");
    assert_eq!(rep["settings"]["last_view"], serde_json::json!("files"), "the rest of the patch is written with it");
    let in_file: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(in_file["last_cwd"], serde_json::json!(canon), "the file holds the resolved path, not the word that was given (the status would resolve either)");
    assert_eq!(crate::folders::stored(&shared).0.first(), Some(&canon), "and the folder is the first of the recent ones");

    let before = std::fs::read(&settings).unwrap();
    let missing = format!("{}/missing", scratch.0.display());
    let inside = shared.cfg.log_dir.to_string_lossy().into_owned();
    for (cwd, said) in [(missing.as_str(), "folder_missing"), ("relative/dir", "folder_not_absolute"), (inside.as_str(), "folder_protected")] {
        assert_eq!(super::apply_settings(&shared, patch(cwd)).err(), Some(said), "{cwd}");
        assert_eq!(std::fs::read(&settings).unwrap(), before, "a refused folder writes nothing: {cwd}");
    }

    super::apply_settings(&shared, patch("")).unwrap();
    assert_eq!(last(), None, "an empty folder forgets the last one and asks the rules nothing");
}

#[test]
fn socket_only_ops_are_a_strict_subset_of_protocol_ops() {
    for op in super::SOCKET_ONLY_OPS {
        assert!(crate::core::OPS.contains(op), "missing in core::OPS: {op}");
    }
    assert!(crate::core::OPS.contains(&"capabilities"));
    assert!(!super::SOCKET_ONLY_OPS.contains(&"capabilities"));
    assert!(super::HTTP_ROUTES.contains(&"POST /v1"));
    assert!(super::HTTP_ROUTES.contains(&"GET /v1/capabilities"));
}

#[test]
fn session_focus_opens_closed_tab_bumps_monotonic_seq_and_clears_target_on_settings_change() {
    use crate::test_shared::{world, ONE, TWO};
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| s.tab_closed = true);
    assert_eq!(super::session_focus(&w.shared, "s0000000000000000").unwrap_err(), "unknown_session");
    let first = super::session_focus(&w.shared, ONE).unwrap();
    assert_eq!(first["session"], ONE);
    assert_eq!(first["seq"], 1);
    assert!(!w.with(ONE, |s| s.tab_closed), "focus reopens a dismissed tab");
    assert_eq!(super::current_focus(&w.shared), Some(serde_json::json!({"seq": 1, "session": ONE})));
    let stored = crate::host_settings::status_json(&w.shared.cfg.handoff_dir);
    assert_eq!(stored["last_session"], ONE);
    // settings update clears pending focus target while preserving monotonic seq
    super::apply_settings(&w.shared, crate::host_settings::Patch { last_session: Some(TWO), ..Default::default() }).unwrap();
    assert_eq!(super::current_focus(&w.shared), None);
    let second = super::session_focus(&w.shared, TWO).unwrap();
    assert_eq!(second["seq"], 2);
    assert_eq!(super::current_focus(&w.shared), Some(serde_json::json!({"seq": 2, "session": TWO})));
    // purged session is rejected and omitted from current_focus
    w.with(TWO, |s| s.purged = true);
    assert_eq!(super::current_focus(&w.shared), None);
    assert_eq!(super::session_focus(&w.shared, TWO).unwrap_err(), "unknown_session");
}

#[test]
fn folder_write_ipc_succeeds_over_socket_and_enforces_guards() {
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::Arc;

    assert!(crate::core::OPS.contains(&"folder.write"));
    assert!(super::SOCKET_ONLY_OPS.contains(&"folder.write"));

    let scratch = Scratch::new("folder_write_ipc");
    let shared = crate::test_shared::shared(&scratch.0);
    let work_scratch = Scratch::new("folder_write_work");
    let work = work_scratch.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let file = work.join("doc.md");
    std::fs::write(&file, "before").unwrap();
    let mtime = std::fs::symlink_metadata(&file)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let (server, mut client) = lico_os::unix::net::UnixStream::pair().unwrap();
    let shared_bg = Arc::clone(&shared);
    let handle = std::thread::spawn(move || crate::ipc::connection(server, shared_bg));
    let mut reader = BufReader::new(client.try_clone().unwrap());
    let mut send = |req: serde_json::Value| -> serde_json::Value {
        writeln!(client, "{req}").unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };

    let work_s = work.to_str().unwrap();
    let remote = send(json!({"op": "folder.write", "folder": work_s, "name": "doc.md", "content": "x", "ssh_host": "box1", "id": "w1"}));
    assert_eq!(remote, json!({"v": 1, "ok": 0, "error": "remote_write_unsupported", "id": "w1"}));

    let stale = send(json!({"op": "folder.write", "folder": work_s, "name": "doc.md", "content": "x", "expected_mtime": mtime.saturating_add(77), "id": "w2"}));
    assert_eq!(stale, json!({"v": 1, "ok": 0, "error": "modified_externally", "id": "w2"}));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "before");

    let ok = send(json!({"op": "folder.write", "folder": work_s, "name": "doc.md", "content": "after", "expected_mtime": mtime, "ssh_host": "", "id": "w3"}));
    assert_eq!(ok["ok"], json!(1));
    assert_eq!(ok["size"], json!(5));
    assert!(ok["mtime"].as_u64().is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "after");

    let big = "a".repeat(crate::fsview::MAX_PREVIEW_BYTES + 1);
    let too_big = send(json!({"op": "folder.write", "folder": work_s, "name": "doc.md", "content": big, "id": "w4"}));
    assert_eq!(too_big, json!({"v": 1, "ok": 0, "error": "too_large", "id": "w4"}));

    let secret_dir = shared.cfg.log_dir.to_str().unwrap();
    let prot = send(json!({"op": "folder.write", "folder": secret_dir, "name": "x.md", "content": "y", "id": "w5"}));
    assert_eq!(prot["ok"], json!(0));
    assert_eq!(prot["error"], json!("folder_protected"));

    drop(reader);
    drop(client);
    handle.join().unwrap();
}
