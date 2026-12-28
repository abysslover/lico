//! The picture of agy in New session (M23-P04c, M25-P05): it is there when the program is found on this machine, and a click starts a session in the folder on the left, or in the Bots place when the
//! wizard is the Bot session's. The host looks for a file named `agy` and tells the window; what it runs is the stand-in.

use lico_stage::agy::{by_start, on_the_path, put_program, starts};
use lico_stage::http::ToolDoor;
use lico_stage::menus::SESSION;
use lico_stage::{all_drawn, body, centre, each, new_session, size, wait_for, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A desk with a host that runs agy and finds one.
fn desk() -> Desk {
    desk_after(on_the_path)
}

/// The same where `placed` decides what the host finds: it has the `PATH` of its start.
fn desk_after(placed: impl FnOnce(&Desk)) -> Desk {
    let desk = Desk::new();
    placed(&desk);
    desk.host(0, &Programs::new().with(&desk.folder, "agy", &[]).args(&desk.folder));
    desk
}

/// A window with `project` on the left.
fn in_the_project(desk: Desk, project: &Path, view: &str) -> Window {
    desk.last_in(project, json!({"last_view": view}));
    desk.open()
}

/// The pictures of the first step of New session, in the panel.
fn new_session_panel(window: &Window) -> Value {
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true && u["toolbar"]["buttons"][0]["rect"].is_array());
    window.click(window.tool_button("new_session"));
    window.panel(|p| all_drawn(&p["form"]["tiles"]))
}

/// The one session there is, once the window has closed the panel.
fn started(window: &Window) -> Value {
    window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|rows| rows.len() == 1));
    window.conn().ok(json!({"op": "status"}))["sessions"][0].take()
}

fn folder_of(start: &Value) -> PathBuf {
    let path = PathBuf::from(start["cwd"].as_str().unwrap());
    path.canonicalize().unwrap_or(path) // (a place of the host's own goes when it is left)
}

fn focus(window: &Window, tile: &str) {
    window.until(|u| u["panel"]["form"]["focus"] == tile);
}

#[test]
fn the_picture_of_agy_is_second_and_a_click_starts_a_session_in_the_folder_on_the_left() {
    let desk = desk();
    let project = desk.folder.folder("project").canonicalize().unwrap();
    let window = in_the_project(desk, &project, "files");
    let panel = new_session_panel(&window);
    let tiles = &panel["form"]["tiles"];
    assert_eq!(each(tiles, "provider"), ["claude", "agy", "codex", "local"], "the owner's order (OD-226)");
    let agy = &tiles[1];
    assert!(agy["word"] == "agy" && agy["icon"] == "agy" && agy["enabled"] == true, "{agy}");
    let sizes: Vec<_> = tiles.as_array().unwrap().iter().map(|t| size(&t["rect"])).collect();
    assert!(sizes.iter().all(|s| *s == sizes[0]) && sizes[0].0 >= 40, "{sizes:?}");
    assert_eq!(panel["form"]["focus"], "Pick(3)", "without an account Local LLM has the keys");
    assert!(!body(&panel).contains("agy is not installed"));
    window.key("Right"); // away from both pictures that are compared
    focus(&window, "Pick(0)");
    let shot = window.shot();
    let picture = |tile: &Value| -> Vec<u8> {
        let [x, y] = [0, 1].map(|n| tile["rect"][n].as_f64().unwrap() as usize + 8);
        (0..64).flat_map(|j| (0..64).map(move |i| (x + i, y + j))).map(|(x, y)| shot.gray(x, y)).collect()
    };
    assert!(picture(agy) != picture(&tiles[3]), "a picture of its own");
    assert!(picture(agy).iter().any(|gray| *gray > 150), "and it is drawn");

    window.click(centre(&agy["rect"]));
    let made = started(&window);
    assert!(made["provider"] == "agy" && made["mode"] == "auto", "{made}");
    let u = window.until(|u| u["selected"] == made["session"]);
    assert_eq!(u["terminal"]["tabs"], json!([]));
    assert_eq!(window.conn().ok(json!({"op": "terminal.list"}))["terminals"], json!([]), "a session of Lico's and no terminal");
    let first = wait_for(|| starts(&window.folder).first().cloned());
    assert_eq!(folder_of(&first), project);
    let argv = first["argv"].as_array().unwrap();
    assert!(argv.ends_with(&[json!("acp"), json!("--disable-telemetry")]) && !argv.contains(&json!("--dangerously-skip-permissions")), "{argv:?}");
    assert_eq!(window.tab(made["session"].as_str().unwrap())["picture"], "agy");
    let strip = window.when(|u| Some(u["telemetry"].clone()).filter(|t| t["shown"] == true && t["status_text"] != "" && t["model_text"] == "gemini-4-neon-high"));
    let status = strip["status_text"].as_str().unwrap();
    assert!(!status.contains("agy") && !status.contains("account"), "the tab has its picture, and it has no account: {status}");
}

