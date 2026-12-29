//! The terminal tab in the window: a real shell (`/bin/sh` with the prompt `lico$ `) on a real pty of the host. The screen is read from the window (`Window::terminal_text`).
//! What the tests inside the window prove (its keys, its queue, its watch) is not said again.

use super::composition::KEYS;
use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn terminals(conn: &mut Conn) -> Vec<Value> {
    conn.ok(json!({"op": "terminal.list"}))["terminals"].as_array().unwrap().clone()
}

fn first(window: &Window) -> Value {
    window.terminal()["tabs"][0].take()
}

/// Waits until the first tab says that it fits.
#[track_caller]
fn tab(window: &Window, mut fits: impl FnMut(&Value) -> bool) -> Value {
    window.when(|u| Some(&u["terminal"]["tabs"][0]).filter(|t| t.is_object() && fits(t)).cloned())
}

/// Waits until what the window says of its terminals fits.
#[track_caller]
fn when(window: &Window, mut fits: impl FnMut(&Value) -> bool) -> Value {
    window.when(|u| Some(&u["terminal"]).filter(|t| fits(t)).cloned())
}

fn ids(terminal: &Value) -> Vec<&str> {
    terminal["tabs"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect()
}

fn text(terminal: &Value) -> String {
    terminal["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")
}

/// Waits until the screen fits, and returns it.
#[track_caller]
fn screen(window: &Window, mut fits: impl FnMut(&str) -> bool) -> String {
    window.when(|u| Some(text(&u["terminal"])).filter(|t| fits(t)))
}

#[track_caller]
fn prompt(window: &Window) {
    screen(window, |t| t.trim_end().ends_with("lico$"));
}

fn enter(window: &Window, line: &str) {
    window.type_text(line);
    window.key("Return");
}

fn has(text: &Value, part: &str) -> bool {
    text.as_str().is_some_and(|text| text.contains(part))
}

fn path(at: &Path) -> &str {
    at.to_str().unwrap()
}

/// A window with one terminal, whose shell has said its prompt.
fn a_shell(desk: &Desk) -> Window {
    desk.plain_shell();
    let window = desk.open();
    window.open_shell();
    window
}

#[test]
fn a_shell_answers_what_is_typed_and_the_grid_is_the_size_of_the_pty() {
    let desk = Desk::new();
    desk.plain_shell();
    let work = desk.folder.path().canonicalize().unwrap().join("work");
    desk.host(0, &[]);
    desk.last_in(&work, json!({}));
    let window = desk.open();
    window.side(Some(&work));
    let mut conn = desk.conn();
    let t = window.open_shell();
    assert!(t["active"] == "t1" && t["listed"] == true && ids(&t) == ["t1"], "{t}");
    assert_eq!(t["header"], format!("terminal | shell | {} | not fenced: it runs as you", path(&work)));
    let status = t["status"].as_str().unwrap();
    assert!(status.starts_with("Ctrl+Shift+C copy") && status.ends_with("Ctrl+Shift+W close") && status.chars().count() < 100, "one row of the window: {status}");
    let one = &t["tabs"][0];
    assert!(one["caption"] == "work" && one["picture"] == "terminal" && one["running"] == true && one["cwd"] == path(&work), "{one}");

    window.run_in_terminal("echo hi $((6*7))", "hi 42");
    let said = window.run_in_terminal("pwd", "work\n").replace('\n', "");
    assert!(said.contains(path(&work)), "the shell starts in the folder the left side shows: {said}"); // a long folder is broken over two rows
    let rows = terminals(&mut conn);
    assert!(rows.len() == 1 && rows[0]["tab"] == "t1" && rows[0]["cwd"] == path(&work), "{rows:?}");

    let size = |window: &Window| {
        let grid = window.terminal()["grid"].take();
        (grid[0].as_u64().unwrap(), grid[1].as_u64().unwrap())
    };
    let (columns, lines) = size(&window);
    assert!(columns >= 40 && lines >= 10, "{columns} by {lines}");
    window.run_in_terminal("stty size", &format!("{lines} {columns}"));
    let now = terminals(&mut conn);
    assert!(now[0]["cols"] == columns && now[0]["rows"] == lines, "{now:?}");

    // a smaller window: the grid, the host and the shell follow
    window.display.resize(window.id(), 800, 520);
    window.until(|u| u["terminal"]["grid"][0].as_u64() < Some(columns) && u["terminal"]["grid"][1].as_u64() < Some(lines));
    tab(&window, |t| t["cols"].as_u64() < Some(columns) && t["rows"].as_u64() < Some(lines));
    let (columns, lines) = size(&window);
    tab(&window, |t| t["cols"] == columns && t["rows"] == lines);
    window.run_in_terminal("stty size", &format!("{lines} {columns}"));
    let now = terminals(&mut conn);
    assert!(now[0]["cols"] == columns && now[0]["rows"] == lines, "{now:?}");

    // Ctrl+C is the shell's
    enter(&window, "sleep 30");
    screen(&window, |t| t.contains("sleep 30"));
    window.key("ctrl+c");
    prompt(&window);
    when(&window, |t| t["queued"] == 0 && (t["inflight"].is_null() || t["inflight"] == false));
}

#[test]
fn a_program_gets_the_cursor_keys_and_the_paste_it_asked_for_and_wide_text_comes_back_whole() {
    let desk = Desk::new();
    let window = a_shell(&desk);
    enter(&window, r"printf '\033[?1h'; cat -v"); // the application cursor keys: `ESC O A` for Up
    tab(&window, |t| t["modes"]["app_cursor"] == true);
    window.key("Up");
    screen(&window, |t| t.contains("^[OA"));
    window.key("ctrl+c");
    prompt(&window);
    enter(&window, r"printf '\033[?1l'");
    tab(&window, |t| t["modes"]["app_cursor"] == false);

    enter(&window, r"printf '\033[?2004h'; cat -v"); // the bracketed paste: between two marks, and its lines are no Enter
    tab(&window, |t| t["modes"]["bracketed_paste"] == true);
    desk.put_on_clipboard("one\ntwo");
    window.key("ctrl+shift+v");
    screen(&window, |t| t.contains("^[[200~one") && t.contains("two^[[201~"));
    window.key("ctrl+c");

    window.type_text("echo ");
    desk.put_on_clipboard("안녕 한글");
    window.key("ctrl+shift+v");
    window.key("Return");
    screen(&window, |t| t.lines().any(|line| line.trim() == "안녕 한글"));
}

#[test]
fn a_selection_is_copied_a_paste_is_typed_and_the_history_scrolls() {
    let desk = Desk::new();
    let window = a_shell(&desk);
    let said = window.run_in_terminal("echo alpha beta gamma", "\nalpha beta gamma\n");
    let row = said.lines().position(|line| line.trim() == "alpha beta gamma").unwrap();
    let from = said.lines().nth(row).unwrap().find("alpha").unwrap();
    let (start, end) = (window.cell(row, from), window.cell(row, from + "alpha beta".len() - 1));
    let size = window.terminal()["grid"].take();
    for (from, to) in [(start, end), (end, start)] {
        window.click(window.cell(row + 3, 0)); // nothing is selected
        window.until(|u| u["terminal"]["selection"].is_null() || u["terminal"]["selection"]["point"] == true);
        desk.put_on_clipboard("before");
        window.drag(from, to, 4);
        window.until(|u| u["terminal"]["selection"]["point"] == false);
        window.key("ctrl+shift+c");
        wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == Some("alpha beta"));
        assert_eq!(window.terminal()["grid"], size, "what the window says of the copy takes no row of the grid");
    }
    window.click(start);
    window.until(|u| u["terminal"]["selection"].is_null() || u["terminal"]["selection"]["point"] == true);

    desk.put_on_clipboard("echo pasted");
    window.key("ctrl+shift+v");
    screen(&window, |t| t.trim_end().ends_with("lico$ echo pasted")); // it is not run until the person presses Enter
    window.key("Return");
    screen(&window, |t| t.contains("\npasted\nlico$"));

    window.run_in_terminal("seq 1 200", "199\n200\n");
    let bottom = window.terminal();
    assert!(bottom["tabs"][0]["scroll"] == 0 && bottom["tabs"][0]["total"].as_u64() > bottom["grid"][1].as_u64(), "{}", bottom["tabs"][0]);
    let scrolled = |t: &Value| t["tabs"][0]["scroll"].as_u64().unwrap();
    window.key("shift+Prior");
    let back = when(&window, |t| scrolled(t) > 0);
    let status = back["status"].as_str().unwrap();
    assert!(status.starts_with("history: ") && status.contains("Shift+End returns"), "{status}");
    assert!(back["lines"] != bottom["lines"] && !has(&back["lines"][0], "200"), "an older part is shown: {}", back["lines"]);
    window.clicks(window.cell(2, 2), 4, 1); // a step of the wheel goes further back
    when(&window, |t| scrolled(t) > scrolled(&back));
    window.key("shift+End");
    when(&window, |t| scrolled(t) == 0 && has(&t["status"], "Ctrl+Shift+C copy"));
    window.key("shift+Prior");
    when(&window, |t| scrolled(t) > 0);
    window.type_text("x"); // typing returns to the bottom, and the key is the shell's
    when(&window, |t| scrolled(t) == 0 && text(t).trim_end().ends_with("lico$ x"));
}

