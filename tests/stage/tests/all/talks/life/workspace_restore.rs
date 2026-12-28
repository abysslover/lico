//! Persist and restore previous working directory, workspace view, selected session, draft with cursor, and folder-scoped front conversation across `lico` restarts.

use lico_stage::{accounts, claude_args, host, http, new_session, proc, protocol, wait_for, wait_upto, Conn, Desk, Folder, Start, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::talks::common::{path, place};

fn close_gui(w: Window) {
    w.send("quit");
    assert!(w.ends_within(Duration::from_secs(5)).is_some(), "lico gui did not exit on quit");
}

fn keep(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_P03_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(name));
    }
}

fn opened(w: &Window) -> Value {
    wait_for(|| {
        let u = w.ui();
        let ok = u["sidebar"]["loading"].is_null()
            && u["tabs"]["folder"]["workspace"].is_string()
            && u["tabs"]["folder"]["front_waits"] == false
            && u["frame"]["frames"].as_u64().unwrap_or(0) >= 2;
        ok.then_some(u)
    })
}

fn tab_ids(u: &Value) -> Vec<String> {
    u["tabs"]["items"].as_array().unwrap().iter().filter_map(|t| t["session"].as_str().map(str::to_string)).collect()
}

#[test]
fn settings_workspace_persistence_and_security_across_socket_cli_and_http() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let proj_a = place(&folder, "proj_a");
    let proj_b = place(&folder, "proj_b");
    let run = host(&folder, Start::default().arg("--text").args(["--http-port", "auto", "--http-token-file"]).arg(&token_file));
    let port = run.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let mut conn = run.conn();

    let st0 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st0), [""; 0]);
    assert_eq!(st0["settings"].get("last_view").and_then(Value::as_str).unwrap_or("start"), "start");
    assert!(st0["settings"].get("last_cwd").is_none());

    let req = json!({"op": "settings.set", "last_cwd": proj_a, "last_view": "files", "last_session": "s1234abcd"});
    assert_eq!(protocol::request(&req), [""; 0]);
    let rep = conn.ok(req);
    assert_eq!(protocol::reply("settings.set", &rep), [""; 0]);
    assert_eq!(rep["settings"]["last_cwd"], path(&proj_a));
    assert_eq!(rep["settings"]["last_view"], "files");
    assert_eq!(rep["settings"]["last_session"], "s1234abcd");

    // Syncs recent_folders.json + last.cwd in session.options too.
    let opts = conn.ok(json!({"op": "session.options"}));
    assert_eq!(opts["last"]["cwd"], path(&proj_a));
    assert_eq!(opts["recent"][0], path(&proj_a));

    // HTTP parity
    let (code, http_rep) = http::api(port, &token, "POST", "/v1/settings", Some(json!({"last_cwd": proj_b, "last_view": "session"})));
    assert!(code == 200 && http_rep["settings"]["last_cwd"] == path(&proj_b) && http_rep["settings"]["last_view"] == "session", "{code} {http_rep}");

    // CLI parity
    let r_cli = run.cli(&["settings", "--last-cwd", path(&proj_a), "--last-view", "files", "--last-session", ""]);
    assert!(r_cli.status.success(), "{r_cli:?}");
    let parsed: Value = serde_json::from_slice(&r_cli.stdout).unwrap();
    assert_eq!(parsed["settings"]["last_cwd"], path(&proj_a));
    assert!(parsed["settings"].get("last_session").is_none());

    // Security refusals
    assert_eq!(conn.refused(json!({"op": "settings.set", "last_cwd": run.log})), "folder_protected");
    assert_eq!(conn.refused(json!({"op": "settings.set", "last_cwd": folder.join("missing")})), "folder_missing");
    assert_eq!(conn.refused(json!({"op": "settings.set", "last_cwd": "relative/dir"})), "folder_not_absolute");

    // Deleting the remembered directory omits it cleanly on readback.
    std::fs::remove_dir_all(&proj_a).unwrap();
    let st_after = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st_after), [""; 0]);
    assert!(st_after["settings"].get("last_cwd").is_none());
}

