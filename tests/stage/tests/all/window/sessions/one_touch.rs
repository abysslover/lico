//! M24-P02: one touch in the real window. A click or Enter on the Claude picture of the new-session wizard
//! starts the session at once in the folder the left side lists; Shift opens step two instead.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, Desk, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn step_title(panel: &Value) -> &str {
    panel["form"]["wizard"]["title"].as_str().unwrap_or("")
}

fn shift_click(window: &Window, at: (f64, f64)) {
    let since = window.frames();
    let (wx, wy, ..) = window.display.place(window.id());
    window.display.point(at.0.trunc() + f64::from(wx), at.1.trunc() + f64::from(wy));
    window.display.key_down("shift");
    window.display.press(1, 1);
    window.display.key_up("shift");
    window.settle(since, 200);
}

fn rig(make_inner: bool) -> (Desk, PathBuf, String) {
    let desk = Desk::new();
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    if make_inner {
        std::fs::create_dir_all(project.join("inner")).unwrap();
    } else {
        std::fs::create_dir_all(&project).unwrap();
    }
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    desk.last_in(&project, json!({}));
    (desk, project, acc)
}

fn ready(window: &Window) {
    window.send("load");
    window.until(|u| {
        u["toolbar"]["shown"] == true
            && u["sidebar"]["shown"] == true
            && u["toolbar"]["buttons"][0]["rect"].is_array()
    });
}

fn step(window: &Window, page: u64) -> Value {
    window.when(|u| {
        let p = &u["panel"];
        (p["form"].is_object()
            && p["form"]["wizard"]["page"].as_u64() == Some(page)
            && (page > 0 || p["form"]["tiles"].as_array().is_some_and(|ts| ts.iter().all(|t| t["rect"].is_array()))))
            .then(|| p.clone())
    })
}

fn walk_left_into_inner(window: &Window, project: &Path) {
    let proj_s = project.to_string_lossy().into_owned();
    let inner_s = project.join("inner").to_string_lossy().into_owned();
    let entry_rect = window.when(|u| {
        let s = &u["sidebar"];
        if s["cwd"] != proj_s.as_str() || !s["loading"].is_null() {
            return None;
        }
        s["entries"].as_array()?.iter().find(|e| e["name"] == "inner" && e["rect"].is_array()).map(|e| e["rect"].clone())
    });
    window.click(centre(&entry_rect));
    window.until(|u| u["sidebar"]["cwd"] == inner_s.as_str() && u["sidebar"]["loading"].is_null());
}

#[test]
fn a_click_on_the_claude_picture_starts_the_session_at_once_in_the_folder_on_the_left() {
    let (desk, project, acc) = rig(true);
    let inner = project.join("inner");
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);
    walk_left_into_inner(&window, &project);
    window.click(window.tool_button("new_session"));
    let first = step(&window, 0);
    window.click(centre(&first["form"]["tiles"][0]["rect"]));
    let state = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!(
        (entry["cwd"].as_str(), entry["account"].as_str(), entry["provider"].as_str()),
        (Some(inner.to_string_lossy().as_ref()), Some(acc.as_str()), Some("claude"))
    );
    assert_eq!(state["selected"], entry["session"], "the new session is the one shown");
}

#[test]
fn enter_on_the_focused_picture_starts_the_session_at_once_too() {
    let (desk, _project, acc) = rig(true);
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);
    window.key("ctrl+n");
    assert_eq!(step(&window, 0)["form"]["focus"], "Pick(0)");
    window.key("Return");
    window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!((entry["account"].as_str(), entry["provider"].as_str()), (Some(acc.as_str()), Some("claude")));
}

#[test]
fn shift_with_the_click_is_the_old_way_the_second_step_and_nothing_is_started() {
    let (desk, _project, _acc) = rig(false);
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);
    window.click(window.tool_button("new_session"));
    shift_click(&window, centre(&step(&window, 0)["form"]["tiles"][0]["rect"]));
    let second = step(&window, 1);
    assert_eq!(step_title(&second), "New session - step 2 of 3 - Account and folder");
    assert!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty(), "choosing with Shift starts nothing");
}