#[test]
fn a_tab_closes_by_its_cross_by_its_key_and_by_the_end_of_its_shell() {
    let desk = Desk::new();
    let window = a_shell(&desk);
    let mut conn = desk.conn();
    window.run_in_terminal("echo first-$((1+1))", "\nfirst-2\n");
    window.open_terminal();
    let two = when(&window, |t| t["active"] == "t2" && text(t).contains("lico$"));
    assert!(ids(&two) == ["t1", "t2"] && !text(&two).contains("first-2"), "{two}");
    assert!(two["tabs"].as_array().unwrap().iter().all(|t| t["rect"].is_array() && t["close_rect"].is_array()), "{two}");
    window.click(centre(&two["tabs"][0]["rect"]));
    let one = when(&window, |t| t["active"] == "t1" && t["shown"] == true && text(t).contains("first-2"));
    window.click(centre(&one["tabs"][1]["rect"]));
    let two = when(&window, |t| t["active"] == "t2" && !text(t).contains("first-2"));

    window.click(centre(&two["tabs"][1]["close_rect"]));
    let left = when(&window, |t| ids(t) == ["t1"] && (t["active"] == "t1" || t["active"].is_null()));
    wait_until(|| terminals(&mut conn).iter().map(|t| &t["tab"]).eq([&json!("t1")]));
    window.click(centre(&left["tabs"][0]["rect"]));
    window.until(|u| u["terminal"]["shown"] == true);
    window.key("ctrl+shift+w");
    when(&window, |t| ids(t).is_empty());
    wait_until(|| terminals(&mut conn).is_empty());

    // the end of the shell takes the tab and the terminal of the host along; only a failure is said
    for (line, said) in [("exit", None), ("exit 3", Some("The terminal's shell ended (exit 3)."))] {
        window.open_shell();
        enter(&window, line);
        when(&window, |t| ids(t).is_empty() && t["shown"] == false);
        wait_until(|| terminals(&mut conn).is_empty());
        match said {
            None => assert!(!has(&window.ui()["header"], "shell ended"), "{}", window.ui()["header"]),
            Some(said) => drop(window.until(|u| has(&u["header"], said))),
        }
    }
}