#[test]
fn gui_restores_browsed_working_directory_across_window_and_host_restart() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let proj = desk.folder.join("workspace_alpha");
    let nested = proj.join("packages/core");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("lib.rs"), "pub fn answer() -> u32 { 42 }\n").unwrap();
    let proj = proj.canonicalize().unwrap();
    let nested = nested.canonicalize().unwrap();

    desk.host(0, &[]);
    desk.conn().ok(json!({"op": "settings.set", "last_cwd": proj, "last_view": "start"}));

    let g1 = desk.open();
    assert!(g1.ui()["panel"].is_null());
    g1.key("ctrl+e");
    let u_proj = g1.until(|u| !u["panel"].is_null() && u["panel"]["files"]["cwd"] == path(&proj));
    let names: Vec<&str> = u_proj["panel"]["files"]["entries"].as_array().unwrap().iter().filter_map(|e| e["name"].as_str()).collect();
    assert!(names.contains(&"packages"), "{names:?}");
    g1.open_entry("packages");
    g1.until(|u| u["panel"]["files"]["cwd"] == path(&proj.join("packages")));
    g1.open_entry("core");
    let u_core = g1.until(|u| u["panel"]["files"]["cwd"] == path(&nested));
    assert_eq!(u_core["workspace_state"]["last_cwd"], path(&nested));
    assert_eq!(u_core["workspace_state"]["last_view"], "files");
    close_gui(g1);

    // Stop host1 completely and start a fresh host2 on the same state_dir.
    let pid1 = desk.host_pid().unwrap();
    desk.conn().ok(json!({"op": "host.stop", "force": true}));
    wait_upto(Duration::from_secs(5), || proc::ended(pid1).then_some(()));
    desk.stop_host();
    desk.host(0, &[]);

    // Reopen `lico gui` -> restores `Files` directly in `packages/core`.
    let g2 = desk.open();
    let u_restored = g2.until(|u| !u["panel"].is_null() && !u["panel"]["files"].is_null() && u["panel"]["files"]["cwd"] == path(&nested));
    let restored_names: Vec<&str> = u_restored["panel"]["files"]["entries"].as_array().unwrap().iter().filter_map(|e| e["name"].as_str()).collect();
    assert_eq!(restored_names, ["lib.rs"]);
    close_gui(g2);

    // Remove the nested directory while closed -> next GUI launch degrades gracefully to start screen.
    std::fs::remove_dir_all(&nested).unwrap();
    let g3 = desk.open();
    let u_fallback = opened(&g3); // the first frame is drawn before the host has answered
    assert!(u_fallback["panel"].is_null() && u_fallback["selected"] == "", "{u_fallback}");
    close_gui(g3);
}

#[test]
fn gui_restores_selected_session_and_start_screen_working_directory_across_restart() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let proj = place(&desk.folder, "service_repo");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "claude", "Work");
    let (sid, _gen) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": proj, "name": "svc-session"}));

    // Window 1: select `sid`, type draft and move cursor left 3, then close `lico gui`.
    let g1 = desk.open();
    g1.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.iter().any(|x| x["session"] == sid)));
    g1.click(g1.tab_body(&sid));
    let u_sel = g1.until(|u| u["selected"] == sid);
    assert_eq!(u_sel["workspace_state"], json!({"last_cwd": path(&proj), "last_view": "session", "last_session": sid}));
    g1.type_text("half a thought");
    g1.keys(&["Left", "Left", "Left"]);
    g1.until(|u| u["editor"]["text"] == "half a thought" && u["editor"]["cursor"] == 11);
    close_gui(g1);

    // Window 2: auto-reattaches `sid` with draft & cursor; clearing draft + Escape saves start view keeping `last_cwd`.
    let g2 = desk.open();
    let u_reopen = g2.until(|u| u["selected"] == sid);
    assert!(u_reopen["header"].as_str().unwrap_or("").ends_with("/service_repo"), "{u_reopen}");
    assert!(u_reopen["editor"]["text"] == "half a thought" && u_reopen["editor"]["cursor"] == 11, "{}", u_reopen["editor"]);
    g2.keys(&["End", "ctrl+u"]);
    g2.until(|u| u["editor"]["text"] == "");
    g2.key("Escape");
    let u_start = g2.until(|u| u["selected"] == "");
    assert_eq!(u_start["workspace_state"]["last_view"], "start");
    assert_eq!(u_start["workspace_state"]["last_cwd"], path(&proj));
    let expected_wd = format!("Working directory: {}", path(&proj));
    assert!(u_start["start_screen"].as_str().unwrap_or("").contains(&expected_wd), "{}", u_start["start_screen"]);
    close_gui(g2);

    // Window 3: opens on start screen showing saved working directory, and Ctrl+N pre-fills it.
    let g3 = desk.open();
    let u3 = g3.until(|u| u["start_screen"].as_str().is_some_and(|s| s.contains(&expected_wd)));
    assert!(u3["selected"] == "" && u3["panel"].is_null(), "{u3}");
    g3.key("ctrl+n");
    let u_form = g3.until(|u| !u["panel"].is_null() && !u["panel"]["form"].is_null());
    assert_eq!(u_form["panel"]["form"]["folder"], path(&proj));
    close_gui(g3);
}

