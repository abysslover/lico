//! A file that runs: what counts as one, what the shell is given, where the line is offered, and that a double click never chooses it.

use super::*;
use crate::gui::controls::{Action, FileSpot};
use crate::gui::panel::files_ui::{Explorer, FileItem};
use crate::gui::panel::Step;
use crate::gui::scroll_oracle::app;
use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixListener;
use std::path::PathBuf;
use std::time::Duration;

const W: usize = 1200;
const H: usize = 800;

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_runs_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).expect("a temporary folder");
    dir
}

fn file(dir: &Path, name: &str, text: &[u8], mode: u32) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("a file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).expect("its mode");
    path
}

fn draw(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

fn labels(a: &App) -> Vec<String> {
    a.ui.chatmenu.as_ref().map(|m| m.items.iter().map(|i| i.label.clone()).collect()).unwrap_or_default()
}

fn long_ago() -> Instant {
    Instant::now().checked_sub(Duration::from_secs(5)).expect("the machine is up for longer")
}

/// A host that answers one request with a refusal and hands that request on.
fn one_request(dir: &Path) -> (String, std::thread::JoinHandle<serde_json::Value>) {
    let socket = dir.join("s.sock");
    let listener = UnixListener::bind(&socket).expect("a socket");
    let heard = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("the window calls");
        let mut line = String::new();
        BufReader::new(conn.try_clone().expect("the same connection")).read_line(&mut line).expect("a request");
        let _ = conn.write_all(b"{\"ok\": false}\n");
        serde_json::from_str(&line).expect("one JSON value")
    });
    (socket.to_string_lossy().into_owned(), heard)
}

#[test]
fn what_runs_is_a_script_or_a_program_and_the_permission_alone_says_nothing() {
    let dir = folder("kinds");
    let given = |name: &str, text: &[u8], mode| command(&file(&dir, name, text, mode));
    assert_eq!(given("go.sh", b"#!/bin/sh\necho hi\n", 0o755).as_deref(), Some("./go.sh"));
    assert_eq!(given("plain.sh", b"echo hi\n", 0o644).as_deref(), Some("bash ./plain.sh"), "a script without the permission runs all the same");
    assert_eq!(given("open.SH", b"echo hi\n", 0o755).as_deref(), Some("bash ./open.SH"), "and one that does not say its program");
    assert_eq!(given("tool", b"#!/usr/bin/env python3\n", 0o755).as_deref(), Some("./tool"));
    assert_eq!(given("prog", b"\x7fELF\x02\x01", 0o755).as_deref(), Some("./prog"));
    assert_eq!(given("it's; rm $HOME.sh", b"", 0o644).as_deref(), Some("bash ./'it'\\''s; rm $HOME.sh'"), "the name is one word of the shell");
    for (name, text, mode) in [("notes.md", &b"# notes"[..], 0o777), ("tool.py", b"#!/usr/bin/env python3\n", 0o644), ("libx.so.1", b"\x7fELF", 0o755), ("empty", b"", 0o755), ("two\nlines.sh", b"echo", 0o755)] {
        assert_eq!(given(name, text, mode), None, "{name:?}");
    }
    std::fs::create_dir(dir.join("dir.sh")).expect("a folder");
    assert_eq!((command(&dir.join("dir.sh")), command(&dir.join("gone.sh")), command(Path::new("/"))), (None, None, None));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_menu_of_such_a_name_runs_it_in_its_folder_and_only_when_no_double_click_can_be_going_on() {
    let dir = folder("menu");
    let (script, text) = (file(&dir, "go.sh", b"echo hi\n", 0o644), file(&dir, "a.txt", b"x", 0o777));
    let mut a = app(1.0, false);
    a.file_menu_open(text, None);
    assert_eq!(labels(&a), ["Open file", "Open externally", "Open folder", "Copy path"], "nothing is offered for a file that does not run");
    a.file_menu_open(script.clone(), None);
    assert_eq!(labels(&a), [RUN, "Show as text", "Open externally", "Open folder", "Copy path"]);
    let (socket, heard) = one_request(&dir);
    a.socket = socket;
    a.chatmenu_run(0);
    assert!(a.ui.chatmenu.is_some(), "the second press of a double click chooses nothing and the menu stays");
    a.ui.chatmenu.as_mut().expect("the menu").since = Some(long_ago());
    a.chatmenu_run(0);
    assert!(a.ui.chatmenu.is_none());
    let asked = heard.join().expect("one request came");
    assert_eq!((asked["op"].as_str(), asked["cwd"].as_str()), (Some("terminal.open"), dir.to_str()));
    // the other lines answer at once, and a file that went away in the meantime is said
    a.file_menu_open(script.clone(), None);
    a.chatmenu_run(4);
    assert_eq!(a.ui.flash.as_deref(), Some("Path copied."));
    std::fs::remove_file(&script).expect("the file goes");
    a.run_in_terminal(&script);
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.ends_with("cannot be run (any more).")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn in_the_files_window_the_second_click_asks_for_a_file_that_runs_and_opens_any_other() {
    let dir = folder("list");
    file(&dir, "go.sh", b"echo hi\n", 0o644);
    file(&dir, "a.md", b"x", 0o644);
    let item = |name: &str| FileItem { name: name.into(), kind: "file".into(), size: 1, is_html: false, external: false, modified: Some(1) };
    let mut a = app(1.0, false);
    let mut ex = Explorer::new(None, Vec::new(), dir.to_string_lossy().into_owned());
    ex.entries = vec![item("a.md"), item("go.sh")];
    a.panel_open(Step::Files);
    a.ui.panel.as_mut().expect("the panel").files = Some(ex);
    draw(&mut a);
    let r = a.ui.toolbar_geom.files.iter().find(|(s, _)| *s == FileSpot::Entry(1)).expect("the script is drawn").1;
    a.ui.mouse = (f64::from(r[0] + r[2]) * 0.5, f64::from(r[1] + r[3]) * 0.5);
    a.files_spot(FileSpot::Entry(1));
    assert!(a.ui.sidebar.dirmenu.is_none(), "one click selects");
    a.files_spot(FileSpot::Entry(1));
    let menu = a.ui.sidebar.dirmenu.clone().expect("the second one asks");
    assert_eq!(menu.items.iter().map(|i| i.label).collect::<Vec<_>>()[..3], [RUN, "Open", "Show as text"]);
    let ex = a.ui.panel.as_ref().and_then(|p| p.files.as_ref()).expect("the list");
    assert!(ex.preview.is_none(), "and its text is not shown");
    draw(&mut a);
    a.dirmenu_click(Some(Action::DirMenuItem(0)));
    assert!(a.ui.sidebar.dirmenu.is_some(), "a third press at once chooses nothing");
    a.dirmenu_close();
    a.files_spot(FileSpot::Entry(0));
    a.files_spot(FileSpot::Entry(0));
    assert!(a.ui.sidebar.dirmenu.is_none(), "a text opens as before");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_menu_is_seen_over_a_conversation_and_over_an_open_screen() {
    let dir = folder("seen");
    let script = file(&dir, "go.sh", b"echo hi\n", 0o644);
    for panel in [false, true] {
        let mut a = app(1.0, false);
        if panel {
            a.panel_open(Step::Files);
        }
        a.ui.mouse = (300.0, 300.0);
        a.file_menu_open(script.clone(), None);
        draw(&mut a);
        assert_eq!(a.ui.chatmenu.as_ref().expect("the menu").rects.len(), 5, "with a screen open: {panel}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