#[test]
fn a_terminal_of_the_host_is_taken_in_and_a_page_and_a_terminal_are_shown_in_turn() {
    let desk = Desk::new();
    desk.plain_shell();
    desk.host(0, &[]);
    let work = desk.folder.path().canonicalize().unwrap().join("work");
    std::fs::create_dir(&work).unwrap();
    let mut conn = desk.conn();
    assert_eq!(conn.ok(json!({"op": "terminal.open", "cwd": work, "cols": 80, "rows": 24}))["tab"], "t1"); // as `lico terminal open` does
    conn.ok(json!({"op": "terminal.input", "tab": "t1", "text": "echo of-the-host\n"}));
    desk.last_in(&work, json!({}));
    let window = desk.open();
    let taken = when(&window, |t| t["listed"] == true && ids(t) == ["t1"] && t["tabs"][0]["rect"].is_array());
    assert!(taken["shown"] == false && taken["active"].is_null(), "its tab is there and nothing is shown: {taken}");
    assert_eq!(taken["tabs"][0]["cwd"], path(&work));
    window.click(centre(&taken["tabs"][0]["rect"]));
    let shown = when(&window, |t| t["shown"] == true && text(t).matches("of-the-host").count() == 2); // what was typed and what it said; a prompt that came late stands before the second
    assert!(shown["header"].as_str().unwrap().starts_with("terminal | ") && has(&shown["header"], path(&work)), "{}", shown["header"]);

    window.click(window.tool_button("new_browser"));
    let u = window.until(|u| u["terminal"]["shown"] == false && u["browser"]["shown"] == true);
    assert!(ids(&u["terminal"]) == ["t1"] && u["terminal"]["active"].is_null(), "{}", u["terminal"]);
    window.click(centre(&u["terminal"]["tabs"][0]["rect"]));
    let u = window.until(|u| u["terminal"]["shown"] == true && text(&u["terminal"]).contains("of-the-host"));
    assert_eq!(u["browser"]["shown"], false, "one page at a time");
    assert!(u["terminal"]["tabs"][0]["seq"].as_u64() >= shown["tabs"][0]["seq"].as_u64());
}

