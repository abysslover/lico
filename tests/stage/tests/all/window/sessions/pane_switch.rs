//! M24-P05b / M24-P07: agent pane activity cue in terminal header, `Ctrl+Alt+Esc` 5-minute pause without leaking
//! to the shell, tool removal while paused, and `More > Settings` immediate resume.

use lico_stage::accounts::account;
use lico_stage::http::ToolDoor;
use lico_stage::menus::MORE;
use lico_stage::{claude_args, wait_until, Desk};
use serde_json::{json, Value};
use std::time::Duration;

const CUE: &str = "(Ctrl+Alt+Esc stops agents)";

#[test]
fn an_agents_typing_shows_in_the_header_the_stop_key_works_with_the_terminal_in_front_and_the_menu_turns_it_on_again() {
    let desk = Desk::new();
    desk.plain_shell();
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");

    let window = desk.open();
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true && u["sidebar"]["shown"] == true && u["toolbar"]["buttons"][0]["rect"].is_array());

    let made = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": desk.folder.path()}));
    let sid = made["session"].as_str().unwrap().to_string();
    let door = ToolDoor::of(&desk.state(), &sid);
    let pane = |arguments: Value| door.rpc("tools/call", Some(json!({"name": "pane", "arguments": arguments})), Some(1), &[]);
    let tools = || -> Vec<String> {
        door.rpc("tools/list", Some(json!({})), Some(1), &[]).1["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };

    window.open_shell();
    let tab = window.terminal()["active"].as_str().unwrap().to_string();
    assert!(!window.terminal()["header"].as_str().unwrap().contains("stops agents"), "no agent has acted");

    // Looking is not acting: no cue; typing & pressing Return shows who, what, and the stop key.
    let (status, body) = pane(json!({"action": "read", "tab": tab}));
    assert!(status == 200 && body["result"]["isError"] == false, "{body}");
    assert!(!window.terminal()["header"].as_str().unwrap().contains("stops agents"));

    let (status, body) = pane(json!({"action": "type", "tab": tab, "text": "cat -v"}));
    assert!(status == 200 && body["result"]["isError"] == false, "{body}");
    let _ = pane(json!({"action": "key", "tab": tab, "key": "Return"}));
    let header = window.when(|u| {
        let h = u["terminal"]["header"].as_str()?;
        h.contains(CUE).then(|| h.to_string())
    });
    assert!(header.contains("pressed a key") && header.starts_with("terminal | "), "{header}");
    wait_until(|| window.terminal_text().contains("cat -v"));
    assert_eq!(window.ui()["settings"]["pane_cues"][0]["tab"], tab.as_str());

    // Stop key with terminal in front: handled by the window, never reaches the shell (`cat -v` would show `^[`).
    window.key("ctrl+alt+Escape");
    wait_until(|| conn.ok(json!({"op": "status"}))["settings"]["agent_panes"] == false);
    let u = window.until(|u| u["settings"]["agent_panes"] == false);
    assert!(!u["terminal"]["header"].as_str().unwrap().contains("stops agents"));
    assert_eq!(u["settings"]["pane_cues"], json!([]));
    let said = u["terminal"]["status"].as_str().unwrap_or("");
    assert!(said.contains("paused in your panes for 5 minutes") && said.contains("More > Settings"), "{said}");
    let left = conn.ok(json!({"op": "status"}))["settings"]["agent_panes_paused"].as_u64().unwrap();
    assert!(left > 0 && left <= 300 && u["settings"]["agent_panes_paused"].as_u64().unwrap_or(0) > 0);
    window.type_text("x");
    window.key("Return");
    wait_until(|| window.terminal_text().matches('x').count() >= 2);
    let screen = window.terminal_text();
    assert!(!screen.contains("^["), "the stop key reached the shell: {screen:?}");

    // Off at the host: `pane` is not offered and calling it returns unknown tool.
    let offered = tools();
    assert!(!offered.iter().any(|t| t == "pane") && offered.iter().any(|t| t == "computer"), "{offered:?}");
    let (status, body) = pane(json!({"action": "type", "tab": tab, "text": "NOT TYPED"}));
    assert!(status == 200 && body["error"]["message"] == "unknown tool", "{body}");

    // Second stop key is a stop again, restarting the 5-minute pause.
    std::thread::sleep(Duration::from_millis(2200));
    assert!(conn.ok(json!({"op": "status"}))["settings"]["agent_panes_paused"].as_u64().unwrap() <= left - 2);
    window.key("ctrl+alt+Escape");
    wait_until(|| conn.ok(json!({"op": "status"}))["settings"]["agent_panes_paused"].as_u64().unwrap_or(0) >= 299);
    assert_eq!(conn.ok(json!({"op": "status"}))["settings"]["agent_panes"], false);
    assert!(!tools().iter().any(|t| t == "pane"));

    // Menu shows paused and resumes immediately; tool is back and typing works again.
    window.menu_click(MORE, "Agent pane control: paused");
    wait_until(|| conn.ok(json!({"op": "status"}))["settings"]["agent_panes"] == true);
    assert!(conn.ok(json!({"op": "status"}))["settings"].get("agent_panes_paused").is_none());
    wait_until(|| tools().iter().any(|t| t == "pane"));
    window.until(|u| u["settings"]["agent_panes"] == true);
    let (status, body) = pane(json!({"action": "type", "tab": tab, "text": "again"}));
    assert!(status == 200 && body["result"]["isError"] == false, "{body}");
    wait_until(|| window.terminal_text().contains("again"));
}
