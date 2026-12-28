//! M02-P02-S05 in the product window: a working session is closed (after a question), comes back, is renamed,
//! and is deleted (after a question) leaving the chosen folder alone; a scratch session is deleted with its workspace;
//! a double click on a row asks for a name.

use lico_stage::{claude_args, new_session, wait_until, Desk};
use serde_json::json;

/// A program is gone and the host has collected it.
fn collected(pid: i32) -> bool {
    !std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[test]
fn a_working_session_is_closed_resumed_renamed_and_deleted_from_the_window_and_the_chosen_folder_stays() {
    let desk = Desk::new();
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let sentinel = project.join("sentinel.txt");
    std::fs::write(&sentinel, "mine").unwrap();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (a, a_gen) = new_session(&mut conn, "claude", json!({"cwd": project, "name": "api"}));
    let (b, _) = new_session(&mut conn, "claude", json!({}));
    conn.ok(json!({"op": "input", "session": a, "generation": a_gen, "request_id": "t-1", "text": "slow:300"}));

    let window = desk.open();
    window.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 2));
    wait_until(|| conn.session(&a)["activity"] == "working");
    window.click(window.tab_body(&a));
    let pid = conn.agent_pid(&a);

    // A working session is not closed without a question; N keeps it, Y stops it and keeps the session.
    window.key("ctrl+shift+w");
    let asked = window.until(|u| !u["panel"].is_null())["panel"].clone();
    assert_eq!(asked["title"], "Close session");
    assert!(asked["body"].as_array().unwrap().iter().any(|l| l.as_str().unwrap_or("").contains("Stop the work")), "{asked}");
    window.key("n");
    assert!(window.ui()["panel"].is_null());
    assert_eq!(conn.session(&a)["state"], "running");

    window.keys(&["ctrl+shift+w", "y"]); // the answer is there before the question is drawn
    let after_close = window.until(|u| u["panel"].is_null());
    assert!(after_close["header"].as_str().unwrap_or("").contains("Session closed"), "{}", after_close["header"]);
    wait_until(|| conn.session(&a)["state"] == "disconnected" && collected(pid));
    assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "mine");

    // Nothing to close any more: the window says why.
    window.key("ctrl+shift+w");
    let u = window.ui();
    assert!(u["panel"].is_null() && u["header"].as_str().unwrap_or("").contains("already closed"), "{}", u["header"]);

    // F2 takes the present name into the line; Enter keeps the new one in the host.
    window.key("F2");
    let line = window.until(|u| !u["panel"].is_null())["panel"].clone();
    assert_eq!(line["title"], "Rename");
    assert_eq!(line["text_entry"], true);
    assert_eq!(line["input"], "api");
    window.key("ctrl+u");
    window.type_text("backend");
    window.key("Return");
    window.until(|u| u["panel"].is_null());
    assert_eq!(conn.session(&a)["name"], "backend");
    window.until(|u| u["list_text"].as_str().unwrap_or("").contains("backend"));

    // Closed session comes back with the same folder, and is working again when deleted.
    window.key("ctrl+r");
    wait_until(|| conn.session(&a)["state"] == "running");
    let generation = conn.session(&a)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": a, "generation": generation, "request_id": "t-2", "text": "slow:300"}));
    wait_until(|| conn.session(&a)["activity"] == "working");
    let pid = conn.agent_pid(&a);
    window.type_text("a draft of the deleted");
    window.key("ctrl+Delete");
    let asked = window.until(|u| !u["panel"].is_null())["panel"].clone();
    assert_eq!(asked["title"], "Delete session");
    let expected_msg = format!("The folder {} is not touched", project.display());
    assert!(asked["body"].as_array().unwrap().iter().any(|l| l.as_str().unwrap_or("").contains(&expected_msg)), "{asked}");
    window.key("y");
    let after_del = window.until(|u| u["panel"].is_null());
    assert!(after_del["header"].as_str().unwrap_or("").contains("Session deleted"));
    assert_eq!(after_del["selected"], "");
    wait_until(|| {
        collected(pid)
            && !conn.ok(json!({"op": "status"}))["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["session"] == a.as_str())
    });
    assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "mine");
    assert!(project.is_dir());

    // Double click on the other row opens it and asks for its name; Esc leaves it as it was; deleted draft is gone.
    window.clicks(window.tab_body(&b), 1, 2);
    let renamed = window.until(|u| !u["panel"].is_null());
    assert_eq!(renamed["panel"]["title"], "Rename");
    assert_eq!(renamed["selected"], b.as_str());
    window.key("Escape");
    let after_esc = window.until(|u| u["panel"].is_null());
    assert_eq!(after_esc["input"], "");
    assert!(conn.session(&b).get("name").is_none());

    let scratch = desk.state().join("workspaces").join(&b);
    assert!(scratch.is_dir(), "scratch workspace should exist at {}", scratch.display());
    window.keys(&["ctrl+Delete", "y"]);
    wait_until(|| conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    assert!(!scratch.exists(), "scratch workspace must be removed on delete");
    assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "mine");
}