#[test]
fn a_shell_that_ended_while_no_window_looked_gets_no_tab_and_the_host_gives_up_its_place() {
    let desk = Desk::new();
    desk.plain_shell();
    desk.host(0, &[]);
    let mut conn = desk.conn();
    conn.ok(json!({"op": "terminal.open", "cols": 80, "rows": 24}));
    conn.ok(json!({"op": "terminal.input", "tab": "t1", "text": "exit\n"}));
    wait_until(|| terminals(&mut conn).iter().map(|t| &t["running"]).eq([&json!(false)])); // the host keeps it until somebody closes it
    let window = desk.open();
    when(&window, |t| t["listed"] == true);
    wait_until(|| terminals(&mut conn).is_empty());
    let t = window.terminal();
    assert!(ids(&t).is_empty() && t["shown"] == false, "{t}");
}

/// A terminal is opened: the folder its shell is in, by the tab and by the shell itself.
#[track_caller]
fn starts_in(window: &Window) -> PathBuf {
    let t = window.open_shell();
    let folder = t["tabs"][0]["cwd"].as_str().unwrap().to_string();
    assert!(has(&t["header"], &folder), "{}", t["header"]);
    let last = Path::new(&folder).file_name().unwrap().to_str().unwrap();
    let said = window.run_in_terminal("pwd", &format!("{last}\n")).replace('\n', "");
    assert!(said.contains(&folder), "{said}");
    folder.into()
}

/// A window whose left side stands in `project`, which has a folder `inner`.
fn in_a_project(desk: &Desk) -> (Window, PathBuf) {
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(project.join("inner")).unwrap();
    desk.last_in(&project, json!({}));
    let window = desk.open();
    window.side(Some(&project));
    (window, project)
}

