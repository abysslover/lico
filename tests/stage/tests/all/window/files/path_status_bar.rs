//! M14-P01 / M22-P04: bottom full-path status bar above the hint row. Shows the pointed sidebar row or chat card, falls back to the folder/session, prefixes `host:` on SSH hosts, keeps the
//! trailing end behind a leading ellipsis for long wide-character paths, copies the full text on click, never overlaps surrounding bars/lists, and draws nothing while idle.

use lico_stage::accounts::account;
use lico_stage::seeds;
use lico_stage::{centre, claude_args, wait_for, Computers, Desk, Window};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

const DEEP: &str = "한글로-아주-긴-디렉터리-이름-하나/두번째-긴-디렉터리-이름-둘/세번째-긴-디렉터리-이름-셋";

fn cols(text: &str) -> usize {
    text.chars()
        .map(|c| match c as u32 {
            0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE10..=0xFE6F | 0xFF01..=0xFF60 | 0xFFE0..=0xFFE6 => 2,
            _ => 1,
        })
        .sum()
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn setup_session(desk: &Desk, proj: &Path, deep: Option<&Path>) {
    let mut conn = desk.conn();
    let work = account(&mut conn, "claude", "ClaudeWork");
    let home = desk.state().join("accounts").join(&work).join("claude");
    seeds::claude(&home, "p", "cl-closed", proj.to_str().unwrap(), "Chat that is closed", "answer", 1_760_000_100);
    let cwd = deep.unwrap_or(proj);
    conn.ok(json!({"op": "session.create", "kind": "claude", "account": work, "mode": "auto", "cwd": cwd, "name": "Here"}));
}

fn start_on(window: &Window, proj: &Path) {
    window.send("load");
    let u = window.until(|x| x["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && x["sidebar"]["shown"] == true);
    let sid = u["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    window.click(window.tab_body(&sid));
    window.until(|x| x["sidebar"]["cwd"] == proj.to_str().unwrap() && x["sidebar"]["parent"].is_string());
}

fn host_args(desk: &Desk, more: &[OsString]) -> Vec<OsString> {
    let mut args = claude_args(&desk.folder);
    args.extend_from_slice(more);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    args
}

#[test]
fn the_path_bar_sits_above_the_hint_shows_the_pointed_row_and_draws_nothing_while_idle() {
    let desk = Desk::new();
    let proj = desk.folder.path().canonicalize().unwrap().join("proj-alpha");
    seeds::private_folder(&proj.join("sub"));
    std::fs::write(proj.join("notes.txt"), "hello\n").unwrap();
    desk.host(0, &host_args(&desk, &[]));
    setup_session(&desk, &proj, None);

    let window = desk.open();
    start_on(&window, &proj);
    let u = window.ui();
    let width = u["layout"]["window_size"][0].as_f64().unwrap();
    let height = u["layout"]["window_size"][1].as_f64().unwrap();
    let bar = &u["path_bar"];
    let bar_r = rect(&bar["rect"]);
    let hint_r = rect(&bar["hint_rect"]);
    let telem_r = rect(&bar["telem_rect"]);
    assert!(hint_r[0] == 0.0 && hint_r[2] == width && hint_r[3] == height && hint_r[3] - hint_r[1] >= 16.0, "hint={hint_r:?} size=({width}, {height})");
    assert!(bar_r[0] == 0.0 && bar_r[2] == width && bar_r[3] == hint_r[1] && bar_r[3] - bar_r[1] >= 16.0, "bar={bar_r:?} hint={hint_r:?}");
    assert!(bar["text"] == proj.to_str().unwrap() && matches!(bar["source"].as_str(), Some("selection" | "session")) && bar["cut"] == false, "{bar}");
    assert!(bar_r[3] == hint_r[1] && telem_r[3] <= bar_r[1], "{bar}");

    let entries = u["sidebar"]["entries"].as_array().unwrap();
    assert!(!entries.is_empty() && entries.iter().all(|e| rect(&e["rect"])[3] <= bar_r[1]), "entries={entries:?} bar={bar_r:?}");

    // Hover a directory row, then a file row, then away into the transcript.
    let entry_rect = |name: &str| entries.iter().find(|e| e["name"] == name).unwrap()["rect"].clone();
    window.point(centre(&entry_rect("sub")));
    let pointed = window.until(|x| x["path_bar"]["source"] == "pointer")["path_bar"].take();
    assert_eq!(pointed["text"], proj.join("sub").to_str().unwrap());

    window.point(centre(&entry_rect("notes.txt")));
    let notes_path = proj.join("notes.txt").to_str().unwrap().to_string();
    let notes_bar = window.until(|x| x["path_bar"]["text"] == notes_path)["path_bar"].take();
    assert_eq!(notes_bar["source"], "pointer");

    window.point((width - 40.0, 300.0));
    let away = window.until(|x| x["path_bar"]["source"] != "pointer")["path_bar"].take();
    assert_eq!(away["text"], proj.to_str().unwrap());

    // Hover a chat card in Chats tab -> shows the chat's folder and cards end above the path bar.
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let listed = window.when(|x| {
        Some(&x["sidebar"])
            .filter(|s| s["tab"] == "chats" && s["chats_loading"] == false && s["chats_total"].as_u64() >= Some(1) && s["chats_entries"].as_array().is_some_and(|e| !e.is_empty()))
            .cloned()
    });
    let cards = listed["chats_entries"].as_array().unwrap();
    window.point(centre(&cards[0]["rect"]));
    let card_bar = window.until(|x| x["path_bar"]["source"] == "pointer")["path_bar"].take();
    assert_eq!(card_bar["text"], proj.to_str().unwrap());
    let card_bar_top = rect(&card_bar["rect"])[1];
    assert!(cards.iter().all(|e| rect(&e["rect"])[3] <= card_bar_top), "chat cards end above path row");

    // Two idle seconds draw zero frames (proving no timer-driven repaints).
    window.point((width - 40.0, 300.0));
    std::thread::sleep(Duration::from_millis(500));
    let mut drawn = Vec::new();
    while drawn.len() < 3 && !drawn.contains(&0) {
        let before = window.frames();
        std::thread::sleep(Duration::from_secs(2));
        drawn.push(window.frames() - before);
    }
    assert_eq!(drawn.last(), Some(&0), "the bar draws only when its text changes: {drawn:?}");
}

#[test]
fn a_path_on_an_ssh_host_is_host_colon_path() {
    let desk = Desk::new();
    let proj = desk.folder.path().canonicalize().unwrap().join("proj-alpha");
    seeds::private_folder(&proj);
    let computers = Computers::new(&desk.folder, &["gpu-box", "build-srv", "offline-box", "hang-box"], &["gpu-box", "build-srv"]);
    let exp = computers.home("gpu-box").join("projects/experiment");
    std::fs::create_dir_all(exp.join("sub")).unwrap();
    std::fs::write(exp.join("README.md"), "# Remote GPU Experiment\nReady on gpu-box.\n").unwrap();
    desk.host(0, &host_args(&desk, &["--ssh".into(), computers.ssh.into(), "--ssh-config".into(), computers.config.into()]));
    setup_session(&desk, &proj, None);

    let window = desk.open();
    start_on(&window, &proj);
    window.click(centre(&window.ui()["sidebar"]["host_rect"]));
    let popup = window.when(|x| Some(&x["sidebar"]).filter(|s| s["host_popup_open"] == true && s["host_items"].as_array().is_some_and(|i| !i.is_empty())).cloned());
    let gpu = popup["host_items"].as_array().unwrap().iter().find(|i| i["label"].as_str().is_some_and(|l| l.ends_with("ssh: gpu-box"))).unwrap();
    window.click(centre(&gpu["rect"]));
    let remote = window.when(|x| {
        Some(&x["sidebar"]).filter(|s| s["ssh_host"] == "gpu-box" && s["loading"].is_null() && s["entries"].as_array().is_some_and(|e| !e.is_empty())).cloned()
    });
    let entry = &remote["entries"][0];
    let entry_name = entry["name"].as_str().unwrap();
    let remote_cwd = remote["cwd"].as_str().unwrap();
    window.point(centre(&entry["rect"]));
    let bar = window.until(|x| x["path_bar"]["source"] == "pointer")["path_bar"].take();
    let bar_text = bar["text"].as_str().unwrap();
    assert!(bar_text.starts_with("gpu-box:/") && bar_text.ends_with(&format!("/{entry_name}")), "{bar}");
    assert_eq!(bar_text, format!("gpu-box:{}/{entry_name}", remote_cwd.trim_end_matches('/')));
}

#[test]
fn a_long_path_with_wide_characters_keeps_its_end_and_a_click_copies_the_whole_text() {
    let desk = Desk::new();
    let proj = desk.folder.path().canonicalize().unwrap().join("proj-alpha");
    let deep = proj.join(DEEP);
    seeds::private_folder(&deep);
    desk.host(0, &host_args(&desk, &[]));
    setup_session(&desk, &proj, Some(&deep));

    let window = desk.open();
    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && u["sidebar"]["shown"] == true);
    window.display.resize(window.id(), 640, 560);
    let narrow = window.until(|u| {
        u["layout"]["window_size"][0].as_f64() <= Some(700.0)
            && u["path_bar"]["rect"][2].as_f64() <= Some(700.0)
            && u["path_bar"]["text"].as_str().is_some_and(|t| t.ends_with(DEEP))
    });
    let bar = &narrow["path_bar"];
    let shown = bar["shown"].as_str().unwrap();
    let text = bar["text"].as_str().unwrap();
    let bar_cols = bar["cols"].as_u64().unwrap() as usize;
    assert!(bar["cut"] == true && shown.starts_with('\u{2026}') && text.ends_with(&shown['\u{2026}'.len_utf8()..]), "{bar}");
    assert!(cols(shown) <= bar_cols && cols(text) > bar_cols, "bar_cols={bar_cols} shown_cols={} text_cols={}", cols(shown), cols(text));
    let bar_r = rect(&bar["rect"]);
    let hint_r = rect(&bar["hint_rect"]);
    assert!(bar_r[3] == hint_r[1] && (bar["telem_rect"].is_null() || rect(&bar["telem_rect"])[3] <= bar_r[1]), "{bar}");

    window.click(centre(&bar["rect"]));
    let got = wait_for(|| window.display.selection_text("CLIPBOARD").filter(|s| !s.is_empty()));
    assert_eq!(got, text);
}
