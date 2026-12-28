//! The words the host refuses with are the words of the protocol: `Conn::call` holds every refusal against the list, so to be refused here is to be in it.

use lico_stage::{host, wait_for, wait_until, Desk, Folder, Start};
use serde_json::json;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

#[test]
fn a_terminal_is_refused_with_a_word_of_the_protocol() {
    let folder = Folder::new();
    let run = host(&folder, Start::default());
    let mut conn = run.conn();
    assert_eq!(conn.refused(json!({"op": "terminal.close", "tab": "t99"})), "unknown_tab");
    assert_eq!(conn.refused(json!({"op": "terminal.open", "cwd": folder.path(), "shell": "/bin/no-such-shell"})), "shell_missing");
    let open = json!({"op": "terminal.open", "cwd": folder.path(), "shell": "/bin/sh"});
    let most = conn.ok(json!({"op": "terminal.list"}))["max_terminals"].as_u64().unwrap();
    let tab = conn.ok(open.clone())["tab"].clone();
    (1..most).for_each(|_| drop(conn.ok(open.clone())));
    assert_eq!(conn.refused(open), "tab_limit");
    conn.ok(json!({"op": "terminal.input", "tab": tab, "text": "exit\n"}));
    wait_until(|| conn.ok(json!({"op": "terminal.list"}))["terminals"].as_array().unwrap().iter().any(|row| row["tab"] == tab && row["running"] == false));
    assert_eq!(conn.refused(json!({"op": "terminal.input", "tab": tab, "text": "x"})), "terminal_ended");
}

#[test]
fn a_picture_and_a_write_to_the_clipboard_are_refused_with_a_word_of_the_protocol() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, ..Start::default() });
    let mut conn = run.conn();
    assert_eq!(conn.refused(json!({"op": "clipboard.write", "kind": "text", "text": "x"})), "no_window");
    let row = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    let input = json!({"op": "input", "session": row["session"], "generation": row["generation"], "request_id": "r1", "text": "x", "attachment": format!("{}.png", "a".repeat(32))});
    assert_eq!(conn.refused(input), "attachment_unsupported", "a synthetic session takes none");
}

#[test]
fn a_browser_tab_is_refused_with_a_word_of_the_protocol() {
    let desk = Desk::new();
    let engine = desk.fake_engine();
    let _window = desk.open();
    let mut conn = desk.conn();
    let picture = desk.state().join("page.png");
    let shot = |tab: &str, path: &Path| json!({"op": "browser.shot", "tab": tab, "path": path});
    assert_eq!(conn.refused(shot("b99", &picture)), "unknown_tab");
    let open = json!({"op": "browser.open", "url": "https://words.test/"});
    let tab = conn.ok(open.clone())["tab"].as_str().unwrap().to_string();
    wait_for(|| (conn.call(shot(&tab, &picture))["ok"] == 1).then_some(()));
    assert_eq!(conn.refused(shot(&tab, &picture)), "exists", "never over a file");
    let closed = desk.state().join("closed");
    std::fs::DirBuilder::new().mode(0o500).create(&closed).unwrap();
    assert_eq!(conn.refused(shot(&tab, &closed.join("page.png"))), "write_failed", "a folder nobody may write in");
    for (address, search, word) in [
        ("https://name:word@words.test/", false, "address_credentials"),
        ("file:///etc/hosts", false, "address_scheme"),
        ("https://", false, "address_invalid"),
        (" ", false, "address_empty"),
        (&"ferry ".repeat(341)[..], true, "address_too_long"),
    ] {
        assert_eq!(conn.refused(json!({"op": "browser.go", "tab": tab, "address": address, "search": search})), word, "{address}");
    }
    desk.browser_setting(json!({"engine_dir": engine, "browser_search": "http://search.test/find?q=%s"}));
    assert_eq!(conn.refused(json!({"op": "browser.go", "tab": tab, "address": "the ferry", "search": true})), "search_setting", "a setting that is no address of https");
    let most = conn.ok(json!({"op": "browser.list"}))["max_tabs"].as_u64().unwrap();
    (1..most).for_each(|_| drop(conn.ok(open.clone())));
    assert_eq!(conn.refused(open), "tab_limit");
}