/// OD-226 B: Terminal stands right of Open browser on the toolbar, and is no longer a picture of New session.
#[test]
fn the_picture_opens_a_terminal_at_once_and_new_session_has_none() {
    let desk = Desk::new();
    desk.plain_shell();
    desk.host(0, &[]);
    let (window, project) = in_a_project(&desk);
    window.send("load");
    window.click(window.tool_button("new_session"));
    let tiles = window.when(|u| u["panel"]["form"]["tiles"].as_array().filter(|t| !t.is_empty() && t.iter().all(|t| t["rect"].is_array())).cloned());
    assert_eq!(tiles.iter().map(|t| t["provider"].as_str().unwrap()).collect::<Vec<_>>(), ["claude", "agy", "codex", "local"]);
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    let buttons = window.ui()["toolbar"]["buttons"].take();
    let ids: Vec<_> = buttons.as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert!(ids.windows(2).any(|two| two == ["new_browser", "new_terminal"]), "{ids:?}");
    assert_eq!(starts_in(&window), project);
}

/// The folder that was kept is gone: Directories falls back to one that exists, and the terminal starts there; no refusal (M23-P03c).
#[test]
fn a_terminal_starts_where_directories_is_when_the_kept_folder_is_gone_or_none_was_kept() {
    for kept in [true, false] {
        let desk = Desk::new();
        desk.plain_shell();
        desk.host(0, &[]);
        if kept {
            let gone = desk.folder.join("gone");
            desk.last_in(&gone, json!({"last_view": "files"})); // the host keeps only a folder that exists
            std::fs::remove_dir(&gone).unwrap();
        }
        let window = desk.open();
        let side = window.when(|u| Some(&u["sidebar"]).filter(|s| s["cwd"].is_string() && s["loading"].is_null() && s["load_count"].as_u64() > Some(0)).cloned());
        let shown = Path::new(side["cwd"].as_str().unwrap());
        assert!(shown.is_dir());
        if !kept {
            assert_ne!(shown, desk.folder.join("home"), "the test needs a folder that is not the home");
        }
        let started = window.open_terminal();
        assert_eq!(started["tabs"][0]["cwd"], path(shown), "kept: {kept}");
    }
}

/// The owner's reports of 2026-11-19: the folder on the left decides, whatever folder was kept, and whatever folder the session in front is of.
#[test]
fn a_terminal_starts_in_the_folder_the_person_moved_to_also_with_a_session_in_front() {
    for session in [false, true] {
        let desk = Desk::new();
        desk.plain_shell();
        desk.host(0, &claude_args(&desk.folder));
        account(&mut desk.conn(), "claude", "Work");
        let (window, project) = in_a_project(&desk);
        if session {
            window.open_form();
            window.key("ctrl+u"); // the row of the folder starts with the one that was kept
            enter(&window, path(&project));
            window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|rows| rows.len() == 1));
            window.side(Some(&project));
        }
        window.walk(&["inner"]);
        assert_eq!(starts_in(&window), project.join("inner"), "a session in front: {session}");
    }
}

/// The owner's report of 2026-11-20: with a session of no folder in front the scope is Home while Directories goes on listing a folder; that folder is the work directory.
#[test]
fn a_terminal_starts_in_the_folder_the_left_lists_also_when_the_scope_is_home() {
    let desk = Desk::new();
    desk.plain_shell();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let work = account(&mut conn, "claude", "Work");
    let bot = conn.ok(json!({"op": "session.create", "kind": "claude", "account": work, "mode": "auto"}))["session"].as_str().unwrap().to_string();
    let (window, project) = in_a_project(&desk);
    window.walk(&["inner"]);
    window.click(window.tab_body(&bot));
    let side = window.until(|u| u["sidebar"]["global_scope"] == true)["sidebar"].take();
    assert_eq!(side["cwd"], path(&project.join("inner")), "the session changes the scope, not the list");
    assert_eq!(starts_in(&window), project.join("inner"));
}

