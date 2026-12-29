//! `M33-P60`: the internal events are shown only from the menu, the speech bubble in the toolbar says so while they are, and a press on it ends them and leaves the chat view as it was.
//! Ctrl+Shift+E, one key beside the one of the files, does nothing.

use lico_stage::accounts::account;
use lico_stage::menus::MORE;
use lico_stage::{centre, lines, new_session, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};

fn has(u: &Value, line: &str) -> bool {
    u["shown_lines"].as_array().is_some_and(|lines| lines.iter().any(|l| l == line))
}

/// A command of the agent is in sight: folded in the view of the details, whole among the internal events.
fn tools(u: &Value) -> bool {
    u["shown_lines"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().starts_with("\u{25b8} "))
}

fn bubble(u: &Value) -> Value {
    u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "chat_verbosity").cloned().unwrap()
}

fn keep(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(format!("{name}.png")));
    }
}

#[test]
fn the_shortcut_is_gone_and_the_bubble_says_that_the_internal_events_are_shown_and_ends_them() {
    let desk = Desk::new();
    let log = desk.folder.join("logs");
    let mut args = Programs::new().with(&desk.folder, "claude", &[]).args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let own = account(&mut conn, "claude", "Main");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": own, "mode": "auto", "name": "Events"}));
    for (id, text) in [("q1", "First question"), ("q2", "steps:2")] {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": id, "text": text}));
        let ended = if id == "q1" { 1 } else { 2 };
        wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log, &sid).iter().filter(|r| *r == "[turn completed]").count() == ended);
    }
    let w = desk.open();
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|tabs| tabs.len() == 1));
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid.as_str() && has(u, "echo: First question"));

    // the key opens nothing and writes nothing, in the conversation, in the box of a new name and over the files; what the person does after it tells that the window has read it
    let gone = || w.keys(&["ctrl+shift+e", "ctrl+alt+shift+e"]);
    gone();
    w.type_text("x");
    let u = w.until(|u| u["input"].as_str().is_some_and(|text| text.ends_with('x')));
    assert!(u["input"] == "x" && u["settings"]["show_events"] == false && u["panel"].is_null() && !has(&u, "[turn completed]"), "{} {} {}", u["input"], u["settings"], u["panel"]);
    w.key("BackSpace");
    w.key("F2");
    w.until(|u| !u["panel"].is_null() && u["input"] == "Events");
    gone();
    w.type_text("x");
    let u = w.until(|u| u["input"].as_str().is_some_and(|text| text.ends_with('x')));
    assert_eq!(u["input"], "Eventsx");
    w.key("Escape");
    w.until(|u| u["panel"].is_null());
    w.key("ctrl+e");
    w.until(|u| u["panel"]["files"]["mode"] == "dir");
    gone();
    let read = w.ui()["panel"]["files"]["refresh_count"].as_u64().unwrap();
    w.key("F5");
    let u = w.until(|u| u["panel"]["files"]["refresh_count"].as_u64().is_some_and(|n| n > read));
    assert!(u["input"] == "" && u["settings"]["show_events"] == false, "{} {}", u["input"], u["settings"]);
    w.key("Escape");
    w.until(|u| u["panel"].is_null());

    for (view, icon, theme) in [("chat", "chat_only", "dark"), ("detail", "chat_detail", "light")] {
        if view == "detail" {
            w.click(w.tool_button("theme")); // (a press on another button: the next one on the bubble is no double click any more)
            w.click(w.tool_button("chat_verbosity"));
        }
        let before = w.until(|u| u["settings"]["chat_verbosity"].as_str().unwrap_or("chat") == view && bubble(u)["icon"] == icon);
        assert_eq!(tools(&before), view == "detail", "{}", before["shown_lines"]);
        w.menu_click(MORE, "Internal events: hidden");
        let on = w.until(|u| u["settings"]["show_events"] == true && has(u, "[turn completed]"));
        let button = bubble(&on);
        assert!(button["icon"] == "chat_events" && button["active"] == true && button["label"] == "Internal events: shown (click to hide)", "{button}");
        assert_eq!(on["settings"]["chat_verbosity"], before["settings"]["chat_verbosity"]);
        w.point(centre(&button["rect"]));
        w.until(|u| u["tip"]["lines"][0] == button["label"]);
        keep(&w, &format!("events_{theme}_{view}"));

        w.clicks(w.tool_button("chat_verbosity"), 1, if view == "chat" { 2 } else { 1 }); // (the second press of a double click does not go on to the chat view)
        let after = w.until(|u| u["settings"]["show_events"] == false && !has(u, "[turn completed]"));
        assert_eq!((&after["shown_lines"], bubble(&after)), (&before["shown_lines"], bubble(&before)), "the chat view is what it was");
        assert_eq!(after["settings"]["chat_verbosity"], before["settings"]["chat_verbosity"]);
        assert_eq!(conn.call(json!({"op": "status"}))["settings"]["chat_verbosity"].as_str().unwrap_or("chat"), view, "and so is what the host keeps");
        keep(&w, &format!("chat_{theme}_{view}"));
    }
}