#[test]
fn the_window_opens_in_the_folder_the_left_side_listed_last_with_a_conversation_of_that_folder_in_front() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let a = place(&desk.folder, "proj_a");
    let b = desk.folder.join("proj_b");
    let b_sub = b.join("sub");
    std::fs::create_dir_all(b.join(".git")).unwrap();
    std::fs::create_dir_all(&b_sub).unwrap();
    let b = b.canonicalize().unwrap();
    let b_sub = b_sub.canonicalize().unwrap();
    let empty = place(&desk.folder, "proj_empty");

    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "claude", "Work");
    let (in_a, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": a, "name": "in-a"}));
    let (in_b1, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": b_sub, "name": "in-b1"}));
    let (in_b2, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": b, "name": "in-b2"}));

    let set_place = |conn: &mut Conn, history: &[&Path], at: usize, front: &str| {
        let listed: Vec<Value> = history.iter().map(|f| json!({"cwd": path(f), "global": false, "page": 0})).collect();
        conn.ok(json!({"op": "settings.set", "last_view": "session", "last_session": front, "dir_history": listed, "dir_history_idx": at}));
    };

    // A's conversation was last in front, while the left side listed B last
    set_place(&mut conn, &[&a, &b], 1, &in_a);
    let first = desk.open();
    let u = opened(&first);
    assert_eq!((u["selected"].as_str(), tab_ids(&u)), (Some(in_b2.as_str()), vec![in_b1.clone(), in_b2.clone()]));
    assert!(u["sidebar"]["cwd"] == path(&b) && u["tabs"]["folder"]["workspace"] == path(&b), "{u}");
    assert!(u["sidebar"]["history_index"] == 1 && u["sidebar"]["history_len"] == 2 && u["sidebar"]["can_back"] == true, "{u}");
    keep(&first, "start_1_the_conversation_of_the_folder_on_the_left.png");

    // Take the other tab of B after its subfolder is removed: conversation is remembered, remembered folder stays B
    std::fs::remove_dir_all(&b_sub).unwrap();
    first.click(first.tab_body(&in_b1));
    first.until(|x| x["selected"] == in_b1);
    let kept = wait_for(|| {
        let s = conn.ok(json!({"op": "status"}))["settings"].clone();
        (s["last_session"] == in_b1).then_some(s)
    });
    assert_eq!(kept["last_cwd"], path(&b));
    close_gui(first);

    // Front conversation belongs to B: it comes back even though in_b2 is newer
    let second = desk.open();
    let u = opened(&second);
    assert_eq!((u["selected"].as_str(), tab_ids(&u)), (Some(in_b1.as_str()), vec![in_b1.clone(), in_b2.clone()]));
    close_gui(second);

    // Folder with no conversation: none in front, strip has no tab of another folder, saved last_session untouched
    set_place(&mut conn, &[&a, &b, &empty], 2, &in_b1);
    let third = desk.open();
    let u = opened(&third);
    assert!(u["selected"] == "" && tab_ids(&u).is_empty() && u["sidebar"]["cwd"] == path(&empty), "{u}");
    keep(&third, "start_3_a_folder_with_no_conversation.png");
    assert_eq!(u["workspace_state"]["last_session"], in_b1);
    close_gui(third);
}