#[test]
fn korean_composes_in_the_terminal_and_the_shell_gets_the_committed_text() {
    let desk = Desk::new();
    desk.with_input_method();
    let window = a_shell(&desk);
    std::thread::sleep(Duration::from_millis(450)); // the window makes its input context after it is ready, and does not say when
    window.type_text("echo ");
    window.key("shift+space"); // from Latin to Hangul
    std::thread::sleep(Duration::from_millis(250));
    window.display.keys(&KEYS, Duration::from_millis(60));
    screen(&window, |t| t.lines().any(|line| line.starts_with("lico$ echo") && line.contains("안녕하세요")));
    window.key("Return");
    screen(&window, |t| t.lines().any(|line| line.trim().starts_with("안녕하세요")));
}

/// M23-P04a: the host names the program in the foreground of the pty by its command line, here a script named `agy`; the window draws its picture where the one of a terminal was.
#[test]
fn a_tab_shows_the_picture_of_the_agent_that_runs_in_it_until_it_ends() {
    let desk = Desk::new();
    let agent = desk.folder.join("agy");
    std::fs::write(&agent, "#!/bin/sh\necho agent-up\nsleep 30\n").unwrap();
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let window = a_shell(&desk);
    let mut conn = desk.conn();
    let plain = first(&window);
    assert!(plain["agent"].is_null() && plain["picture"] == "terminal" && plain["picture_rect"].is_array() && !plain["caption"].as_str().unwrap().starts_with('>'), "{plain}");
    enter(&window, path(&agent));
    screen(&window, |t| t.contains("agent-up"));
    let named = tab(&window, |t| t["agent"] == "agy" && t["picture"] == "agy" && t["picture_rect"].is_array());
    assert!(terminals(&mut conn).iter().map(|t| &t["agent"]).eq([&json!("agy")]));
    let [left, top, right, bottom] = [0, 1, 2, 3].map(|n| named["picture_rect"][n].as_f64().unwrap());
    assert!(named["rect"][0].as_f64() < Some(left) && right - left >= 8.0 && bottom - top >= 8.0, "{named}");
    assert!(window.shot().bright((left as usize, top as usize, right as usize, bottom as usize), 200) > 20, "the picture is drawn");
    window.key("ctrl+c");
    tab(&window, |t| t["agent"].is_null() && t["picture"] == "terminal");
    prompt(&window);
    assert!(terminals(&mut conn).iter().map(|t| &t["agent"]).eq([&Value::Null]));
}

/// M31-P13: Codex asks for the mouse and scrolls its conversation itself; the arrow keys the wheel used to become brought back the earlier inputs of the person. Without the other
/// screen it writes the conversation above its own lines at the bottom, and those lines are the history of the terminal.
#[test]
fn the_wheel_goes_to_a_program_that_asked_for_the_mouse_and_what_scrolls_above_its_lines_is_kept() {
    let desk = Desk::new();
    let window = a_shell(&desk);
    enter(&window, r"printf '\033[?1049h\033[?1003h\033[?1006h'; cat -v");
    screen(&window, |t| !t.contains("lico$"));
    window.clicks(window.cell(2, 2), 4, 1);
    window.key("Return");
    let said = screen(&window, |t| t.contains("[<64;"));
    assert!(!said.contains("^[[A") && !said.contains("^[OA"), "{said}");
    window.key("ctrl+c");
    window.run_in_terminal(r"printf '\033[?1003l\033[?1049l'; echo $((40+2))", "42\n");
    let before = first(&window)["total"].as_u64().unwrap_or(0);
    window.run_in_terminal(r"printf '\033[1;5r\033[5;1H'; seq 1 30; printf '\033[r'; echo $((40+3))", "43");
    tab(&window, |t| t["total"].as_u64() >= Some(before + 25));
}