/// The owner's report of 2026-11-20.
#[test]
fn agy_starts_in_the_folder_the_left_shows_after_a_walk_and_not_in_the_one_that_was_kept() {
    let desk = desk();
    let project = desk.folder.folder("project").canonicalize().unwrap();
    std::fs::create_dir(project.join("inner")).unwrap();
    let window = in_the_project(desk, &project, "start");
    window.side(Some(&project));
    assert_eq!(window.walk(&["inner"])["cwd"], project.join("inner").to_str().unwrap());
    window.click(centre(&new_session_panel(&window)["form"]["tiles"][1]["rect"]));
    started(&window);
    assert_eq!(folder_of(&wait_for(|| starts(&window.folder).first().cloned())), project.join("inner"));
}

#[test]
fn a_grey_picture_says_that_agy_is_not_installed_and_opens_nothing_and_each_opening_looks_for_it_again() {
    // on the PATH, but one cannot be run and the other is a folder
    let desk = desk_after(|desk| {
        put_program(&desk.folder.join("bin"), "not a program\n", 0o644);
        std::fs::create_dir_all(desk.folder.join("bin2/agy")).unwrap();
        desk.path_first(Path::new(&format!("{}:{}", desk.folder.join("bin").display(), desk.folder.join("bin2").display())));
    });
    let window = desk.open();
    let panel = new_session_panel(&window);
    let grey = &panel["form"]["tiles"][1];
    assert!(grey["provider"] == "agy" && grey["enabled"] == false, "{grey}");
    assert!(body(&panel).contains("agy is not installed on this machine"), "{}", body(&panel));
    window.click(centre(&grey["rect"]));
    focus(&window, "Pick(1)");
    let u = window.ui();
    assert!(u["terminal"]["tabs"] == json!([]) && u["rows"] == json!([]) && u["panel"]["form"]["wizard"]["page"] == 0, "{}", u["panel"]);
    window.key("Escape");
    window.closed();
    // where agy installs itself, which the PATH of a launcher may not have
    let own = window.folder.join("home/.local/bin");
    put_program(&own, "#!/bin/sh\nsleep 60\n", 0o755);
    assert_eq!(new_session_panel(&window)["form"]["tiles"][1]["enabled"], true);
    window.key("Escape");
    window.closed();
    std::fs::remove_file(own.join("agy")).unwrap();
    assert_eq!(new_session_panel(&window)["form"]["tiles"][1]["enabled"], false);
}

/// The owner's report of 2026-12-01 (M25-P38).
#[test]
fn agy_of_a_new_bot_session_starts_in_the_bots_place_and_the_switch_of_its_tab_pins_it_in_the_folder_on_the_left() {
    let desk = desk();
    let project = desk.folder.folder("project").canonicalize().unwrap();
    let window = in_the_project(desk, &project, "files");
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true);
    window.menu_click(SESSION, "New Bot session");
    let agy = window.panel(|p| all_drawn(&p["form"]["tiles"]))["form"]["tiles"][1].take();
    assert!(agy["provider"] == "agy" && agy["enabled"] == true, "{agy}");
    window.until(|u| u["sidebar"]["cwd"] == project.to_str().unwrap());
    window.click(centre(&agy["rect"]));
    let made = started(&window);
    assert!(made["provider"] == "agy" && made["cwd"].as_str().unwrap_or("").is_empty() && made["scratch"] == true, "{made}");
    assert_ne!(folder_of(&wait_for(|| starts(&window.folder).first().cloned())), project);
    let sid = made["session"].as_str().unwrap();
    let tab = window.tab(sid);
    assert!(tab["switch_rect"].is_array() && tab["pinned"] == false, "{tab}");
    window.click(centre(&tab["switch_rect"]));
    let pinned = wait_for(|| Some(window.conn().session(sid)).filter(|s| s["bot"].is_string() || s["bot"].is_object() || s["bot"] == true));
    assert_eq!(std::fs::canonicalize(pinned["cwd"].as_str().unwrap()).unwrap(), project);
    wait_until(|| starts(&window.folder).len() == 2);
    let moved = &by_start(&window.folder)[1];
    assert!(folder_of(&starts(&window.folder)[1]) == project && !moved.iter().any(|m| m["method"] == "session/new"), "the same conversation goes on there: {moved:?}");
    window.until(|u| u["tabs"]["items"].as_array().unwrap().iter().any(|t| t["session"] == sid && t["pinned"] == true));
}

#[test]
fn a_tool_that_the_key_of_agy_does_not_have_does_nothing_in_the_window() {
    let desk = desk();
    desk.plain_shell();
    let mut conn = desk.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    let window = desk.open();
    window.to_front(&sid);
    window.put_on_clipboard("what the person copied");
    wait_until(|| window.state().join("tools").join(format!("{sid}.mcp.json")).is_file());
    let door = ToolDoor::of(&window.state(), &sid);
    for (name, arguments) in [("pane", json!({"action": "open", "kind": "terminal"})), ("clipboard_write", json!({"text": "of the agent"}))] {
        let (code, said) = door.rpc("tools/call", Some(json!({"name": name, "arguments": arguments})), Some(1), &[]);
        assert!(code == 200 && said["error"] == json!({"code": -32602, "message": "unknown tool"}), "{name}: {said}");
    }
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(window.ui()["terminal"]["tabs"], json!([]));
    assert_eq!(conn.ok(json!({"op": "terminal.list"}))["terminals"], json!([]));
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), Some("what the person copied"));
}
